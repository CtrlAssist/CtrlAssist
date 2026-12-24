//! Following one service's lifetime: the same way for every mirror.
//!
//! The daemon's lifetime is its liveliness token's presence. While the
//! token is present, the mirror holds one subscription per key expression
//! it mirrors, each replaying the daemon's caches as history; when the
//! token goes, the subscriptions go first, then the mirror's state.
//!
//! The subscriptions can't be kept across a lifetime: zenoh-ext's
//! advanced subscriber keeps each publisher's last delivered sequence
//! number and drops replayed samples at or below it, so a mirror that
//! cleared would never get an unchanged value back. A token that returns,
//! a restarted daemon's or the same one's after its links dropped (the
//! PC woke with this process frozen past the link lease), gets fresh
//! subscriptions that hydrate from the caches again.
//!
//! Within a lifetime, recovery retransmits a sample lost on the way from
//! the publisher's cache, once the publisher's heartbeat shows the gap.
//!
//! A lifetime starts hydrating: the history arrives after the
//! subscriptions are declared, and zenoh-ext doesn't say when it's all
//! in. The daemon's `info` reply lists the keys it publishes from a
//! cache, so the mirror is hydrated once it holds a sample for each one
//! its subscriptions match, or at a deadline, since keys can change
//! between the reply and the history.
//!
//! A service's presence is known from the link: nobody listening on the
//! socket is no service; and a session holds its daemon's tokens whole
//! from the moment it is the link's, so the service whose token isn't
//! among them isn't there. One whose token is there is known once its
//! keys are subscribed, and it reads as available from that moment.

use std::collections::HashSet;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use ctrlassist_protocol::caller::{Caller, RpcError};
use ctrlassist_protocol::endpoint::{daemon, tray};
use ctrlassist_protocol::keys;
use ctrlassist_protocol::payload::{Client, ClientKind};
use tokio::sync::{Notify, broadcast, mpsc, watch};

use tracing::{debug, warn};
use zenoh::Session;
use zenoh::key_expr::KeyExpr;
use zenoh::sample::Sample;
use zenoh_ext::{AdvancedSubscriber, AdvancedSubscriberBuilderExt, HistoryConfig, RecoveryConfig};

use crate::handshake::Handshake;
use crate::link::{self, Current, Link, Linked};
use crate::task::Task;
use crate::{EVENT_CAPACITY, Error, Service, ServiceInfo, StateEvent};

/// The first wait before a failed subscription is retried, doubling up
/// to [`SUBSCRIBE_RETRY_MAX`].
const SUBSCRIBE_RETRY_FIRST: Duration = Duration::from_millis(100);
const SUBSCRIBE_RETRY_MAX: Duration = Duration::from_secs(5);

/// The first wait before a failed release check is retried, doubling up
/// to [`CHECK_RETRY_MAX`].
const CHECK_RETRY_FIRST: Duration = Duration::from_secs(1);

/// The longest wait between release-check retries.
const CHECK_RETRY_MAX: Duration = Duration::from_secs(30);

/// How long a lifetime hydrates at most, from its token appearing: past
/// it, the mirror counts as hydrated with whatever arrived.
const HYDRATE_DEADLINE: Duration = Duration::from_secs(5);

/// One service's mirrored state: what [`LifetimeMirror`] keeps current.
pub(crate) trait Mirror: Default + std::fmt::Debug + Send + 'static {
    /// The service whose keys this mirrors.
    const SERVICE: Service;

    /// The key expressions to subscribe.
    fn keys() -> Vec<String>;

    /// Apply one sample; the returned event (if any) is what a watcher
    /// should broadcast.
    fn apply(&mut self, sample: &Sample) -> Option<StateEvent>;

    /// Drop everything, the daemon having gone; one event per thing that
    /// was showing.
    fn clear(&mut self) -> Vec<StateEvent>;
}

#[derive(Debug, Default)]
struct Tracked<M> {
    mirror: M,
    /// Whether the daemon's token is present and every subscription is
    /// declared.
    alive: bool,
    /// Whether this lifetime's history has arrived.
    hydrated: bool,
    /// The keys a sample has arrived on this lifetime.
    seen: HashSet<String>,
}

/// A mirror that follows the daemon's lifetime: see the module docs.
#[derive(Debug)]
pub(crate) struct LifetimeMirror<M> {
    tracked: Arc<Mutex<Tracked<M>>>,
    events: broadcast::Sender<StateEvent>,
    handshake: Arc<Handshake>,
    /// Woken whenever a sample arrives, for the hydration wait.
    arrived: Arc<Notify>,
    /// Whether the service's presence is known: see the module docs. Set
    /// once, never cleared.
    known: Arc<watch::Sender<bool>>,
    /// The client copies' hold on the follow task, which ends it once the
    /// last copy drops and so releases the session it holds. The task's
    /// own copies have none, or it would keep itself alive.
    owner: Option<Arc<Task>>,
}

impl<M> Clone for LifetimeMirror<M> {
    fn clone(&self) -> Self {
        Self {
            tracked: Arc::clone(&self.tracked),
            events: self.events.clone(),
            handshake: Arc::clone(&self.handshake),
            arrived: Arc::clone(&self.arrived),
            known: Arc::clone(&self.known),
            owner: self.owner.clone(),
        }
    }
}

/// One lifetime's tasks: the setup that subscribes (retrying until it
/// can), checks the service's release and waits for its history, and a
/// task per subscription.
struct Lifetime {
    setup: Task,
    pumps: Pumps,
}

impl Lifetime {
    /// Stop every task and wait for each, so no sample is still being
    /// applied once this returns.
    async fn end(mut self) {
        self.setup.end();
        // Once it has stopped, it registers no more pumps.
        self.setup.stopped().await;
        let mut pumps = self.pumps.take();
        // All ended before any is waited for: dropped between two waits
        // (its follow task ended), the rest are ended all the same.
        for pump in &pumps {
            pump.end();
        }
        for pump in &mut pumps {
            pump.stopped().await;
        }
    }
}

/// A lifetime dropped without [`Lifetime::end`] (its follow task ended)
/// still ends its tasks, so their subscriptions and session go too. A
/// pump its setup task registers after this, while finishing what it
/// was doing when ended, is ended as the setup task lets go of the
/// list.
impl Drop for Lifetime {
    fn drop(&mut self) {
        self.setup.end();
        drop(self.pumps.take());
    }
}

/// The pumps of one lifetime, each registered as it is spawned, so none
/// is left running when the lifetime ends or is dropped partway through
/// subscribing.
#[derive(Clone, Default)]
struct Pumps(Arc<Mutex<Vec<Task>>>);

impl Pumps {
    fn register(&self, pump: Task) {
        self.lock().push(pump);
    }

    /// Every pump registered so far, leaving none.
    fn take(&self) -> Vec<Task> {
        std::mem::take(&mut *self.lock())
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Vec<Task>> {
        self.0
            .lock()
            .expect("nothing panics while the pump list is held")
    }
}

impl<M: Mirror> LifetimeMirror<M> {
    /// Follow `M`'s service on each session `link` has: a lifetime for
    /// as long as a token of the service's is among the session's.
    pub(crate) fn start(link: &Link) -> Self {
        let (events, _) = broadcast::channel(EVENT_CAPACITY);
        let mut this = Self {
            tracked: Arc::new(Mutex::new(Tracked::default())),
            events,
            handshake: Arc::new(Handshake::new(M::SERVICE)),
            arrived: Arc::new(Notify::new()),
            known: Arc::new(watch::Sender::new(false)),
            owner: None,
        };
        // The sessions and not the link: the task's hold on a link would
        // keep the link, and so itself.
        let follow = Task::spawn(this.clone().follow(link.sessions()));
        this.owner = Some(Arc::new(follow));
        this
    }

    /// Whether the service's presence is known: its token was found and
    /// its keys subscribed, or it was found not to be there.
    pub(crate) fn is_known(&self) -> bool {
        *self.known.borrow()
    }

    /// Wait until the service's presence is known.
    pub(crate) async fn known(&self) {
        // The sender lives as long as this mirror, which is borrowed, so
        // the wait ends only with the answer.
        let _ = self.known.subscribe().wait_for(|known| *known).await;
    }

    /// Read the mirror.
    pub(crate) fn read<R>(&self, read: impl FnOnce(&M) -> R) -> R {
        read(&self.lock().mirror)
    }

    /// Whether the daemon's token is present and its keys subscribed.
    pub(crate) fn is_available(&self) -> bool {
        self.lock().alive
    }

    /// Whether this lifetime's history has arrived; `false` while the
    /// daemon is down.
    pub(crate) fn is_hydrated(&self) -> bool {
        self.lock().hydrated
    }

    /// Where the mirror's events, and the release check's, go out.
    pub(crate) fn events(&self) -> &broadcast::Sender<StateEvent> {
        &self.events
    }

    /// The daemon's release check, cleared with each lifetime.
    pub(crate) fn handshake(&self) -> &Arc<Handshake> {
        &self.handshake
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Tracked<M>> {
        self.tracked
            .lock()
            .expect("nothing panics while the mirror lock is held")
    }

    /// Follows the service through whatever the link has, until the link
    /// is let go.
    async fn follow(self, mut sessions: watch::Receiver<Current>) {
        loop {
            let current = sessions.borrow_and_update().clone();
            let there = match current {
                Current::Looking => sessions.changed().await.is_ok(),
                Current::Nobody => {
                    // No daemon, and so nothing that is served through it.
                    self.known.send_replace(true);
                    sessions.changed().await.is_ok()
                }
                Current::Linked(linked) => self.follow_on(&linked, &mut sessions).await,
            };
            if !there {
                return;
            }
        }
    }

    /// Follows the service on one session, for as long as it is the
    /// link's: a lifetime while any token of the service's is among the
    /// session's, as two trays' may be, the last ended as the session
    /// goes. Returns whether the link is still there.
    async fn follow_on(
        &self,
        linked: &Arc<Linked>,
        sessions: &mut watch::Receiver<Current>,
    ) -> bool {
        let mut tokens = linked.tokens();
        let mut lifetime: Option<Lifetime> = None;
        let there = loop {
            let present = link::any(&tokens.borrow_and_update(), |key| says(M::SERVICE, key));
            match (present, lifetime.take()) {
                (true, None) => lifetime = Some(self.begin(linked)),
                (true, begun) => lifetime = begun,
                (false, Some(begun)) => self.end(begun).await,
                // The session's tokens are whole: it isn't there.
                (false, None) => {
                    self.known.send_replace(true);
                }
            }
            tokio::select! {
                // Its tokens ending is the session let go of, which the
                // link says next.
                changed = tokens.changed() => if changed.is_err() {
                    break sessions.changed().await.is_ok();
                },
                changed = sessions.changed() => break changed.is_ok(),
            }
        };
        if let Some(begun) = lifetime {
            self.end(begun).await;
        }
        there
    }

    /// Ends a lifetime: its tasks first, then what they mirrored, with
    /// an event for each thing that was showing, and the service's going
    /// last.
    async fn end(&self, lifetime: Lifetime) {
        lifetime.end().await;
        let removed = {
            let mut tracked = self.lock();
            tracked.alive = false;
            tracked.hydrated = false;
            tracked.seen.clear();
            tracked.mirror.clear()
        };
        for event in removed {
            let _ = self.events.send(event);
        }
        self.handshake.disappeared(&self.events);
    }

    /// Subscribe, then report the daemon available: a client that waits
    /// for it finds the subscriptions in place, their history replaying
    /// as it arrives. Then check its release, and wait for the history
    /// to arrive.
    fn begin(&self, linked: &Arc<Linked>) -> Lifetime {
        let deadline = tokio::time::Instant::now() + HYDRATE_DEADLINE;
        let pumps = Pumps::default();
        let setup = Task::spawn({
            let this = self.clone();
            let linked = Arc::clone(linked);
            let pumps = pumps.clone();
            async move {
                this.subscribe(&linked.session, &pumps).await;
                // Before announcing, so the release check's settling can't
                // be missed.
                let events = this.events.subscribe();
                this.lock().alive = true;
                this.known.send_replace(true);
                let lifetime = this.handshake.appeared(&this.events, linked.session.zid());
                tokio::join!(
                    this.check(lifetime, &linked),
                    this.hydrate(events, deadline)
                );
            }
        });
        Lifetime { setup, pumps }
    }

    /// Check the service's release at once, so its release (and a
    /// mismatch) reaches a watcher without waiting for a call, retrying
    /// a check that got no answer, backing off, until one settles or the
    /// lifetime ends. Runs on the lifetime's setup task, so it ends with
    /// the lifetime, and with the client.
    async fn check(&self, lifetime: u64, linked: &Linked) {
        let mut backoff = CHECK_RETRY_FIRST;
        loop {
            let checked = self
                .handshake
                .ensure(&self.events, linked.session.zid(), || async {
                    service_info(&linked.caller, M::SERVICE)
                        .await
                        .map_err(|e| Error::from_rpc(M::SERVICE, e))
                })
                .await;
            // Settled, a mismatch included; or the service went away, and
            // its next lifetime gets its own check.
            if self.handshake.info().is_some() || self.handshake.lifetime() != lifetime {
                return;
            }
            if let Err(e) = checked {
                debug!(service = %M::SERVICE, error = %e, ?backoff, "release check failed; retrying");
            }
            tokio::time::sleep(backoff).await;
            backoff = (backoff * 2).min(CHECK_RETRY_MAX);
        }
    }

    /// Wait for the release check's `info` reply, then for a sample on each
    /// cached key it lists that this mirror subscribes; at the deadline,
    /// stop waiting. A mismatched daemon lists nothing this client can
    /// read, so it's hydrated at once.
    async fn hydrate(
        &self,
        mut events: broadcast::Receiver<StateEvent>,
        deadline: tokio::time::Instant,
    ) {
        let info = loop {
            if let Some(info) = self.handshake.info() {
                break Some(info);
            }
            tokio::select! {
                // Any event, a lag included, is a cue to look again.
                _ = events.recv() => {}
                () = tokio::time::sleep_until(deadline) => break None,
            }
        };
        let expected: Vec<String> = match info {
            Some(info) if self.handshake.known_mismatch().is_none() => {
                let subscribed: Vec<KeyExpr<'static>> = M::keys()
                    .into_iter()
                    .filter_map(|key| KeyExpr::try_from(key).ok())
                    .collect();
                info.keys
                    .into_iter()
                    .filter(|key| {
                        KeyExpr::try_from(key.as_str())
                            .is_ok_and(|key| subscribed.iter().any(|expr| expr.intersects(&key)))
                    })
                    .collect()
            }
            _ => Vec::new(),
        };
        loop {
            let arrived = self.arrived.notified();
            if expected.iter().all(|key| self.lock().seen.contains(key)) {
                break;
            }
            tokio::select! {
                () = arrived => {}
                () = tokio::time::sleep_until(deadline) => break,
            }
        }
        self.lock().hydrated = true;
        let _ = self.events.send(StateEvent::Hydrated(M::SERVICE));
    }

    /// Subscribes to every key `M` mirrors, from history on and with
    /// recovery, retrying until all are declared, and registers in
    /// `pumps` each task that reads one as soon as it is spawned.
    ///
    /// What a subscription delivers is queued without bound. Its history
    /// arrives while it is still being declared, before there is
    /// anything to read it from, and zenoh's own queue holds 256 samples
    /// and stops the session's reader when full: a daemon with more
    /// state under one key than that stopped the declaration for good,
    /// and the client never found the daemon alive. What a daemon
    /// publishes is its state, which is what bounds the queue.
    async fn subscribe(&self, session: &Session, pumps: &Pumps) {
        let mut backoff = SUBSCRIBE_RETRY_FIRST;
        loop {
            let mut failed = None;
            for key in M::keys() {
                let (samples, arriving) = mpsc::unbounded_channel();
                let declared = session
                    .declare_subscriber(key)
                    .callback(move |sample| {
                        // Nobody is reading once the pump has gone.
                        let _ = samples.send(sample);
                    })
                    .history(HistoryConfig::default().detect_late_publishers())
                    .recovery(RecoveryConfig::default().heartbeat())
                    .await;
                match declared {
                    Ok(subscriber) => {
                        pumps.register(Task::spawn(self.clone().pump(subscriber, arriving)));
                    }
                    Err(e) => {
                        failed = Some(e);
                        break;
                    }
                }
            }
            let Some(error) = failed else {
                return;
            };
            warn!(service = %M::SERVICE, %error, ?backoff, "couldn't subscribe to the service's keys; retrying");
            // Each takes its subscription with it.
            drop(pumps.take());
            tokio::time::sleep(backoff).await;
            backoff = (backoff * 2).min(SUBSCRIBE_RETRY_MAX);
        }
    }

    /// Applies what a subscription delivers, for as long as it lives:
    /// the subscription is held here, and goes with this task.
    async fn pump(
        self,
        subscriber: AdvancedSubscriber<()>,
        mut arriving: mpsc::UnboundedReceiver<Sample>,
    ) {
        let _subscriber = subscriber;
        while let Some(sample) = arriving.recv().await {
            let event = {
                let mut tracked = self.lock();
                tracked.seen.insert(sample.key_expr().to_string());
                tracked.mirror.apply(&sample)
            };
            self.arrived.notify_one();
            if let Some(event) = event {
                let _ = self.events.send(event);
            }
        }
    }
}

/// Whether the liveliness token `key` says `service` is there: the
/// daemon's own, or a tray's, read as the list of clients reads it, so
/// that what isn't a client's token is no tray.
pub(crate) fn says(service: Service, key: &str) -> bool {
    match service {
        Service::Daemon => key == keys::daemon_alive(),
        Service::Tray => {
            Client::of_key(key).is_some_and(|client| client.kind == ClientKind::Tray.as_str())
        }
    }
}

pub(crate) async fn service_info(
    caller: &Caller,
    service: Service,
) -> Result<ServiceInfo, RpcError> {
    match service {
        Service::Daemon => caller.call::<daemon::Info>(&(), &()).await,
        Service::Tray => caller.call::<tray::Info>(&(), &()).await,
    }
}

#[cfg(test)]
mod tests {
    use tokio::sync::oneshot;

    use super::*;

    /// A pump that holds `alive` for as long as its task lives.
    fn pump(alive: oneshot::Sender<()>) -> Task {
        Task::spawn(async move {
            let _alive = alive;
            std::future::pending::<()>().await;
        })
    }

    /// A lifetime dropped while its setup task is busy declaring (zenoh
    /// declares without yielding, so an abort can't stop it there) still
    /// stops the pumps that task goes on to spawn.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_lifetime_dropped_while_subscribing_stops_its_pumps() {
        let pumps = Pumps::default();
        let (alive, gone) = oneshot::channel();
        let (busy, declaring) = oneshot::channel();
        let setup = Task::spawn({
            let pumps = pumps.clone();
            async move {
                let _ = busy.send(());
                std::thread::sleep(Duration::from_millis(200));
                pumps.register(pump(alive));
                std::future::pending::<()>().await;
            }
        });
        declaring.await.unwrap();
        drop(Lifetime { setup, pumps });
        let stopped = tokio::time::timeout(Duration::from_secs(10), gone).await;
        assert!(
            matches!(stopped, Ok(Err(_))),
            "the pump outlived its lifetime"
        );
    }

    /// Ending a lifetime stops every pump, and waits for each.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn ending_a_lifetime_stops_every_pump() {
        let pumps = Pumps::default();
        let mut gone = Vec::new();
        for _ in 0..3 {
            let (alive, went) = oneshot::channel();
            pumps.register(pump(alive));
            gone.push(went);
        }
        let setup = Task::spawn(std::future::pending::<()>());
        Lifetime { setup, pumps }.end().await;
        for mut went in gone {
            assert!(
                matches!(went.try_recv(), Err(oneshot::error::TryRecvError::Closed)),
                "a pump was still running once the lifetime ended"
            );
        }
    }
}
