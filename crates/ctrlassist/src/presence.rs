//! Announcing a client to the daemon's other clients, and listing the
//! clients that have announced themselves.
//!
//! Each client that stays connected declares one liveliness token on its
//! session. The token's key carries the client's kind, its instance and
//! its version, and there is nothing else to ask the client. The daemon
//! relays the tokens, and a client's [connection] holds every one its
//! daemon has, so the list is read from there.
//!
//! A token belongs to one session, and so to one lifetime of the daemon.
//! It is declared again, under another instance, on the session opened
//! to the next daemon.
//!
//! [connection]: crate::connection

use std::sync::Arc;

use ctrlassist_protocol::payload::{Client, ClientKind};
use ctrlassist_protocol::{VERSION, keys};
use tokio::sync::broadcast;
use tracing::warn;
use zenoh::Session;
use zenoh::liveliness::LivelinessToken;

use crate::connection::{self, Connection, LivelinessTokens, PerSessionHandle};
use crate::task::Task;
use crate::{Error, Result, StateEvent};

/// A client's announcement that it is connected. The client is listed
/// for as long as this is kept.
#[derive(Debug)]
#[must_use = "dropping it withdraws the client's token: the client is no longer listed"]
pub struct Announcement {
    _declaration: Declaration,
}

#[derive(Debug)]
enum Declaration {
    /// Declared on one session, which this token belongs to.
    Once { _token: LivelinessToken },
    /// Declared on each session of a connection.
    PerSession { _declaring: PerSessionHandle },
}

impl Announcement {
    /// Announces a client of `kind` on `session`, until the returned
    /// value is dropped or the session closes.
    ///
    /// For a client that serves something on the session and should be
    /// listed only once that is declared, as the tray is. Any other
    /// client calls [`DaemonClient::announce`](crate::DaemonClient::announce).
    ///
    /// # Errors
    ///
    /// Fails only with [`Error::Transport`].
    pub async fn declare(session: &Session, kind: ClientKind) -> Result<Self> {
        Ok(Self {
            _declaration: Declaration::Once {
                _token: declare_token(session, kind).await?,
            },
        })
    }

    /// Announces a client of `kind` on each session `connection` has,
    /// for as long as the returned value is kept.
    pub(crate) fn declare_per_session(connection: &Connection, kind: ClientKind) -> Self {
        let declaring = connection.declare_per_session(move |session| async move {
            declare_token(&session.zenoh, kind)
                .await
                .map_err(|error| {
                    warn!(
                        error = &error as &(dyn std::error::Error + 'static),
                        "this client isn't listed on this session"
                    );
                })
                .ok()
        });
        Self {
            _declaration: Declaration::PerSession {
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
        .map_err(|e| Error::transport("couldn't declare this client's liveliness token", e))
}

/// The announced clients, read from the connection's liveliness tokens.
/// Sends [`StateEvent::ClientsChanged`] on each change for as long as a
/// clone is kept.
#[derive(Debug, Clone)]
pub(crate) struct Clients {
    connection: Connection,
    _watching: Arc<Task>,
}

impl Clients {
    /// Starts watching the clients on `connection`, sending each change
    /// to `events`.
    pub(crate) fn start(connection: &Connection, events: broadcast::Sender<StateEvent>) -> Self {
        let mut states = connection.subscribe();
        let watching = Task::spawn(async move {
            let mut last = Vec::new();
            loop {
                let session = states.borrow_and_update().session();
                let mut tokens = session.as_ref().map(|session| session.tokens());
                // Follow this session's tokens until the connection's
                // state changes.
                let there = loop {
                    let now = tokens
                        .as_mut()
                        .map(|tokens| clients(&tokens.borrow_and_update()))
                        .unwrap_or_default();
                    if now != last {
                        last = now;
                        // The send fails if nobody is watching, which
                        // is fine.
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
                        changed = states.changed() => break changed.is_ok(),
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

    /// Returns the clients connected now, ordered by kind, instance and
    /// version.
    pub(crate) fn list(&self) -> Vec<Client> {
        self.connection
            .session()
            .map(|session| clients(&session.tokens().borrow()))
            .unwrap_or_default()
    }
}

/// Returns the clients among `tokens`, in the tokens' order. A token
/// that isn't a client's, or that this version can't parse, is skipped.
fn clients(tokens: &LivelinessTokens) -> Vec<Client> {
    tokens
        .keys()
        .filter_map(|key| Client::from_key(key))
        .collect()
}
