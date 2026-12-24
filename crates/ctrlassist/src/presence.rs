//! Clients saying they are there, and the list of those that do.
//!
//! Each client that stays connected declares one liveliness token on its
//! link, whose key says its kind, the instance it is and its release:
//! there is nothing else to ask it. The daemon relays the tokens, so any
//! client reads the list from a subscription. A token is one session's,
//! and so one lifetime of the daemon's: it is declared again, by another
//! instance's name, on the session the next daemon has.

use std::collections::BTreeSet;
use std::sync::{Arc, Mutex};

use ctrlassist_protocol::payload::{Client, ClientKind};
use ctrlassist_protocol::{VERSION, keys};
use tokio::sync::{broadcast, mpsc, watch};
use tokio::task::JoinHandle;
use tracing::warn;
use zenoh::Session;
use zenoh::liveliness::LivelinessToken;
use zenoh::sample::{Sample, SampleKind};

use crate::link::{Link, Linked};
use crate::{Error, Result, StateEvent};

/// A client's saying it is there, for as long as this is kept.
#[derive(Debug)]
#[must_use = "dropping it withdraws the client's token: the client is no longer listed"]
pub struct Presence {
    /// The token, where it was declared on one session.
    _token: Option<LivelinessToken>,
    /// What declares it on each session of a link, and holds it.
    declaring: Option<JoinHandle<()>>,
}

impl Drop for Presence {
    fn drop(&mut self) {
        if let Some(declaring) = &self.declaring {
            declaring.abort();
        }
    }
}

impl Presence {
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
            _token: Some(declare(session, kind).await?),
            declaring: None,
        })
    }

    /// Says so on each session `link` has, for as long as this is kept.
    pub(crate) fn following(link: &Link, kind: ClientKind) -> Self {
        let mut sessions = link.sessions();
        let declaring = tokio::spawn(async move {
            loop {
                let linked = sessions.borrow_and_update().clone();
                let token = match &linked {
                    Some(linked) => declare(&linked.session, kind)
                        .await
                        .map_err(|error| warn!(%error, "this client isn't listed on this link"))
                        .ok(),
                    None => None,
                };
                // Held until the link has another session, or is let go.
                let there = sessions.changed().await.is_ok();
                drop(token);
                if !there {
                    return;
                }
            }
        });
        Self {
            _token: None,
            declaring: Some(declaring),
        }
    }
}

async fn declare(session: &Session, kind: ClientKind) -> Result<LivelinessToken> {
    let key = keys::client_alive(kind.as_str(), &session.zid().to_string(), VERSION).ok_or(
        Error::Transport {
            what: "name this client's liveliness token",
            source: None,
        },
    )?;
    session
        .liveliness()
        .declare_token(key)
        .await
        .map_err(|e| Error::transport("declare this client's liveliness token", e))
}

/// The clients that say they are there, kept current for as long as a
/// copy is.
#[derive(Debug, Clone)]
pub(crate) struct Clients {
    listed: Arc<Mutex<BTreeSet<Client>>>,
    _listing: Arc<Listing>,
}

/// Ends the task that keeps the list when dropped.
#[derive(Debug)]
struct Listing(JoinHandle<()>);

impl Drop for Listing {
    fn drop(&mut self) {
        self.0.abort();
    }
}

impl Clients {
    /// Lists the clients on each session of `link`, and says each change
    /// to `events`.
    pub(crate) fn start(link: &Link, events: broadcast::Sender<StateEvent>) -> Self {
        let sessions = link.clone_sessions();
        // A session its caller gave is read once and at once, by a
        // command: its list starts from what the daemon held as the
        // session was given, which is all of them. One that is followed
        // hears them from its subscription alone, whose history a token
        // gone since the session opened isn't in.
        let held: BTreeSet<Client> = match &*sessions.watch.borrow() {
            Some(linked) if sessions.kept => linked.held().filter_map(Client::of_key).collect(),
            _ => BTreeSet::new(),
        };
        let listed = Arc::new(Mutex::new(held));
        let listing = tokio::spawn(list(sessions.watch, Arc::clone(&listed), events));
        Self {
            listed,
            _listing: Arc::new(Listing(listing)),
        }
    }

    /// The clients there now, in order of kind, instance and release.
    pub(crate) fn listed(&self) -> Vec<Client> {
        lock(&self.listed).iter().cloned().collect()
    }
}

fn lock(listed: &Mutex<BTreeSet<Client>>) -> std::sync::MutexGuard<'_, BTreeSet<Client>> {
    listed
        .lock()
        .expect("nothing panics while the clients' list is held")
}

/// Keeps `listed` at what each session hears, emptied as the session
/// goes.
async fn list(
    mut sessions: watch::Receiver<Option<Arc<Linked>>>,
    listed: Arc<Mutex<BTreeSet<Client>>>,
    events: broadcast::Sender<StateEvent>,
) {
    let changed = |change: &dyn Fn(&mut BTreeSet<Client>) -> bool| {
        if change(&mut lock(&listed)) {
            // Nobody may be watching.
            let _ = events.send(StateEvent::ClientsChanged);
        }
    };
    loop {
        let linked = sessions.borrow_and_update().clone();
        let Some(linked) = linked else {
            if sessions.changed().await.is_err() {
                return;
            }
            continue;
        };
        let (edges, mut tokens) = mpsc::unbounded_channel();
        let subscriber = linked
            .session
            .liveliness()
            .declare_subscriber(keys::client_alive_wild())
            .callback(move |sample: Sample| {
                // Nobody is reading once the session is let go.
                let _ = edges.send(sample);
            })
            .history(true)
            .await
            .map_err(|error| warn!(%error, "the clients on this link can't be listed"))
            .ok();
        let there = loop {
            let sample = tokio::select! {
                sample = tokens.recv(), if subscriber.is_some() => sample,
                changed = sessions.changed() => break changed.is_ok(),
            };
            let Some(sample) = sample else {
                break sessions.changed().await.is_ok();
            };
            let Some(client) = Client::of_key(sample.key_expr().as_str()) else {
                continue;
            };
            match sample.kind() {
                SampleKind::Put => changed(&|listed| listed.insert(client.clone())),
                SampleKind::Delete => changed(&|listed| listed.remove(&client)),
            }
        };
        drop(subscriber);
        changed(&|listed| {
            let any = !listed.is_empty();
            listed.clear();
            any
        });
        if !there {
            return;
        }
    }
}
