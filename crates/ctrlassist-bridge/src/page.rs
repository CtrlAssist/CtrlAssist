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
        waiting.ended = true;
        waiting.calls.clear();
        waiting.declaring.clear();
        waiting.samples.clear();
    }
}

/// What a session waits on the bridge for.
#[derive(Default)]
struct Waiting {
    /// Whether the bridge no longer has the session: nothing more is
    /// asked on it, there being nobody to answer.
    ended: bool,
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
        let gone = || BoxError::from("the bridge no longer has the session");
        {
            let mut waiting = self.lock();
            if waiting.ended {
                return Err(gone());
            }
            waiting.declaring.insert(id, declared);
        }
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
            {
                let mut waiting = self.0.lock();
                // On a session the bridge no longer has, nobody answers.
                if waiting.ended {
                    return Err(RpcError::NoReply { key });
                }
                waiting.calls.insert(id, replied);
            }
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

#[cfg(test)]
mod tests {
    use ctrlassist_protocol::error::{ErrorCode, WireError};
    use futures_util::stream;
    use serde_json::json;

    use super::*;

    /// A carrier fed frames by hand: what the page asks, what it is
    /// told, and the client's sessions.
    struct Fed {
        asked: mpsc::UnboundedReceiver<FromPage>,
        tell: Option<mpsc::UnboundedSender<FromBridge>>,
        states: watch::Receiver<State>,
    }

    impl Fed {
        fn new() -> Self {
            let (ask, asked) = mpsc::unbounded_channel();
            let (tell, mut told) = mpsc::unbounded_channel();
            let (carrier, states) = Carrier::new();
            tokio::spawn(async move {
                let frames = stream::poll_fn(move |context| told.poll_recv(context));
                carrier.run(ask, frames).await;
            });
            Self {
                asked,
                tell: Some(tell),
                states,
            }
        }

        fn tell(&self, frame: FromBridge) {
            self.tell.as_ref().unwrap().send(frame).unwrap();
        }

        /// The session the bridge says it has, once the client has it.
        async fn session(&mut self, id: &str) -> Arc<dyn Session> {
            self.tell(FromBridge::Connected {
                session: id.to_string(),
            });
            let state = self
                .states
                .wait_for(|state| matches!(state, State::Connected(session) if session.id() == id))
                .await
                .unwrap();
            let State::Connected(session) = &*state else {
                unreachable!("waited for it")
            };
            Arc::clone(session)
        }
    }

    #[tokio::test]
    async fn a_session_is_told_its_tokens_and_its_link_and_no_other_s() {
        let mut fed = Fed::new();
        let session = fed.session("one").await;
        let (mut tokens, mut link) = (session.tokens(), session.link_lost());
        assert!(!tokens.borrow().is_complete());
        // Another session's are not this one's.
        fed.tell(FromBridge::Tokens {
            session: "another".to_string(),
            keys: Some(vec!["ctrlassist/alive/daemon".to_string()]),
        });
        fed.tell(FromBridge::Link {
            session: "another".to_string(),
            lost: true,
        });
        fed.tell(FromBridge::Tokens {
            session: "one".to_string(),
            keys: Some(vec!["ctrlassist/alive/daemon".to_string()]),
        });
        tokens.wait_for(Tokens::is_complete).await.unwrap();
        assert_eq!(tokens.borrow().keys().count(), 1);
        assert!(!*link.borrow());
        fed.tell(FromBridge::Tokens {
            session: "one".to_string(),
            keys: None,
        });
        tokens
            .wait_for(|tokens| !tokens.is_complete())
            .await
            .unwrap();
        fed.tell(FromBridge::Link {
            session: "one".to_string(),
            lost: true,
        });
        link.wait_for(|lost| *lost).await.unwrap();

        // The next session, or none, ends this one: its tokens are none.
        fed.tell(FromBridge::NoDaemon);
        fed.states
            .wait_for(|state| matches!(state, State::NoDaemon))
            .await
            .unwrap();
        fed.tell(FromBridge::Connecting);
        fed.states
            .wait_for(|state| matches!(state, State::Connecting))
            .await
            .unwrap();
        assert_eq!(tokens.borrow().keys().count(), 0);
    }

    #[tokio::test]
    async fn a_call_ends_as_the_bridge_says_it_did() {
        let mut fed = Fed::new();
        let session = fed.session("one").await;
        let key = || "ctrlassist/rpc/daemon/info".to_string();
        let refusal = WireError::bad_request("no");
        for (outcome, wanted) in [
            (Outcome::Answered(json!({"a": 1})), "answered"),
            (Outcome::Refused(refusal.clone()), "refused"),
            (Outcome::Unavailable, "unavailable"),
            (Outcome::Timeout, "timeout"),
            (Outcome::NoReply, "no reply"),
            (Outcome::Failed("why".to_string()), "failed"),
        ] {
            let calling = {
                let session = Arc::clone(&session);
                tokio::spawn(
                    async move { session.call(key(), b"null".to_vec(), true, false).await },
                )
            };
            let Some(FromPage::Call {
                id,
                session: on,
                untimed: true,
                reissue: false,
                ..
            }) = fed.asked.recv().await
            else {
                panic!("the call wasn't asked");
            };
            assert_eq!(on, "one");
            // A reply to a call nobody made is dropped.
            fed.tell(FromBridge::Replied {
                id: id + 1000,
                outcome: Outcome::Timeout,
            });
            fed.tell(FromBridge::Replied { id, outcome });
            let ended = calling.await.unwrap();
            let said = match &ended {
                Ok(reply) => {
                    assert_eq!(reply, br#"{"a":1}"#);
                    "answered"
                }
                Err(RpcError::Service(error)) => {
                    assert_eq!(error.code, ErrorCode::BadRequest);
                    "refused"
                }
                Err(RpcError::Unavailable { .. }) => "unavailable",
                Err(RpcError::Timeout { .. }) => "timeout",
                Err(RpcError::NoReply { .. }) => "no reply",
                Err(RpcError::Transport { .. }) => "failed",
                Err(other) => panic!("{other:?}"),
            };
            assert_eq!(said, wanted);
        }

        // A request that isn't JSON is never asked.
        let unasked = session.call(key(), b"not json".to_vec(), false, false);
        assert!(matches!(unasked.await, Err(RpcError::Transport { .. })));

        // A call under way as the bridge goes was dropped by it.
        let calling = {
            let session = Arc::clone(&session);
            tokio::spawn(async move { session.call(key(), b"null".to_vec(), false, false).await })
        };
        assert!(matches!(
            fed.asked.recv().await,
            Some(FromPage::Call { .. })
        ));
        fed.tell.take();
        assert!(matches!(
            calling.await.unwrap(),
            Err(RpcError::NoReply { .. })
        ));
        fed.states
            .wait_for(|state| matches!(state, State::Connecting))
            .await
            .unwrap();
        // And one asked after it has gone.
        let after = session.call(key(), b"null".to_vec(), false, false).await;
        assert!(matches!(after, Err(RpcError::NoReply { .. })));
        assert!(session.declare_token(key()).await.is_err());
    }

    #[tokio::test]
    async fn what_is_declared_is_held_until_dropped_and_a_sample_may_come_first() {
        let mut fed = Fed::new();
        let session = fed.session("one").await;
        let (samples, mut taken) = mpsc::unbounded_channel();
        let subscribing = {
            let session = Arc::clone(&session);
            tokio::spawn(async move {
                let on_sample: OnSample = Box::new(move |sample| {
                    let _ = samples.send(sample);
                });
                session
                    .subscribe("ctrlassist/daemon".to_string(), true, on_sample)
                    .await
            })
        };
        let Some(FromPage::Subscribe {
            id,
            from_start: true,
            ..
        }) = fed.asked.recv().await
        else {
            panic!("the subscription wasn't asked");
        };
        // Its history comes before it is said to be declared.
        fed.tell(FromBridge::Sample {
            id,
            key: "ctrlassist/daemon".to_string(),
            body: Some(json!(1)),
        });
        assert_eq!(taken.recv().await.unwrap().body.as_deref(), Some(&b"1"[..]));
        fed.tell(FromBridge::Declared { id });
        let held = subscribing.await.unwrap().unwrap();
        fed.tell(FromBridge::Sample {
            id,
            key: "ctrlassist/daemon".to_string(),
            body: None,
        });
        assert_eq!(taken.recv().await.unwrap().body, None);
        drop(held);
        assert_eq!(fed.asked.recv().await, Some(FromPage::Drop { id }));

        // One the bridge doesn't declare says why, and takes no sample.
        let refused = {
            let session = Arc::clone(&session);
            tokio::spawn(async move {
                session
                    .subscribe("elsewhere".to_string(), false, Box::new(|_| {}))
                    .await
            })
        };
        let Some(FromPage::Subscribe { id, .. }) = fed.asked.recv().await else {
            panic!("the subscription wasn't asked");
        };
        fed.tell(FromBridge::Undeclared {
            id,
            why: "not a key the bridge passes on".to_string(),
        });
        let why = refused.await.unwrap().unwrap_err();
        assert_eq!(why.to_string(), "not a key the bridge passes on");

        // A token is declared and held the same way.
        let declaring = {
            let session = Arc::clone(&session);
            tokio::spawn(async move {
                session
                    .declare_token("ctrlassist/alive/x".to_string())
                    .await
            })
        };
        let Some(FromPage::Token { id, .. }) = fed.asked.recv().await else {
            panic!("the token wasn't asked");
        };
        fed.tell(FromBridge::Declared { id });
        drop(declaring.await.unwrap().unwrap());
        assert_eq!(fed.asked.recv().await, Some(FromPage::Drop { id }));
        assert!(format!("{session:?}").contains("one"));
    }
}
