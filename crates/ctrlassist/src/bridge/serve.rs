//! The bridge's own end: one page served on a client's connection.

use std::collections::HashMap;
use std::sync::Arc;

use ctrlassist_protocol::caller::RpcError;
use futures_util::{Stream, StreamExt};
use tokio::sync::mpsc;
use tokio::task::JoinSet;

use super::{FromBridge, FromPage, Outcome, ROOT};
use crate::DaemonClient;
use crate::connection::{self, ConnectionState, DaemonSession, Subscription, Token};

/// Something the page had declared on a session, kept until the page
/// drops it or the session goes.
enum Held {
    Subscription { _held: Subscription },
    Token { _held: Token },
}

/// Serves one page on `client`'s connection until the page's frames end
/// or nothing takes what is said to it: tells it of each session the
/// connection has, and passes on what it asks on that session.
///
/// What the page declared is undeclared when it ends, and when the
/// session it was declared on goes; a call still under way then is
/// given up, as the session's own end gives up a client's.
pub async fn serve(
    client: &DaemonClient,
    mut page: impl Stream<Item = FromPage> + Unpin,
    say: mpsc::UnboundedSender<FromBridge>,
) {
    let mut states = client.connection().subscribe();
    loop {
        let state = states.borrow_and_update().clone();
        let session = state.session();
        let said = say.send(match &state {
            ConnectionState::Connecting => FromBridge::Connecting,
            ConnectionState::NoDaemon => FromBridge::NoDaemon,
            ConnectionState::Connected(session) => FromBridge::Connected {
                session: session.id().to_string(),
            },
        });
        if said.is_err() {
            return;
        }
        let ended = match session {
            Some(session) => on_session(&session, &mut states, &mut page, &say).await,
            None => without_a_session(&mut states, &mut page, &say).await,
        };
        if ended {
            return;
        }
    }
}

/// Refuses what the page asks until the connection's state changes.
/// Returns whether the page is to be served no longer.
async fn without_a_session(
    states: &mut tokio::sync::watch::Receiver<ConnectionState>,
    page: &mut (impl Stream<Item = FromPage> + Unpin),
    say: &mpsc::UnboundedSender<FromBridge>,
) -> bool {
    loop {
        tokio::select! {
            changed = states.changed() => return changed.is_err(),
            frame = page.next() => match frame {
                Some(frame) => refuse(&frame, say, "there is no session"),
                None => return true,
            },
        }
    }
}

/// Serves the page on `session` until the connection's state changes.
/// Returns whether the page is to be served no longer.
async fn on_session(
    session: &Arc<DaemonSession>,
    states: &mut tokio::sync::watch::Receiver<ConnectionState>,
    page: &mut (impl Stream<Item = FromPage> + Unpin),
    say: &mpsc::UnboundedSender<FromBridge>,
) -> bool {
    let id = session.id().to_string();
    let mut held: HashMap<u64, Held> = HashMap::new();
    let mut calls = JoinSet::new();
    let mut tokens = session.tokens();
    let mut link = session.link_lost();
    loop {
        // Whole, at the start and at each change.
        let keys = {
            let tokens = tokens.borrow_and_update();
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
            return true;
        }
        loop {
            tokio::select! {
                changed = states.changed() => return changed.is_err(),
                () = connection::wait_changed(&mut tokens) => break,
                changed = link.changed() => if changed.is_ok() { break },
                // Only to forget the calls that have ended.
                Some(_) = calls.join_next() => {}
                frame = page.next() => {
                    let Some(frame) = frame else { return true };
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
    session: &Arc<DaemonSession>,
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
                let outcome = session.call_raw(&key, &body, untimed, reissue).await;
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
            let on_sample = move |sample: connection::Sample| {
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
            let declared = if from_start {
                session.subscribe_from_start(key, on_sample).await
            } else {
                session.subscribe(key, on_sample).await
            };
            let _ = say.send(match declared {
                Ok(subscription) => {
                    held.insert(
                        id,
                        Held::Subscription {
                            _held: subscription,
                        },
                    );
                    FromBridge::Declared { id }
                }
                Err(error) => FromBridge::Undeclared {
                    id,
                    why: error.to_string(),
                },
            });
        }
        FromPage::Token { id, key, .. } => {
            let _ = say.send(match session.declare_token(key).await {
                Ok(token) => {
                    held.insert(id, Held::Token { _held: token });
                    FromBridge::Declared { id }
                }
                Err(error) => FromBridge::Undeclared {
                    id,
                    why: error.to_string(),
                },
            });
        }
        FromPage::Drop { id } => {
            held.remove(&id);
        }
    }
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
