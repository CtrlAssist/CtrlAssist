//! The bridge's own end: one page served on a client's sessions.

use std::collections::HashMap;
use std::sync::Arc;

use ctrlassist::DaemonClient;
use ctrlassist::seam::{Held, RpcError, Sample, Session, State, Tokens};
use futures_util::{Stream, StreamExt};
use tokio::sync::{mpsc, watch};
use tokio::task::JoinSet;

use super::{FromBridge, FromPage, Outcome, ROOT};

/// Serves one page on `client`'s sessions until the page's frames end
/// or nothing takes what is said to it: tells it of each session the
/// client has, and passes on what it asks on that session.
///
/// What the page declared is undeclared when it ends, and when the
/// session it was declared on goes; a call still under way then is
/// given up, as the session's own end gives up a client's.
pub async fn serve(
    client: &DaemonClient,
    mut page: impl Stream<Item = FromPage> + Unpin,
    say: mpsc::UnboundedSender<FromBridge>,
) {
    let mut states = client.states();
    loop {
        let state = states.now();
        let said = say.send(match &state {
            State::Connecting => FromBridge::Connecting,
            State::NoDaemon => FromBridge::NoDaemon,
            State::Connected(session) => FromBridge::Connected {
                session: session.id(),
            },
        });
        if said.is_err() {
            return;
        }
        let ended = match state {
            State::Connected(session) => {
                tokio::select! {
                    changed = states.wait_changed() => !changed,
                    () = on_session(&session, &mut page, &say) => true,
                }
            }
            State::Connecting | State::NoDaemon => {
                tokio::select! {
                    changed = states.wait_changed() => !changed,
                    () = without_a_session(&mut page, &say) => true,
                }
            }
        };
        if ended {
            return;
        }
    }
}

/// Refuses what the page asks, until the page's frames end.
async fn without_a_session(
    page: &mut (impl Stream<Item = FromPage> + Unpin),
    say: &mpsc::UnboundedSender<FromBridge>,
) {
    while let Some(frame) = page.next().await {
        refuse(&frame, say, "there is no session");
    }
}

/// Waits for a change of `seen`, and never returns once nothing can
/// change it.
async fn changed<T>(seen: &mut watch::Receiver<T>) {
    if seen.changed().await.is_err() {
        std::future::pending::<()>().await;
    }
}

/// Serves the page on `session`, until the page's frames end or
/// nothing takes what is said to it.
async fn on_session(
    session: &Arc<dyn Session>,
    page: &mut (impl Stream<Item = FromPage> + Unpin),
    say: &mpsc::UnboundedSender<FromBridge>,
) {
    let id = session.id();
    let mut held: HashMap<u64, Held> = HashMap::new();
    let mut calls = JoinSet::new();
    let mut tokens = session.tokens();
    let mut link = session.link_lost();
    loop {
        // Whole, at the start and at each change.
        let keys = {
            let tokens: &Tokens = &tokens.borrow_and_update();
            tokens
                .is_complete()
                .then(|| tokens.keys().cloned().collect())
        };
        let lost = *link.borrow_and_update();
        let told = say
            .send(FromBridge::Tokens {
                session: id.clone(),
                keys,
            })
            .and_then(|()| {
                say.send(FromBridge::Link {
                    session: id.clone(),
                    lost,
                })
            });
        if told.is_err() {
            return;
        }
        loop {
            tokio::select! {
                () = changed(&mut tokens) => break,
                () = changed(&mut link) => break,
                // Only to forget the calls that have ended.
                Some(_) = calls.join_next() => {}
                frame = page.next() => {
                    let Some(frame) = frame else { return };
                    if asked_on(&frame).is_some_and(|asked| asked != id) {
                        refuse(&frame, say, "the session it was asked on has gone");
                        continue;
                    }
                    take(frame, session, &mut held, &mut calls, say).await;
                }
            }
        }
    }
}

/// The session a frame was asked on, if it names one.
fn asked_on(frame: &FromPage) -> Option<&str> {
    match frame {
        FromPage::Call { session, .. }
        | FromPage::Subscribe { session, .. }
        | FromPage::Token { session, .. } => Some(session),
        FromPage::Drop { .. } => None,
    }
}

/// Answers a frame that isn't done, and why.
fn refuse(frame: &FromPage, say: &mpsc::UnboundedSender<FromBridge>, why: &str) {
    let why = why.to_string();
    // A page that has gone is found out where its frames end.
    let _ = match frame {
        FromPage::Call { id, .. } => say.send(FromBridge::Replied {
            id: *id,
            outcome: Outcome::Failed(why),
        }),
        FromPage::Subscribe { id, .. } | FromPage::Token { id, .. } => {
            say.send(FromBridge::Undeclared { id: *id, why })
        }
        FromPage::Drop { .. } => Ok(()),
    };
}

/// Does what a frame asks on `session`.
async fn take(
    frame: FromPage,
    session: &Arc<dyn Session>,
    held: &mut HashMap<u64, Held>,
    calls: &mut JoinSet<()>,
    say: &mpsc::UnboundedSender<FromBridge>,
) {
    let key = match &frame {
        FromPage::Call { key, .. }
        | FromPage::Subscribe { key, .. }
        | FromPage::Token { key, .. } => Some(key),
        FromPage::Drop { .. } => None,
    };
    if key.is_some_and(|key| !key.starts_with(ROOT)) {
        return refuse(&frame, say, "not a key the bridge passes on");
    }
    match frame {
        FromPage::Call {
            id,
            key,
            body,
            untimed,
            reissue,
            ..
        } => {
            let (session, say) = (Arc::clone(session), say.clone());
            calls.spawn(async move {
                let body = body.to_string().into_bytes();
                let outcome = session.call(key, body, untimed, reissue).await;
                let _ = say.send(FromBridge::Replied {
                    id,
                    outcome: outcome_of(outcome),
                });
            });
        }
        FromPage::Subscribe {
            id,
            key,
            from_start,
            ..
        } => {
            let samples = say.clone();
            let on_sample = move |sample: Sample| {
                // A body that isn't JSON isn't one of this protocol's.
                let body = match sample.body {
                    Some(body) => match serde_json::from_slice(&body) {
                        Ok(body) => Some(body),
                        Err(_) => return,
                    },
                    None => None,
                };
                let _ = samples.send(FromBridge::Sample {
                    id,
                    key: sample.key,
                    body,
                });
            };
            let declared = session
                .subscribe(key, from_start, Box::new(on_sample))
                .await;
            declared_as(id, declared.map_err(|error| error.to_string()), held, say);
        }
        FromPage::Token { id, key, .. } => {
            let declared = session.declare_token(key).await;
            declared_as(id, declared.map_err(|error| error.to_string()), held, say);
        }
        FromPage::Drop { id } => {
            held.remove(&id);
        }
    }
}

/// Keeps what was declared under `id`, and says whether it was.
fn declared_as(
    id: u64,
    declared: Result<Held, String>,
    held: &mut HashMap<u64, Held>,
    say: &mpsc::UnboundedSender<FromBridge>,
) {
    let _ = say.send(match declared {
        Ok(declared) => {
            held.insert(id, declared);
            FromBridge::Declared { id }
        }
        Err(why) => FromBridge::Undeclared { id, why },
    });
}

/// A call's end as the page is told it.
fn outcome_of(outcome: Result<Vec<u8>, RpcError>) -> Outcome {
    match outcome {
        Ok(reply) => match serde_json::from_slice(&reply) {
            Ok(reply) => Outcome::Answered(reply),
            Err(error) => Outcome::Failed(format!("the reply isn't JSON: {error}")),
        },
        Err(RpcError::Service(refusal)) => Outcome::Refused(refusal),
        Err(RpcError::Unavailable { .. }) => Outcome::Unavailable,
        Err(RpcError::Timeout { .. }) => Outcome::Timeout,
        Err(RpcError::NoReply { .. }) => Outcome::NoReply,
        Err(error) => Outcome::Failed(error.to_string()),
    }
}
