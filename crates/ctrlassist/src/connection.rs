//! A client's connection to the daemon: one zenoh session in client mode
//! for each lifetime of the daemon, for as long as the client lives.
//!
//! The daemon is a zenoh router on one Unix socket, and its clients are
//! zenoh clients, whose declarations the router relays to each other. A
//! client-mode session can't be opened before the router is listening,
//! so the connection waits for the daemon without zenoh, by watching for
//! the socket's file to be created. [`open`] has how a session is opened
//! and when zenoh's own retry is used.
//!
//! A session is released when the daemon's liveliness token goes from
//! it, and the connection waits for the next daemon. The session closes
//! once the calls still pending on it have ended. A session admitted by
//! a daemon that holds no token, such as one that is stopping, is
//! released when the socket's file is created again by the next daemon.
//!
//! # Liveliness tokens
//!
//! Each session keeps the set of liveliness tokens its daemon holds: the
//! daemon's own and one for each connected client. The set is built by
//! declaring a subscriber with history and then issuing a liveliness
//! query, and it is complete when the query's answer ends. The reasons
//! are zenoh's behavior, recorded in full in the architecture's "A
//! router and its clients":
//!
//! - A subscriber's history has no end marker. The query's answer does
//!   end, and it arrives on the same link after the history, so the end
//!   of the answer is also the end of the history.
//! - The contents of the answer can't be relied on alone. zenoh, in the
//!   client's own process, leaves out of the answer any token it has
//!   already handed to that session, so the answer holds none, some or
//!   all of them depending on timing.
//! - Only a token that arrived through the subscriber is reported gone
//!   when the session's link is lost, as when the daemon is killed. A
//!   token learned only from a query's answer would stay in the set.
//!
//! An answer that ends in an error, as from a stalled daemon, is used
//! with whatever arrived, and the subscriber delivers the rest later.
//! The subscriber's own callback maintains the set, so it is as current
//! as what the session has received. The set is closed once the daemon's
//! own token goes: nothing is held after that, because the connection
//! releases the session.
//!
//! Everything in the SDK that reads a liveliness token reads it from
//! here, and nothing else subscribes to one.

mod open;
mod socket;

use std::collections::BTreeSet;
use std::future::Future;
use std::path::Path;
use std::sync::Arc;

use ctrlassist_protocol::caller::{Caller, MATCHING_DEADLINE, RpcError};
use ctrlassist_protocol::endpoint::Unary;
use ctrlassist_protocol::keys;
use ctrlassist_protocol::payload::ClientKind;
use tokio::sync::watch;
use tracing::{debug, error, warn};
use zenoh::Session;
use zenoh::key_expr::KeyExpr;
use zenoh::liveliness::LivelinessToken;
use zenoh::pubsub::Subscriber;
use zenoh::sample::SampleKind;
use zenoh::session::LinkEventsListener;
use zenoh_ext::{AdvancedSubscriber, AdvancedSubscriberBuilderExt, HistoryConfig, RecoveryConfig};

use self::open::{ZenohOpener, open_next_session};
use self::socket::{SocketWatcher, WatchSocket};
use crate::task::Task;
use crate::time;
use crate::{BoxError, Error, Result, Service};

/// Returns whether the liveliness token `key` belongs to `service`: the
/// daemon's own token, or a tray's. A tray's token is parsed as the list
/// of clients parses it, so a malformed key under the tray's prefix is
/// not a tray.
fn is_token_of(service: Service, key: &str) -> bool {
    match service {
        Service::Daemon => key == keys::daemon_alive(),
        Service::Tray => keys::parse_client_alive(key)
            .is_some_and(|(kind, ..)| kind == ClientKind::Tray.as_str()),
    }
}

/// A change to a liveliness token, as zenoh reports it: `Put` when the
/// token is declared, `Delete` when it goes.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct TokenChange {
    kind: SampleKind,
    key: String,
}

/// The liveliness tokens a session's daemon holds, as maintained by the
/// session's [`TokenSubscription`]. See the module docs.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum LivelinessTokens {
    /// The daemon hasn't answered the liveliness query yet. Holds the
    /// changes received meanwhile, in order.
    Pending(Vec<TokenChange>),
    /// Every token the daemon holds.
    Complete(BTreeSet<String>),
    /// The daemon's own token went, or the subscriber did with its
    /// session. No tokens are held.
    Closed,
}

impl LivelinessTokens {
    /// Returns the keys of the tokens held. Empty unless the set is
    /// `Complete`.
    /// Returns whether every token there was when the session began
    /// has arrived, so that the set is whole.
    pub(crate) fn is_complete(&self) -> bool {
        matches!(self, Self::Complete(_))
    }

    pub(crate) fn keys(&self) -> impl Iterator<Item = &String> {
        let complete = match self {
            Self::Complete(keys) => Some(keys),
            Self::Pending(_) | Self::Closed => None,
        };
        complete.into_iter().flatten()
    }

    /// Returns whether a token of `service`'s is held.
    pub(crate) fn has_token(&self, service: Service) -> bool {
        self.keys().any(|key| is_token_of(service, key))
    }

    /// Returns the tokens held that belong to `service`.
    pub(crate) fn of_service(&self, service: Service) -> BTreeSet<String> {
        self.keys()
            .filter(|key| is_token_of(service, key))
            .cloned()
            .collect()
    }

    /// Applies a change received by the subscriber, and returns whether
    /// the held set changed. The daemon's own token going closes the
    /// set.
    fn apply(&mut self, change: TokenChange) -> bool {
        match self {
            Self::Pending(changes) => {
                changes.push(change);
                false
            }
            Self::Complete(keys) => match change.kind {
                SampleKind::Put => keys.insert(change.key),
                SampleKind::Delete if change.key == keys::daemon_alive() => self.close(),
                SampleKind::Delete => keys.remove(&change.key),
            },
            Self::Closed => false,
        }
    }

    /// Completes the set with the query's answer, then applies the
    /// changes received while it was pending, in order. Returns whether
    /// the held set changed, which it doesn't if the set is already
    /// closed.
    fn complete(&mut self, answered: BTreeSet<String>) -> bool {
        let Self::Pending(changes) = self else {
            // The set is already closed: the session went while the
            // query was being answered.
            return false;
        };
        let changes = std::mem::take(changes);
        *self = Self::Complete(answered);
        for change in changes {
            self.apply(change);
        }
        true
    }

    /// Closes the set, and returns whether it was open.
    fn close(&mut self) -> bool {
        !matches!(std::mem::replace(self, Self::Closed), Self::Closed)
    }
}

/// Waits until `tokens` change. Never returns once their sender is
/// dropped: the session has been released by then, and the connection's
/// own state reports what comes next.
pub(crate) async fn wait_changed(tokens: &mut watch::Receiver<LivelinessTokens>) {
    if tokens.changed().await.is_err() {
        std::future::pending::<()>().await;
    }
}

/// Waits until `tokens` are closed.
async fn wait_closed(tokens: &mut watch::Receiver<LivelinessTokens>) {
    // An error means the sender was dropped with the subscription, and
    // dropping the subscription closes the tokens.
    let _ = tokens
        .wait_for(|tokens| matches!(tokens, LivelinessTokens::Closed))
        .await;
}

/// A zenoh session on the daemon's socket, with the rpc caller on it and
/// the liveliness tokens its daemon holds.
#[derive(Debug)]
pub(crate) struct DaemonSession {
    zenoh: Session,
    caller: Caller,
    tokens: watch::Receiver<LivelinessTokens>,
    /// Whether the session's zenoh link to its daemon is lost. zenoh
    /// reports this before it ends the calls pending on the session and
    /// before it reports the session's tokens gone.
    link_lost: watch::Receiver<bool>,
}

/// What tells one session from another, and so one lifetime of the
/// daemon's from the next.
pub(crate) type SessionId = zenoh::session::ZenohId;

/// What is on a key now, as a subscription delivers it: what was put
/// there, or nothing for a key whose value was deleted.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Sample {
    /// The key it is on.
    pub(crate) key: String,
    /// What was put, or `None` for a delete.
    pub(crate) body: Option<Vec<u8>>,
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

/// Returns whether the key expression `expression` takes in the key
/// `key`. Neither is one if it isn't a key expression at all.
pub(crate) fn takes_in(expression: &str, key: &str) -> bool {
    match (KeyExpr::try_from(expression), KeyExpr::try_from(key)) {
        (Ok(expression), Ok(key)) => expression.intersects(&key),
        _ => false,
    }
}

/// A subscription, for as long as it is kept.
#[derive(Debug)]
#[must_use = "dropping it ends the subscription"]
pub(crate) enum Subscription {
    /// One that began with what was published before it.
    FromStart {
        /// Held: zenoh ends the subscription as it is dropped.
        _declared: AdvancedSubscriber<()>,
    },
    /// One of what is published from now on.
    FromNow {
        /// Held, as the other is.
        _declared: Subscriber<()>,
    },
}

/// A liveliness token of this session's own, for as long as it is kept.
#[derive(Debug)]
#[must_use = "dropping it withdraws the token"]
pub(crate) struct Token {
    /// Held: zenoh withdraws the token as it is dropped.
    _declared: LivelinessToken,
}

/// Declares the liveliness token `key` on `session`.
pub(crate) async fn declare_token(session: &Session, key: String) -> Result<Token> {
    session
        .liveliness()
        .declare_token(key)
        .await
        .map(|declared| Token {
            _declared: declared,
        })
        .map_err(|e| Error::transport("couldn't declare this client's liveliness token", e))
}

impl DaemonSession {
    /// Returns what tells this session from any other.
    pub(crate) fn id(&self) -> SessionId {
        self.zenoh.zid()
    }

    /// Returns the zenoh session itself, for a caller that is given it
    /// to declare on.
    pub(crate) fn zenoh(&self) -> &Session {
        &self.zenoh
    }

    /// Subscribes to `key`, beginning with what was published on it
    /// before, and asking again for what is missed: `on_sample` is given
    /// each sample in order.
    pub(crate) async fn subscribe_from_start(
        &self,
        key: String,
        on_sample: impl Fn(Sample) + Send + Sync + 'static,
    ) -> std::result::Result<Subscription, BoxError> {
        self.zenoh
            .declare_subscriber(key)
            .callback(move |sample| on_sample(sample.into()))
            .history(HistoryConfig::default().detect_late_publishers())
            .recovery(RecoveryConfig::default().heartbeat())
            .await
            .map(|declared| Subscription::FromStart {
                _declared: declared,
            })
    }

    /// Subscribes to what is published on `key` from now on.
    pub(crate) async fn subscribe(
        &self,
        key: String,
        on_sample: impl Fn(Sample) + Send + Sync + 'static,
    ) -> std::result::Result<Subscription, BoxError> {
        self.zenoh
            .declare_subscriber(key)
            .callback(move |sample| on_sample(sample.into()))
            .await
            .map(|declared| Subscription::FromNow {
                _declared: declared,
            })
    }

    /// Calls the rpc at `key` with the encoded request `body`, and
    /// returns the reply as it came: for the bridge, which passes a call
    /// on for a page and doesn't know its types. Nothing ends it sooner
    /// than the call ends itself.
    pub(crate) async fn call_raw(
        &self,
        key: &str,
        body: &[u8],
        untimed: bool,
        reissue: bool,
    ) -> std::result::Result<Vec<u8>, RpcError> {
        self.caller.call_raw(key, body, untimed, reissue).await
    }

    /// Returns a receiver for whether the session's link to its daemon
    /// is lost.
    pub(crate) fn link_lost(&self) -> watch::Receiver<bool> {
        self.link_lost.clone()
    }

    /// Declares the liveliness token `key` as this session's own.
    pub(crate) async fn declare_token(&self, key: String) -> Result<Token> {
        declare_token(&self.zenoh, key).await
    }

    /// Returns a receiver for the tokens the daemon holds.
    pub(crate) fn tokens(&self) -> watch::Receiver<LivelinessTokens> {
        self.tokens.clone()
    }

    /// Returns whether `service`'s token is present now.
    pub(crate) fn has_token(&self, service: Service) -> bool {
        self.tokens.borrow().has_token(service)
    }

    /// Waits until `service`'s token is absent. Returns at once if it
    /// already is.
    async fn wait_gone(&self, service: Service) {
        // An error means the tokens' sender was dropped, because the
        // connection released the session.
        let _ = self
            .tokens()
            .wait_for(|tokens| !tokens.has_token(service))
            .await;
    }

    /// Waits until the session's zenoh link to its daemon is lost.
    async fn wait_link_lost(&self) {
        if self.link_lost.clone().wait_for(|lost| *lost).await.is_err() {
            // An error means the sender was dropped because the session
            // was released, which says nothing about its link.
            std::future::pending::<()>().await;
        }
    }

    /// Calls `service`'s rpc `R` on this session.
    ///
    /// # Errors
    ///
    /// Fails with [`Error::Gone`] if the service went before it answered:
    ///
    /// - The session's link was lost, as when the daemon is killed. zenoh
    ///   reports that before it ends the calls pending on the session,
    ///   so a call that ends unanswered on a lost link is told apart
    ///   from one the service dropped, which is [`Error::Timeout`].
    /// - For an [untimed](Unary::UNTIMED) rpc, the service's liveliness
    ///   token went from the session, or was absent when the call was
    ///   made. A service that is already going isn't asked for work it
    ///   may not finish.
    ///
    /// An answer that has arrived by then is returned instead. Otherwise
    /// fails as [`Error::from_rpc`] maps the protocol's error.
    ///
    /// A stopping daemon answers the rpcs it holds and has queued with
    /// [`Error::Stopping`] before its token goes. An rpc that reaches it
    /// after that and before the token goes, or one held by a server
    /// that panics, ends with no answer. A write then fails with
    /// [`Error::Timeout`]. A read is sent once more, and fails with
    /// [`Error::Unavailable`] if nothing serves it by then.
    ///
    /// An untimed rpc otherwise waits as long as the protocol's caller
    /// does, six hours, a limit that exists so zenoh's task for the
    /// query ends. Every other rpc waits the protocol's own timeout.
    pub(crate) async fn call<R: Unary<Target = ()>>(
        &self,
        service: Service,
        request: &R::Request,
    ) -> Result<R::Response> {
        let gone = Error::Gone { service };
        if R::UNTIMED && !self.has_token(service) {
            return Err(gone);
        }
        let went = async {
            tokio::select! {
                () = self.wait_link_lost() => {}
                () = self.wait_gone(service), if R::UNTIMED => {}
            }
        };
        tokio::select! {
            biased;
            outcome = self.caller.call::<R>(&(), request) => outcome.map_err(|error| {
                // A call that ends with no answer on a lost link had no
                // service left to answer it.
                let unanswered = matches!(error, RpcError::NoReply { .. } | RpcError::Unavailable { .. });
                if unanswered && *self.link_lost.borrow() {
                    gone
                } else {
                    Error::from_rpc(service, error)
                }
            }),
            () = went => Err(gone),
        }
    }
}

/// The state of a [`Connection`].
#[derive(Debug, Clone)]
pub(crate) enum ConnectionState {
    /// Not known yet: a session is being opened.
    Connecting,
    /// Nothing is listening on the socket, or a session supplied by the
    /// caller has closed.
    NoDaemon,
    /// A session is open.
    Connected(Arc<DaemonSession>),
}

impl ConnectionState {
    /// Returns the session, if there is one.
    pub(crate) fn session(&self) -> Option<Arc<DaemonSession>> {
        match self {
            Self::Connected(session) => Some(Arc::clone(session)),
            Self::Connecting | Self::NoDaemon => None,
        }
    }
}

/// A client's connection to the daemon. See the module docs.
///
/// Clones share one connection, which ends when the last is dropped.
#[derive(Debug, Clone)]
pub(crate) struct Connection {
    state: watch::Sender<ConnectionState>,
    /// The task that maintains `state`: the one that watches the socket,
    /// or the one that waits for a caller-supplied session to close.
    _task: Arc<Task>,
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

    /// Returns a receiver for the connection's state.
    pub(crate) fn subscribe(&self) -> watch::Receiver<ConnectionState> {
        self.state.subscribe()
    }

    /// Returns the current session, if there is one.
    pub(crate) fn session(&self) -> Option<Arc<DaemonSession>> {
        self.state.borrow().session()
    }

    /// Returns the current session, waiting up to [`MATCHING_DEADLINE`]
    /// while the connection is still `Connecting`. Returns `None` if no
    /// daemon is listening, or if the wait ends first.
    ///
    /// The wait covers a daemon that accepts the socket connection but
    /// is slow to admit the zenoh session.
    pub(crate) async fn wait_session(&self) -> Option<Arc<DaemonSession>> {
        let mut states = self.subscribe();
        let found = time::timeout(
            MATCHING_DEADLINE,
            states.wait_for(|state| !matches!(state, ConnectionState::Connecting)),
        )
        .await;
        match found {
            Ok(Ok(state)) => state.session(),
            // Still connecting at the deadline. The wait itself can't
            // fail, because this connection holds the state's sender.
            _ => None,
        }
    }

    /// Calls `declare` on each session the connection has, and holds
    /// what it returns until that session is replaced or the connection
    /// ends. For a subscriber or a token, which belongs to one session
    /// and has to be declared again on the next.
    ///
    /// This runs for as long as the returned [`PerSessionHandle`] is kept.
    pub(crate) fn declare_per_session<T, F, Fut>(&self, mut declare: F) -> PerSessionHandle
    where
        T: Send + 'static,
        F: FnMut(Arc<DaemonSession>) -> Fut + Send + 'static,
        Fut: Future<Output = Option<T>> + Send + 'static,
    {
        let mut states = self.subscribe();
        let declaring = Task::spawn(async move {
            loop {
                let session = states.borrow_and_update().session();
                let declared = match session {
                    Some(session) => declare(session).await,
                    None => None,
                };
                // Keep the declaration until the connection's state
                // changes or the connection is dropped.
                let alive = states.changed().await.is_ok();
                drop(declared);
                if !alive {
                    return;
                }
            }
        });
        PerSessionHandle {
            _declaring: declaring,
            _connection: self.clone(),
        }
    }
}

/// A handle to something declared on each session of a connection. See
/// [`Connection::declare_per_session`].
#[derive(Debug)]
#[must_use = "dropping it undeclares what was declared on each session"]
pub(crate) struct PerSessionHandle {
    _declaring: Task,
    /// Keeps the connection alive for as long as this handle, even after
    /// the client that created it is dropped. The task holds only a
    /// receiver, which ends with the connection.
    _connection: Connection,
}

/// Closes a session's tokens when dropped. Held by the subscriber's
/// callback, which zenoh drops when the subscriber or its session goes.
struct CloseGuard(watch::Sender<LivelinessTokens>);

impl Drop for CloseGuard {
    fn drop(&mut self) {
        self.0.send_if_modified(LivelinessTokens::close);
    }
}

/// A session's liveliness subscriber, and the tokens it maintains.
struct TokenSubscription {
    tokens: watch::Sender<LivelinessTokens>,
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
    async fn declare(session: &Session) -> zenoh::Result<Self> {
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
                let change = TokenChange {
                    kind: sample.kind(),
                    key,
                };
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
        Arc::new(DaemonSession {
            caller: Caller::new(zenoh.clone()),
            zenoh,
            tokens: self.tokens.subscribe(),
            link_lost: self.link_lost.subscribe(),
        })
    }
}

/// Waits until the session of `tokens` should be released: its tokens
/// are closed, or the socket's file was created again while its daemon
/// held no token, as when the next daemon replaces one that was
/// stopping.
async fn wait_released(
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

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use tokio::sync::mpsc;

    use super::*;

    const BRIEF: Duration = Duration::from_millis(50);

    /// A stand-in for the socket's watch, whose file is created each
    /// time a test says so.
    struct FakeSocket(mpsc::UnboundedReceiver<()>);

    impl WatchSocket for FakeSocket {
        async fn wait_created(&mut self) -> bool {
            self.0.recv().await.is_some()
        }
    }

    fn fake_socket() -> (mpsc::UnboundedSender<()>, FakeSocket) {
        let (create, created) = mpsc::unbounded_channel();
        (create, FakeSocket(created))
    }

    fn complete(keys: &[&str]) -> LivelinessTokens {
        LivelinessTokens::Complete(keys.iter().map(ToString::to_string).collect())
    }

    fn put(key: &str) -> TokenChange {
        TokenChange {
            kind: SampleKind::Put,
            key: key.to_string(),
        }
    }

    fn delete(key: &str) -> TokenChange {
        TokenChange {
            kind: SampleKind::Delete,
            key: key.to_string(),
        }
    }

    /// Applies `change` to `tokens` as a subscription's callback does.
    fn apply(tokens: &watch::Sender<LivelinessTokens>, change: TokenChange) {
        tokens.send_if_modified(|tokens| tokens.apply(change));
    }

    const TUI: &str = "ctrlassist/alive/client/tui/a1/0.6.0";
    const TRAY: &str = "ctrlassist/alive/client/tray/b2/0.6.0";

    /// Checks that changes received before the daemon's answer are held
    /// back and applied after it, in order: a token deleted meanwhile
    /// is gone, one put meanwhile is held, and one that only the answer
    /// has is held too.
    #[test]
    fn what_is_heard_before_the_answer_comes_after_it() {
        let daemon = keys::daemon_alive();
        let mut tokens = LivelinessTokens::Pending(Vec::new());
        assert!(!tokens.apply(put(&daemon)));
        tokens.apply(put(TUI));
        tokens.apply(delete(TUI));
        assert_eq!(tokens.keys().count(), 0, "not complete yet");
        assert!(tokens.complete(BTreeSet::from([TUI.to_string(), TRAY.to_string()])));
        assert_eq!(tokens, complete(&[&daemon, TRAY]));

        // After that, each change is applied as it is received, and
        // reported only if it changes what is held.
        assert!(tokens.apply(delete(TRAY)));
        assert!(!tokens.apply(delete("ctrlassist/alive/client/gui/never/0.6.0")));
        assert!(!tokens.apply(put(&daemon)));
        assert_eq!(tokens, complete(&[&daemon]));
    }

    /// Checks that the daemon's own token going closes the session's
    /// tokens: none is held from then on, whatever is received
    /// afterward, including a daemon's token put on the same session. A
    /// daemon that dies and the one that replaces it are therefore
    /// never taken for the same one.
    #[test]
    fn a_session_s_tokens_are_closed_once_its_daemon_s_has_gone() {
        let daemon = keys::daemon_alive();
        let mut tokens = complete(&[&daemon, TUI]);
        assert!(tokens.apply(delete(&daemon)));
        assert_eq!(tokens, LivelinessTokens::Closed);
        assert!(!tokens.apply(put(&daemon)));
        assert!(!tokens.apply(put(TRAY)));
        assert_eq!(tokens.keys().count(), 0, "closed stays closed");

        // The daemon's token goes before the answer arrives, and the
        // answer then adds nothing.
        let mut tokens = LivelinessTokens::Pending(Vec::new());
        tokens.apply(put(&daemon));
        tokens.apply(delete(&daemon));
        tokens.complete(BTreeSet::from([TUI.to_string()]));
        assert_eq!(tokens, LivelinessTokens::Closed);

        // The tokens also close when the subscription is dropped with
        // its session, whether before the answer, which then changes
        // nothing, or after it.
        for initial in [
            LivelinessTokens::Pending(vec![put(&daemon)]),
            complete(&[&daemon]),
        ] {
            let tokens = watch::Sender::new(initial);
            let mut receiver = tokens.subscribe();
            drop(CloseGuard(tokens.clone()));
            assert!(receiver.has_changed().unwrap());
            assert!(
                !tokens.send_if_modified(|tokens| {
                    tokens.complete(BTreeSet::from([TUI.to_string()]))
                })
            );
            assert_eq!(*receiver.borrow_and_update(), LivelinessTokens::Closed);
            drop(CloseGuard(tokens));
            assert!(
                !receiver.has_changed().is_ok_and(|changed| changed),
                "closed once"
            );
        }
    }

    #[tokio::test]
    async fn a_session_is_kept_until_its_tokens_are_closed() {
        let daemon = keys::daemon_alive();
        let (create, mut socket) = fake_socket();
        let tokens = watch::Sender::new(complete(&[&daemon]));
        let mut receiver = tokens.subscribe();
        let waiting = wait_released(&mut receiver, &mut socket);
        tokio::pin!(waiting);
        assert!(tokio::time::timeout(BRIEF, &mut waiting).await.is_err());
        // If the file is created again while the daemon's token is
        // there, it is that daemon's own file, reported late, so the
        // session is kept.
        create.send(()).unwrap();
        apply(&tokens, put(TUI));
        assert!(tokio::time::timeout(BRIEF, &mut waiting).await.is_err());
        apply(&tokens, delete(&daemon));
        waiting.await;
    }

    #[tokio::test]
    async fn a_session_whose_daemon_holds_no_token_goes_as_the_file_is_made_anew() {
        let daemon = keys::daemon_alive();
        let (create, mut socket) = fake_socket();
        let tokens = watch::Sender::new(complete(&[]));
        create.send(()).unwrap();
        wait_released(&mut tokens.subscribe(), &mut socket).await;

        // A watch that has failed isn't waited on again, but the tokens
        // are. Here the daemon's token is put after all, and then
        // deleted.
        let (create, mut socket) = fake_socket();
        drop(create);
        let mut receiver = tokens.subscribe();
        let waiting = wait_released(&mut receiver, &mut socket);
        tokio::pin!(waiting);
        assert!(tokio::time::timeout(BRIEF, &mut waiting).await.is_err());
        apply(&tokens, put(&daemon));
        assert!(tokio::time::timeout(BRIEF, &mut waiting).await.is_err());
        apply(&tokens, delete(&daemon));
        waiting.await;
    }

    /// Checks that `wait_changed` never returns once the tokens' sender
    /// is dropped: they can't change again, and the connection's own
    /// state reports what comes next.
    #[tokio::test]
    async fn tokens_that_can_change_no_more_are_waited_on_for_good() {
        let tokens = watch::Sender::new(complete(&[]));
        let mut receiver = tokens.subscribe();
        apply(&tokens, put(TUI));
        wait_changed(&mut receiver).await;
        drop(tokens);
        assert!(
            tokio::time::timeout(BRIEF, wait_changed(&mut receiver))
                .await
                .is_err()
        );
    }

    #[test]
    fn a_tray_s_token_is_one_that_reads_as_a_tray_s() {
        assert!(is_token_of(Service::Daemon, &keys::daemon_alive()));
        assert!(!is_token_of(Service::Daemon, TRAY));
        assert!(is_token_of(Service::Tray, TRAY));
        assert!(!is_token_of(Service::Tray, TUI));
        assert!(!is_token_of(
            Service::Tray,
            "ctrlassist/alive/client/tray/NOT-AN-ID/0.6.0"
        ));
        let tokens = complete(&[&keys::daemon_alive(), TRAY, TUI]);
        assert!(tokens.has_token(Service::Tray) && tokens.has_token(Service::Daemon));
        assert_eq!(
            tokens.of_service(Service::Tray),
            BTreeSet::from([TRAY.to_string()])
        );
        assert!(!LivelinessTokens::Closed.has_token(Service::Daemon));
    }

    /// Checks that dropping the last clone of a connection ends its
    /// task, which closes its state. No daemon is there, so no session
    /// is involved.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_connection_dropped_while_it_waits_lets_go() {
        let dir = tempfile::tempdir().unwrap();
        let connection = Connection::connect(&dir.path().join("zenoh.sock")).unwrap();
        let mut states = connection.subscribe();
        let copy = connection.clone();
        drop(connection);
        // No daemon is found there, and the state doesn't change again
        // while a clone keeps the connection alive.
        states
            .wait_for(|state| matches!(state, ConnectionState::NoDaemon))
            .await
            .unwrap();
        assert!(tokio::time::timeout(BRIEF, states.changed()).await.is_err());
        drop(copy);
        let ended = tokio::time::timeout(Duration::from_secs(10), states.changed());
        assert!(
            ended
                .await
                .expect("the task outlived its connection")
                .is_err(),
            "the connection's task still holds its state"
        );
    }
}
