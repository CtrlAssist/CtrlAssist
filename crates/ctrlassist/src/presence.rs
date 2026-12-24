//! Clients saying they are there, and the list of those that do.
//!
//! PerSession client that stays connected declares one liveliness token on its
//! session, whose key says its kind, the instance it is and its version:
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

use crate::connection::{self, Connection, LivelinessTokens, PerSession};
use crate::task::Task;
use crate::{Error, Result, StateEvent};

/// A client's saying it is there, for as long as this is kept.
#[derive(Debug)]
#[must_use = "dropping it withdraws the client's token: the client is no longer listed"]
pub struct Announcement {
    _declared: Declared,
}

#[derive(Debug)]
enum Declared {
    /// On one session, whose token this is.
    Once { _token: LivelinessToken },
    /// On each session of a link.
    PerSession { _declaring: PerSession },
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
    pub async fn declare(session: &Session, kind: ClientKind) -> Result<Self> {
        Ok(Self {
            _declared: Declared::Once {
                _token: declare_token(session, kind).await?,
            },
        })
    }

    /// Says so on each session `link` has, for as long as this is kept.
    pub(crate) fn declare_per_session(connection: &Connection, kind: ClientKind) -> Self {
        let declaring = connection.declare_per_session(move |session| async move {
            declare_token(&session.zenoh, kind)
                .await
                .map_err(|error| warn!(%error, "this client isn't listed on this session"))
                .ok()
        });
        Self {
            _declared: Declared::PerSession {
                _declaring: declaring,
            },
        }
    }
}

async fn declare_token(session: &Session, kind: ClientKind) -> Result<LivelinessToken> {
    let key = keys::client_alive(kind.as_str(), &session.zid().to_string(), VERSION)
        .expect("a kind's word, a session's id and this version are each a key's segment");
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
    connection: Connection,
    _watching: Arc<Task>,
}

impl Clients {
    /// Says each change of the clients on `link` to `events`.
    pub(crate) fn start(connection: &Connection, events: broadcast::Sender<StateEvent>) -> Self {
        let mut sessions = connection.subscribe();
        let watching = Task::spawn(async move {
            let mut last = Vec::new();
            loop {
                let session = sessions.borrow_and_update().session();
                let mut tokens = session.as_ref().map(|session| session.tokens());
                // Until the link has something else.
                let there = loop {
                    let now = tokens
                        .as_mut()
                        .map(|tokens| clients(&tokens.borrow_and_update()))
                        .unwrap_or_default();
                    if now != last {
                        last = now;
                        // Nobody may be watching.
                        let _ = events.send(StateEvent::ClientsChanged);
                    }
                    let tokens_changed = async {
                        match tokens.as_mut() {
                            Some(tokens) => connection::wait_changed(tokens).await,
                            None => std::future::pending().await,
                        }
                    };
                    tokio::select! {
                        () = tokens_changed => {}
                        changed = sessions.changed() => break changed.is_ok(),
                    }
                };
                if !there {
                    return;
                }
            }
        });
        Self {
            connection: connection.clone(),
            _watching: Arc::new(watching),
        }
    }

    /// The clients there now, in order of kind, instance and version.
    pub(crate) fn list(&self) -> Vec<Client> {
        self.connection
            .session()
            .map(|session| clients(&session.tokens().borrow()))
            .unwrap_or_default()
    }
}

/// The clients among `tokens`, which are in order: a token that isn't a
/// client's, or isn't one this release can read, is none.
fn clients(tokens: &LivelinessTokens) -> Vec<Client> {
    tokens
        .keys()
        .filter_map(|key| Client::from_key(key))
        .collect()
}
