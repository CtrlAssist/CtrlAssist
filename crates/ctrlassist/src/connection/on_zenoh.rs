//! zenoh as what carries a session: the session itself, how its tokens
//! are kept, and the connection that opens one for each lifetime of the
//! daemon. The module above has why each is as it is.

use std::collections::BTreeSet;
use std::path::Path;
use std::sync::Arc;

use ctrlassist_protocol::caller::Caller;
use ctrlassist_protocol::keys;
use tokio::sync::watch;
use tracing::{debug, error, warn};
use zenoh::Session;
use zenoh::pubsub::Subscriber;
use zenoh::sample::SampleKind;
use zenoh::session::LinkEventsListener;
use zenoh_ext::{AdvancedSubscriberBuilderExt, HistoryConfig, RecoveryConfig};

use super::open::{ZenohOpener, open_next_session};
use super::socket::{SocketWatcher, WatchSocket};
use super::{
    Connection, ConnectionState, DaemonSession, LivelinessTokens, TokenChange, TokenKind,
    wait_closed,
};
use crate::seam::{self, Doing, Held, OnSample, RpcError, Sample};
use crate::task::Task;
use crate::{BoxError, Error, Result, Service};

/// A zenoh session on the daemon's socket, with the rpc caller on it and
/// the liveliness tokens its daemon holds.
#[derive(Debug)]
struct ZenohSession {
    zenoh: Session,
    caller: Caller,
    tokens: watch::Receiver<LivelinessTokens>,
    link_lost: watch::Receiver<bool>,
}

impl From<zenoh::sample::Sample> for Sample {
    fn from(sample: zenoh::sample::Sample) -> Self {
        Self {
            key: sample.key_expr().to_string(),
            body: match sample.kind() {
                SampleKind::Put => Some(sample.payload().to_bytes().into_owned()),
                SampleKind::Delete => None,
            },
        }
    }
}

/// Declares the liveliness token `key` on `session`.
pub(crate) async fn declare_token(session: &Session, key: String) -> Result<Held> {
    match session.liveliness().declare_token(key).await {
        Ok(declared) => Ok(Box::new(declared)),
        Err(e) => Err(Error::transport(
            "couldn't declare this client's liveliness token",
            e,
        )),
    }
}

impl seam::Session for ZenohSession {
    fn id(&self) -> String {
        self.zenoh.zid().to_string()
    }

    fn tokens(&self) -> watch::Receiver<LivelinessTokens> {
        self.tokens.clone()
    }

    fn link_lost(&self) -> watch::Receiver<bool> {
        self.link_lost.clone()
    }

    fn subscribe(
        &self,
        key: String,
        from_start: bool,
        on_sample: OnSample,
    ) -> Doing<'_, std::result::Result<Held, BoxError>> {
        Box::pin(async move {
            let declaring = self
                .zenoh
                .declare_subscriber(key)
                .callback(move |sample| on_sample(sample.into()));
            let held: Held = if from_start {
                Box::new(
                    declaring
                        .history(HistoryConfig::default().detect_late_publishers())
                        .recovery(RecoveryConfig::default().heartbeat())
                        .await?,
                )
            } else {
                Box::new(declaring.await?)
            };
            Ok(held)
        })
    }

    fn declare_token(&self, key: String) -> Doing<'_, std::result::Result<Held, BoxError>> {
        Box::pin(async move {
            let declared = self.zenoh.liveliness().declare_token(key).await?;
            let held: Held = Box::new(declared);
            Ok(held)
        })
    }

    fn call(
        &self,
        key: String,
        body: Vec<u8>,
        untimed: bool,
        reissue: bool,
    ) -> Doing<'_, std::result::Result<Vec<u8>, RpcError>> {
        Box::pin(async move { self.caller.call_raw(&key, &body, untimed, reissue).await })
    }
}

impl Connection {
    /// Creates the connection to the daemon at `socket`. It has a session
    /// whenever a daemon is listening there. Must be called on a tokio
    /// runtime.
    ///
    /// # Errors
    ///
    /// Fails with [`Error::Transport`] if `socket` can't be a zenoh
    /// endpoint.
    pub(crate) fn connect(socket: &Path) -> Result<Self> {
        let opener = ZenohOpener::new(socket).map_err(|e| {
            Error::transport("couldn't make a zenoh config for the daemon's socket", e)
        })?;
        let state = watch::Sender::new(ConnectionState::Connecting);
        let task = Task::spawn(run(opener, SocketWatcher::new(socket), state.clone()));
        Ok(Self {
            state,
            _task: Arc::new(task),
        })
    }

    /// Creates a connection over a `session` the caller already holds.
    /// It is `Connected` while that session's tokens are open and
    /// `NoDaemon` afterward: no other session is opened.
    pub(crate) async fn with_session(session: Session) -> Self {
        let subscription = TokenSubscription::declare(&session)
            .await
            .inspect_err(|error| warn!(%error, "couldn't subscribe to liveliness tokens on the supplied session; treating it as having no daemon"))
            .ok();
        let state = watch::Sender::new(match &subscription {
            Some(subscription) => ConnectionState::Connected(subscription.daemon_session(session)),
            None => ConnectionState::NoDaemon,
        });
        let ended = state.clone();
        let task = Task::spawn(async move {
            if let Some(subscription) = subscription {
                wait_closed(&mut subscription.tokens.subscribe()).await;
                ended.send_replace(ConnectionState::NoDaemon);
            }
        });
        Self {
            state,
            _task: Arc::new(task),
        }
    }
}

/// Closes a session's tokens when dropped. Held by the subscriber's
/// callback, which zenoh drops when the subscriber or its session goes.
pub(super) struct CloseGuard(pub(super) watch::Sender<LivelinessTokens>);

impl Drop for CloseGuard {
    fn drop(&mut self) {
        self.0.send_if_modified(LivelinessTokens::close);
    }
}

/// A session's liveliness subscriber, and the tokens it maintains.
pub(super) struct TokenSubscription {
    pub(super) tokens: watch::Sender<LivelinessTokens>,
    link_lost: watch::Sender<bool>,
    _subscriber: Subscriber<()>,
    _link_events: LinkEventsListener<()>,
}

impl TokenSubscription {
    /// Declares a subscriber for every liveliness token on `session`,
    /// then queries which tokens the daemon holds. The tokens are
    /// complete when this returns. See the module docs.
    ///
    /// # Errors
    ///
    /// Fails if the session is closed.
    pub(super) async fn declare(session: &Session) -> zenoh::Result<Self> {
        let link_lost = watch::Sender::new(false);
        let link_events = session
            .info()
            .link_events_listener()
            .callback({
                let link_lost = link_lost.clone();
                // A client-mode session has only one link, and zenoh
                // dials it again by itself after a loss.
                move |event| {
                    link_lost.send_replace(event.kind() == SampleKind::Delete);
                }
            })
            .await?;
        let tokens = watch::Sender::new(LivelinessTokens::Pending(Vec::new()));
        let guard = CloseGuard(tokens.clone());
        let subscriber = session
            .liveliness()
            .declare_subscriber(keys::alive_wild())
            .history(true)
            .callback(move |sample: zenoh::sample::Sample| {
                let key = sample.key_expr().to_string();
                let kind = match sample.kind() {
                    SampleKind::Put => TokenKind::Put,
                    SampleKind::Delete => TokenKind::Delete,
                };
                let change = TokenChange { kind, key };
                guard.0.send_if_modified(|tokens| tokens.apply(change));
            })
            .await?;
        let replies = session.liveliness().get(keys::alive_wild()).await?;
        let mut answered = BTreeSet::new();
        while let Ok(reply) = replies.recv_async().await {
            match reply.result() {
                Ok(sample) => {
                    answered.insert(sample.key_expr().to_string());
                }
                // The session is kept, because the subscriber delivers
                // what the answer left out. If the session were
                // released here, the connection would wait for the
                // socket's file to be created again, which a daemon
                // that is still running never does.
                Err(error) => {
                    warn!(
                        ?error,
                        "the liveliness query ended in an error; using what arrived, and the subscriber will deliver the rest"
                    );
                }
            }
        }
        tokens.send_if_modified(|tokens| tokens.complete(answered));
        Ok(Self {
            tokens,
            link_lost,
            _subscriber: subscriber,
            _link_events: link_events,
        })
    }

    /// Returns a [`DaemonSession`] over `zenoh` that reads these tokens.
    fn daemon_session(&self, zenoh: Session) -> Arc<DaemonSession> {
        let carrier = Arc::new(ZenohSession {
            caller: Caller::new(zenoh.clone()),
            zenoh: zenoh.clone(),
            tokens: self.tokens.subscribe(),
            link_lost: self.link_lost.subscribe(),
        });
        let mut session = DaemonSession::carried_by(carrier);
        session.zenoh = Some(zenoh);
        Arc::new(session)
    }
}

/// Waits until the session of `tokens` should be released: its tokens
/// are closed, or the socket's file was created again while its daemon
/// held no token, as when the next daemon replaces one that was
/// stopping.
pub(super) async fn wait_released(
    tokens: &mut watch::Receiver<LivelinessTokens>,
    socket: &mut impl WatchSocket,
) {
    loop {
        tokio::select! {
            () = wait_closed(tokens) => return,
            created = socket.wait_created() => {
                if !created {
                    // The file's creation can no longer be observed.
                    return wait_closed(tokens).await;
                }
                if !tokens.borrow().has_token(Service::Daemon) {
                    return;
                }
            }
        }
    }
}

/// Runs a connection: keeps `state` up to date with whether a daemon is
/// there, opening a session for each one. Returns only if a newly opened
/// session refuses the token subscription and the socket's file can't
/// be watched for the next daemon.
async fn run(
    opener: ZenohOpener,
    mut socket: SocketWatcher,
    state: watch::Sender<ConnectionState>,
) {
    loop {
        let session = open_next_session(&opener, &mut socket, &state).await;
        let subscription = match TokenSubscription::declare(&session).await {
            Ok(subscription) => subscription,
            // Only a closed session refuses a subscription or a query,
            // and nothing closes a session that was just opened here.
            Err(error) => {
                warn!(%error, "couldn't subscribe to liveliness tokens on a new session; waiting for the next daemon");
                drop(session);
                state.send_replace(ConnectionState::NoDaemon);
                if !socket.wait_created().await {
                    // There is neither an event to wait for nor a
                    // session that works, and trying again now would
                    // only fail the same way.
                    error!(
                        "the socket can't be watched either; this client's connection to the daemon has ended"
                    );
                    return;
                }
                continue;
            }
        };
        debug!("connected to the daemon's socket");
        state.send_replace(ConnectionState::Connected(
            subscription.daemon_session(session.clone()),
        ));
        wait_released(&mut subscription.tokens.subscribe(), &mut socket).await;
        debug!("released the session on the daemon's socket");
        // The session is released, not closed. A call that took it a
        // moment ago is still answered on it, or ends when its daemon
        // does, and the session closes when its last holder drops it.
        state.send_replace(ConnectionState::Connecting);
        drop((subscription, session));
    }
}
