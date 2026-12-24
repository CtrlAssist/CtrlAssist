//! Clients saying they are there, and the list of those that do.
//!
//! Each client that stays connected declares one liveliness token on its
//! session, whose key says its kind, the instance it is and its release:
//! there is nothing else to ask it. The daemon relays the tokens, and a
//! client's [link](crate::link) holds every one its daemon has, so the
//! list is read from there. A token is one session's, and so one
//! lifetime of the daemon's: it is declared again, by another instance's
//! name, on the session the next daemon has.

use std::sync::Arc;

use ctrlassist_protocol::payload::{Client, ClientKind};
use ctrlassist_protocol::{VERSION, keys};
use tokio::sync::broadcast;
use tracing::warn;
use zenoh::Session;
use zenoh::liveliness::LivelinessToken;

use crate::link::{Current, Link};
use crate::task::Task;
use crate::{Error, Result, StateEvent};

/// A client's saying it is there, for as long as this is kept.
#[derive(Debug)]
#[must_use = "dropping it withdraws the client's token: the client is no longer listed"]
pub struct Announcement {
    _said: Said,
}

#[derive(Debug)]
enum Said {
    /// On one session, whose token this is.
    On { _token: LivelinessToken },
    /// On each session of a link, which is kept so that the saying
    /// outlasts the client it was asked of.
    OnEach { _declaring: Task, _link: Link },
}

impl Announcement {
    /// Says on `session` that a client of `kind` is there, until this is
    /// dropped or the session goes. For a client that serves something
    /// on the session and says so only once that is declared, as the
    /// tray does; any other asks
    /// [`DaemonClient::announce`](crate::DaemonClient::announce).
    ///
    /// # Errors
    ///
    /// Fails only with [`Error::Transport`].
    pub async fn on(session: &Session, kind: ClientKind) -> Result<Self> {
        Ok(Self {
            _said: Said::On {
                _token: declare(session, kind).await?,
            },
        })
    }

    /// Says so on each session `link` has, for as long as this is kept.
    pub(crate) fn on_each(link: &Link, kind: ClientKind) -> Self {
        let declaring = link.on_each(move |linked| async move {
            declare(&linked.session, kind)
                .await
                .map_err(|error| warn!(%error, "this client isn't listed on this session"))
                .ok()
        });
        Self {
            _said: Said::OnEach {
                _declaring: declaring,
                _link: link.clone(),
            },
        }
    }
}

async fn declare(session: &Session, kind: ClientKind) -> Result<LivelinessToken> {
    let key = keys::client_alive(kind.as_str(), &session.zid().to_string(), VERSION)
        .expect("a kind's word, a session's id and this release are each a key's segment");
    session
        .liveliness()
        .declare_token(key)
        .await
        .map_err(|e| Error::transport("declare this client's liveliness token", e))
}

/// The clients that say they are there, read from the link's tokens,
/// with each change of them said for as long as a copy is kept.
#[derive(Debug, Clone)]
pub(crate) struct Clients {
    link: Link,
    _watching: Arc<Task>,
}

impl Clients {
    /// Says each change of the clients on `link` to `events`.
    pub(crate) fn start(link: &Link, events: broadcast::Sender<StateEvent>) -> Self {
        let mut sessions = link.sessions();
        let watching = Task::spawn(async move {
            let mut last = Vec::new();
            loop {
                let current = sessions.borrow_and_update().clone();
                let mut tokens = match &current {
                    Current::Linked(linked) => Some(linked.tokens()),
                    Current::Looking | Current::Nobody => None,
                };
                // Until the link has something else.
                let there = loop {
                    let now = tokens
                        .as_mut()
                        .map(|tokens| clients(tokens.borrow_and_update().iter()))
                        .unwrap_or_default();
                    if now != last {
                        last = now;
                        // Nobody may be watching.
                        let _ = events.send(StateEvent::ClientsChanged);
                    }
                    tokio::select! {
                        // Its tokens ending is the session let go of,
                        // which the link says next.
                        changed = async { tokens.as_mut()?.changed().await.ok() }, if tokens.is_some() => {
                            if changed.is_none() {
                                tokens = None;
                            }
                        }
                        changed = sessions.changed() => break changed.is_ok(),
                    }
                };
                if !there {
                    return;
                }
            }
        });
        Self {
            link: link.clone(),
            _watching: Arc::new(watching),
        }
    }

    /// The clients there now, in order of kind, instance and release.
    pub(crate) fn listed(&self) -> Vec<Client> {
        self.link
            .now()
            .map(|linked| clients(linked.tokens().borrow().iter()))
            .unwrap_or_default()
    }
}

/// The clients among `tokens`, which are in order: a token that isn't a
/// client's, or isn't one this release can read, is none.
fn clients<'a>(tokens: impl Iterator<Item = &'a String>) -> Vec<Client> {
    tokens.filter_map(|key| Client::of_key(key)).collect()
}
