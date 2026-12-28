//! The page's end: what carries a client over the frames.

use std::collections::{BTreeSet, HashMap};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

use ctrlassist::BoxError;
use ctrlassist::seam::{Doing, Held, OnSample, RpcError, Sample, Session, State, Tokens};
use futures_util::{Stream, StreamExt};
use tokio::sync::{mpsc, oneshot, watch};

use super::{FromBridge, FromPage, Outcome};

/// What carries a client over the bridge: it says the client's sessions
/// as the bridge tells of them, and each asks the bridge for what the
/// client asks of it.
///
/// The frames come and go by whatever the page has to the bridge, a
/// WebSocket in a browser, one life of it at a time
/// ([`run`](Self::run)); the client outlives each.
#[derive(Debug)]
pub struct Carrier {
    states: watch::Sender<State>,
}

impl Carrier {
    /// A carrier with no bridge yet, and the sessions it will say, for
    /// `DaemonClient::with_states`.
    #[must_use]
    pub fn new() -> (Self, watch::Receiver<State>) {
        let (states, said) = watch::channel(State::Connecting);
        (Self { states }, said)
    }

    /// Carries the client over one life of the page's way to the
    /// bridge: `ask` takes what the page asks, and `told` is what the
    /// bridge tells it. Returns when `told` ends, the bridge being gone:
    /// the session there was is gone with it, and the client is left
    /// looking for one until this is called again.
    pub async fn run(
        &self,
        ask: mpsc::UnboundedSender<FromPage>,
        mut told: impl Stream<Item = FromBridge> + Unpin,
    ) {
        let mut session: Option<Arc<Shared>> = None;
        while let Some(frame) = told.next().await {
            match frame {
                FromBridge::Connecting | FromBridge::NoDaemon => {
                    end(session.take());
                    self.states
                        .send_replace(if matches!(frame, FromBridge::NoDaemon) {
                            State::NoDaemon
                        } else {
                            State::Connecting
                        });
                }
                FromBridge::Connected { session: id } => {
                    end(session.take());
                    let shared = Arc::new(Shared::new(id, ask.clone()));
                    self.states
                        .send_replace(State::Connected(Arc::new(Bridged(Arc::clone(&shared)))));
                    session = Some(shared);
                }
                frame => {
                    if let Some(session) = &session {
                        session.told(frame);
                    }
                }
            }
        }
        end(session.take());
        self.states.send_replace(State::Connecting);
    }
}

/// Ends a session the bridge no longer has: its tokens are none, and
/// what waited on it waits no longer.
fn end(session: Option<Arc<Shared>>) {
    if let Some(session) = session {
        session.tokens.send_replace(Tokens::closed());
        let mut waiting = session.lock();
        waiting.calls.clear();
        waiting.declaring.clear();
        waiting.samples.clear();
    }
}

/// What a session waits on the bridge for.
#[derive(Default)]
struct Waiting {
    /// Each call under way, by its number.
    calls: HashMap<u64, oneshot::Sender<Outcome>>,
    /// Each subscription or token being declared, by its number.
    declaring: HashMap<u64, oneshot::Sender<Result<(), String>>>,
    /// What each subscription gives its samples to, by its number.
    samples: HashMap<u64, Arc<dyn Fn(Sample) + Send + Sync>>,
}

/// One of the bridge's sessions, as the page's client has it: shared by
/// the session itself, what it declared, and the carrier that takes
/// what the bridge tells of it.
struct Shared {
    id: String,
    ask: mpsc::UnboundedSender<FromPage>,
    tokens: watch::Sender<Tokens>,
    link_lost: watch::Sender<bool>,
    /// The number the next thing asked goes by.
    next: AtomicU64,
    waiting: Mutex<Waiting>,
}

/// A session on the bridge, as the SDK's trait has one.
struct Bridged(Arc<Shared>);

impl std::fmt::Debug for Bridged {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Bridged").field("id", &self.0.id).finish()
    }
}

impl Shared {
    fn new(id: String, ask: mpsc::UnboundedSender<FromPage>) -> Self {
        Self {
            id,
            ask,
            tokens: watch::Sender::new(Tokens::pending()),
            link_lost: watch::Sender::new(false),
            next: AtomicU64::new(0),
            waiting: Mutex::default(),
        }
    }

    fn lock(&self) -> MutexGuard<'_, Waiting> {
        self.waiting
            .lock()
            .expect("nothing panics holding it: a sample is given out with it let go")
    }

    fn number(&self) -> u64 {
        self.next.fetch_add(1, Ordering::Relaxed)
    }

    /// Takes what the bridge tells of this session.
    fn told(&self, frame: FromBridge) {
        match frame {
            FromBridge::Tokens { session, keys } if session == self.id => {
                self.tokens.send_replace(match keys {
                    Some(keys) => Tokens::complete_with(keys.into_iter().collect::<BTreeSet<_>>()),
                    None => Tokens::pending(),
                });
            }
            FromBridge::Link { session, lost } if session == self.id => {
                self.link_lost.send_replace(lost);
            }
            FromBridge::Replied { id, outcome } => {
                if let Some(waiting) = self.lock().calls.remove(&id) {
                    // Whoever asked may have given up.
                    let _ = waiting.send(outcome);
                }
            }
            FromBridge::Declared { id } => {
                if let Some(waiting) = self.lock().declaring.remove(&id) {
                    let _ = waiting.send(Ok(()));
                }
            }
            FromBridge::Undeclared { id, why } => {
                let mut waiting = self.lock();
                waiting.samples.remove(&id);
                if let Some(waiting) = waiting.declaring.remove(&id) {
                    let _ = waiting.send(Err(why));
                }
            }
            FromBridge::Sample { id, key, body } => {
                // Let go before it is given out: what takes a sample may
                // ask this session for something.
                let take = self.lock().samples.get(&id).cloned();
                if let Some(take) = take {
                    let body = body.map(|body| body.to_string().into_bytes());
                    take(Sample { key, body });
                }
            }
            // Of another session, or of none: the carrier's to read.
            _ => {}
        }
    }

    /// Asks the bridge to declare what `frame` says under `id`, and
    /// answers with what undeclares it.
    async fn declare(self: &Arc<Self>, id: u64, frame: FromPage) -> Result<Held, BoxError> {
        let (declared, answer) = oneshot::channel();
        self.lock().declaring.insert(id, declared);
        let gone = || BoxError::from("the bridge is gone");
        self.ask.send(frame).map_err(|_| gone())?;
        answer.await.map_err(|_| gone())??;
        let held: Held = Box::new(Declared {
            id,
            session: Arc::clone(self),
        });
        Ok(held)
    }
}

/// A subscription or a token the bridge holds for this session, until
/// this is dropped.
struct Declared {
    id: u64,
    session: Arc<Shared>,
}

impl Drop for Declared {
    fn drop(&mut self) {
        self.session.lock().samples.remove(&self.id);
        // A bridge that is gone holds nothing to undeclare.
        let _ = self.session.ask.send(FromPage::Drop { id: self.id });
    }
}

impl Session for Bridged {
    fn id(&self) -> String {
        self.0.id.clone()
    }

    fn tokens(&self) -> watch::Receiver<Tokens> {
        self.0.tokens.subscribe()
    }

    fn link_lost(&self) -> watch::Receiver<bool> {
        self.0.link_lost.subscribe()
    }

    fn subscribe(
        &self,
        key: String,
        from_start: bool,
        on_sample: OnSample,
    ) -> Doing<'_, Result<Held, BoxError>> {
        Box::pin(async move {
            let id = self.0.number();
            // Before it is asked: the first samples may come before the
            // bridge says it is declared.
            self.0.lock().samples.insert(id, Arc::from(on_sample));
            let frame = FromPage::Subscribe {
                id,
                session: self.0.id.clone(),
                key,
                from_start,
            };
            let declared = self.0.declare(id, frame).await;
            if declared.is_err() {
                self.0.lock().samples.remove(&id);
            }
            declared
        })
    }

    fn declare_token(&self, key: String) -> Doing<'_, Result<Held, BoxError>> {
        Box::pin(async move {
            let id = self.0.number();
            let frame = FromPage::Token {
                id,
                session: self.0.id.clone(),
                key,
            };
            self.0.declare(id, frame).await
        })
    }

    fn call(
        &self,
        key: String,
        body: Vec<u8>,
        untimed: bool,
        reissue: bool,
    ) -> Doing<'_, Result<Vec<u8>, RpcError>> {
        Box::pin(async move {
            let failed = |why: &str| RpcError::Transport {
                key: key.clone(),
                source: why.into(),
            };
            let body =
                serde_json::from_slice(&body).map_err(|_| failed("the request isn't JSON"))?;
            let id = self.0.number();
            let (replied, reply) = oneshot::channel();
            self.0.lock().calls.insert(id, replied);
            let asked = self.0.ask.send(FromPage::Call {
                id,
                session: self.0.id.clone(),
                key: key.clone(),
                body,
                untimed,
                reissue,
            });
            if asked.is_err() {
                self.0.lock().calls.remove(&id);
            }
            // A bridge that has gone, as it was asked or since, is a
            // service that dropped the call.
            let outcome = match reply.await {
                Ok(outcome) if asked.is_ok() => outcome,
                _ => Outcome::NoReply,
            };
            match outcome {
                Outcome::Answered(reply) => Ok(reply.to_string().into_bytes()),
                Outcome::Refused(refusal) => Err(RpcError::Service(refusal)),
                Outcome::Unavailable => Err(RpcError::Unavailable { key }),
                Outcome::Timeout => Err(RpcError::Timeout { key }),
                Outcome::NoReply => Err(RpcError::NoReply { key }),
                Outcome::Failed(why) => Err(failed(&why)),
            }
        })
    }
}
