//! Follows one service's lifetime, and keeps a mirror of its state for
//! as long as it lasts. Every mirror is kept the same way.
//!
//! A daemon's lifetime is the time its liveliness token is present.
//! While the token is present, the mirror holds one subscription for
//! each key expression it mirrors, and each subscription replays the
//! daemon's caches as history. When the token goes, the subscriptions
//! are dropped first and the mirror's state is cleared after them.
//!
//! The subscriptions can't be kept from one lifetime to the next.
//! zenoh-ext's advanced subscriber remembers the last sequence number
//! each publisher delivered and drops replayed samples at or below it,
//! so a mirror that had been cleared would never receive an unchanged
//! value again. Each time a token appears, new subscriptions are
//! declared and hydrate from the caches again. The token may be a
//! restarted daemon's, or the same daemon's after the session's link to
//! it was lost, as when the PC wakes and this process was frozen for longer
//! than zenoh's lease.
//!
//! Within a lifetime, zenoh-ext's recovery retransmits a lost sample
//! from the publisher's cache, once the publisher's heartbeat reveals
//! the gap.
//!
//! # Hydration
//!
//! A lifetime begins unhydrated: the history arrives after the
//! subscriptions are declared, and zenoh-ext doesn't report when all of
//! it has arrived. The daemon's `info` reply lists the keys it publishes
//! from a cache, so the mirror counts as hydrated once it has received a
//! sample for each listed key that its subscriptions match. It also
//! counts as hydrated at a deadline, because keys can change between the
//! reply and the history.
//!
//! # Presence
//!
//! Whether a service is present is learned from the connection. If
//! nothing is listening on the socket, the service is absent. A session
//! already holds the complete set of its daemon's tokens when it becomes
//! the connection's, so a service whose token isn't in that set is
//! absent too. A service whose token is in the set becomes known once
//! its keys are subscribed, and it reads as available from that moment.

use std::collections::{BTreeSet, HashSet};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use ctrlassist_protocol::endpoint::{daemon, tray};
use tokio::sync::{Notify, broadcast, mpsc, watch};
use tracing::{debug, warn};
use zenoh::Session;
use zenoh::key_expr::KeyExpr;
use zenoh::sample::Sample;
use zenoh_ext::{AdvancedSubscriber, AdvancedSubscriberBuilderExt, HistoryConfig, RecoveryConfig};

use crate::client::EVENT_CAPACITY;
use crate::connection::{self, Connection, ConnectionState, DaemonSession};
use crate::handshake::Handshake;
use crate::task::Task;
use crate::{Result, Service, ServiceInfo, StateEvent};

/// The wait before a failed subscription is first retried. It doubles
/// with each retry, up to [`SUBSCRIBE_RETRY_MAX`].
const SUBSCRIBE_RETRY_FIRST: Duration = Duration::from_millis(100);
const SUBSCRIBE_RETRY_MAX: Duration = Duration::from_secs(5);

/// The wait before a failed version check is first retried. It doubles
/// with each retry, up to [`CHECK_RETRY_MAX`].
const CHECK_RETRY_FIRST: Duration = Duration::from_secs(1);

/// The longest wait between retries of a version check.
const CHECK_RETRY_MAX: Duration = Duration::from_secs(30);

/// The longest a lifetime waits to be hydrated, measured from its token
/// appearing. After that, the mirror counts as hydrated with whatever
/// has arrived.
const HYDRATE_DEADLINE: Duration = Duration::from_secs(5);

/// The mirrored state of one service, which [`LifetimeMirror`] keeps
/// current.
pub(crate) trait Mirror: Default + std::fmt::Debug + Send + 'static {
    /// The service whose keys are mirrored.
    const SERVICE: Service;

    /// Returns the key expressions to subscribe to.
    fn keys() -> Vec<String>;

    /// Applies one sample, and returns the event to broadcast to
    /// watchers, if there is one.
    fn apply(&mut self, sample: &Sample) -> Option<StateEvent>;

    /// Clears the mirror when the service has gone, and returns one event
    /// for each thing that was showing.
    fn clear(&mut self) -> Vec<StateEvent>;

    /// What the mirror keeps that the service doesn't publish: the
    /// answer to a question the SDK asks it once in each lifetime.
    type Asked: Send;

    /// Asks the service on `session` for it. `None` from a mirror that
    /// asks for nothing.
    fn ask(session: &DaemonSession) -> impl Future<Output = Option<Result<Self::Asked>>> + Send;

    /// Keeps the service's answer, a refusal included, and returns the
    /// event to broadcast to watchers, if what is kept changed.
    fn keep(&mut self, answer: Result<Self::Asked>) -> Option<StateEvent>;

    /// Returns whether an answer has been kept in this lifetime, a
    /// refusal included. Always true of a mirror that asks for nothing.
    fn is_answered(&self) -> bool;
}

#[derive(Debug, Default)]
struct MirrorState<M> {
    mirror: M,
    /// Whether the service's token is present and every subscription is
    /// declared.
    alive: bool,
    /// Whether this lifetime counts as hydrated: its history has
    /// arrived, the deadline for it has passed, or the service's version
    /// is incompatible, in which case nothing it publishes is read. The
    /// module docs have the detail.
    hydrated: bool,
    /// The keys on which a sample has arrived during this lifetime.
    seen: HashSet<String>,
}

/// A mirror that follows a service's lifetime. See the module docs.
#[derive(Debug)]
pub(crate) struct LifetimeMirror<M> {
    state: Arc<Mutex<MirrorState<M>>>,
    events: broadcast::Sender<StateEvent>,
    handshake: Arc<Handshake>,
    /// Notified whenever a sample arrives, for the task waiting for
    /// hydration.
    arrived: Arc<Notify>,
    /// Whether it is known if the service is present. See the module
    /// docs. Once set, it is never cleared.
    known: Arc<watch::Sender<bool>>,
    /// The task that follows the service, held by each of the client's
    /// clones of this mirror. When the last clone is dropped, the task ends
    /// and releases the session it holds. The task's own clones hold
    /// `None`, because otherwise the task would keep itself alive.
    owner: Option<Arc<Task>>,
}

impl<M> Clone for LifetimeMirror<M> {
    fn clone(&self) -> Self {
        Self {
            state: Arc::clone(&self.state),
            events: self.events.clone(),
            handshake: Arc::clone(&self.handshake),
            arrived: Arc::clone(&self.arrived),
            known: Arc::clone(&self.known),
            owner: self.owner.clone(),
        }
    }
}

/// The tasks of one lifetime. The setup task subscribes, retrying until
/// it succeeds, then checks the service's version and waits for its
/// history. Each subscription has a pump task of its own.
struct Lifetime {
    setup: Task,
    pumps: PumpTasks,
}

impl Lifetime {
    /// Stops every task and waits for each to stop, so no sample is
    /// still being applied once this returns.
    async fn end(mut self) {
        self.setup.abort();
        // Once it has stopped, it registers no more pumps.
        self.setup.wait_stopped().await;
        let mut pumps = self.pumps.take();
        // Abort every pump before waiting for any. If this future is
        // dropped between two waits, because the task that follows the
        // service ended, the remaining pumps have been aborted all the
        // same.
        for pump in &pumps {
            pump.abort();
        }
        for pump in &mut pumps {
            pump.wait_stopped().await;
        }
    }
}

/// Ends the tasks of a lifetime dropped without [`Lifetime::end`], as when
/// the task that follows the service ended, so their subscriptions and
/// session are released too.
///
/// The setup task may still register pumps after this, while it
/// finishes what it was doing when it was aborted. They end when the
/// setup task drops its own handle to the list.
impl Drop for Lifetime {
    fn drop(&mut self) {
        self.setup.abort();
        drop(self.pumps.take());
    }
}

/// The pump tasks of one lifetime. Each is registered as it is spawned,
/// so none is left running if the lifetime ends or is dropped partway
/// through subscribing.
#[derive(Clone, Default)]
struct PumpTasks(Arc<Mutex<Vec<Task>>>);

impl PumpTasks {
    fn register(&self, pump: Task) {
        self.lock().push(pump);
    }

    /// Removes and returns every pump registered so far.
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
    /// Starts following `M`'s service on each session `connection` has.
    /// A lifetime begins when the session holds a token of the
    /// service's, and ends when any token it began with goes.
    pub(crate) fn start(connection: &Connection) -> Self {
        let (events, _) = broadcast::channel(EVENT_CAPACITY);
        let mut this = Self {
            state: Arc::new(Mutex::new(MirrorState::default())),
            events,
            handshake: Arc::new(Handshake::new(M::SERVICE)),
            arrived: Arc::new(Notify::new()),
            known: Arc::new(watch::Sender::new(false)),
            owner: None,
        };
        // The task is given the connection's state and not the
        // connection: a task that held the connection would keep it
        // alive, and so keep itself running.
        let task = Task::spawn(this.clone().run(connection.subscribe()));
        this.owner = Some(Arc::new(task));
        this
    }

    /// Returns whether it is known if the service is present: either its
    /// token was found and its keys are subscribed, or it was found to
    /// be absent.
    pub(crate) fn is_known(&self) -> bool {
        *self.known.borrow()
    }

    /// Waits until it is known whether the service is present.
    pub(crate) async fn wait_known(&self) {
        // The sender lives as long as this mirror, which is borrowed, so
        // the wait ends only with the answer.
        let _ = self.known.subscribe().wait_for(|known| *known).await;
    }

    /// Calls `read` with the mirrored state, and returns its result.
    pub(crate) fn read<R>(&self, read: impl FnOnce(&M) -> R) -> R {
        read(&self.lock().mirror)
    }

    /// Calls `read` with the mirrored state and whether this lifetime
    /// counts as hydrated, the two as they are at one moment.
    pub(crate) fn read_hydrated<R>(&self, read: impl FnOnce(&M, bool) -> R) -> R {
        let state = self.lock();
        read(&state.mirror, state.hydrated)
    }

    /// Returns whether the service's token is present and its keys are
    /// subscribed.
    pub(crate) fn is_available(&self) -> bool {
        self.lock().alive
    }

    /// Returns whether this lifetime counts as hydrated: its history has
    /// arrived, the deadline for it has passed, or the service's version
    /// is incompatible. `false` while the service is down.
    pub(crate) fn is_hydrated(&self) -> bool {
        self.lock().hydrated
    }

    /// Returns the channel on which the mirror's events and the version
    /// check's are sent.
    pub(crate) fn events(&self) -> &broadcast::Sender<StateEvent> {
        &self.events
    }

    /// Returns the service's version check, whose answer is cleared with
    /// each lifetime.
    pub(crate) fn handshake(&self) -> &Arc<Handshake> {
        &self.handshake
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, MirrorState<M>> {
        self.state
            .lock()
            .expect("nothing panics while the mirror lock is held")
    }

    /// Follows the service through each state of the connection, until
    /// the connection ends.
    async fn run(self, mut states: watch::Receiver<ConnectionState>) {
        loop {
            let state = states.borrow_and_update().clone();
            let there = match state {
                ConnectionState::Connecting => states.changed().await.is_ok(),
                ConnectionState::NoDaemon => {
                    // With no daemon, nothing is served through it
                    // either.
                    self.known.send_replace(true);
                    states.changed().await.is_ok()
                }
                ConnectionState::Connected(session) => {
                    self.run_on_session(&session, &mut states).await
                }
            };
            if !there {
                return;
            }
        }
    }

    /// Follows the service on one session, for as long as that session
    /// is the connection's. Returns whether the connection still exists.
    ///
    /// A lifetime begins when the session holds a token of the
    /// service's; it may hold more than one, as when two trays are
    /// running. The lifetime ends when any token it began with goes,
    /// and another begins at once if a token remains, so the service
    /// that is left is asked its own version. The last lifetime is
    /// ended when the session goes.
    async fn run_on_session(
        &self,
        session: &Arc<DaemonSession>,
        states: &mut watch::Receiver<ConnectionState>,
    ) -> bool {
        let mut tokens = session.tokens();
        // The current lifetime, and the service's tokens it began with.
        // It ends when any of those tokens goes, even if another of the
        // service's is present, as when a tray started while the last
        // one was going, or two were found at once. Which of them
        // answered the version check isn't known, and the one that is
        // left has to be asked its own version.
        let mut lifetime: Option<(Lifetime, BTreeSet<String>)> = None;
        let there = loop {
            let present = tokens.borrow_and_update().of_service(M::SERVICE);
            if let Some((ended, _)) = lifetime.take_if(|(_, with)| !with.is_subset(&present)) {
                self.end_lifetime(ended).await;
            }
            if lifetime.is_none() {
                if present.is_empty() {
                    // The session's set of tokens is complete, so the
                    // service isn't there.
                    self.known.send_replace(true);
                } else {
                    lifetime = Some((self.begin_lifetime(session), present));
                }
            }
            tokio::select! {
                () = connection::wait_changed(&mut tokens) => {}
                changed = states.changed() => break changed.is_ok(),
            }
        };
        if let Some((begun, _)) = lifetime {
            self.end_lifetime(begun).await;
        }
        there
    }

    /// Ends a lifetime. Its tasks are stopped first, then the state they
    /// mirrored is cleared, with an event for each thing that was
    /// showing. The event for the service's own disappearance is sent
    /// last.
    async fn end_lifetime(&self, lifetime: Lifetime) {
        lifetime.end().await;
        let removed = {
            let mut state = self.lock();
            state.alive = false;
            state.hydrated = false;
            state.seen.clear();
            state.mirror.clear()
        };
        for event in removed {
            let _ = self.events.send(event);
        }
        self.handshake.end_lifetime(&self.events);
    }

    /// Starts a lifetime on `session`, and returns its tasks.
    ///
    /// The setup task subscribes first and only then reports the
    /// service available, so a client that waits for the service finds
    /// the subscriptions in place, with their history replaying as it
    /// arrives. It then checks the service's version and waits for the
    /// history to arrive.
    fn begin_lifetime(&self, session: &Arc<DaemonSession>) -> Lifetime {
        let deadline = tokio::time::Instant::now() + HYDRATE_DEADLINE;
        let pumps = PumpTasks::default();
        let setup = Task::spawn({
            let this = self.clone();
            let session = Arc::clone(session);
            let pumps = pumps.clone();
            async move {
                this.subscribe(&session.zenoh, &pumps).await;
                // Subscribe before the lifetime is announced, so the
                // event for its settled version check can't be missed.
                let events = this.events.subscribe();
                this.lock().alive = true;
                this.known.send_replace(true);
                let lifetime = this
                    .handshake
                    .begin_lifetime(&this.events, session.zenoh.zid());
                let checked = this.events.subscribe();
                tokio::join!(
                    this.check_version(lifetime, &session),
                    this.ask(&session, checked),
                    this.wait_hydrated(events, deadline)
                );
            }
        });
        Lifetime { setup, pumps }
    }

    /// Checks the service's version as soon as its keys are subscribed, so
    /// that the version, and any mismatch, reaches a watcher without
    /// waiting for a call.
    ///
    /// A check that gets no answer is retried, with a growing wait
    /// between attempts, until one settles or the lifetime ends. This
    /// runs on the lifetime's setup task, so it ends with the lifetime
    /// and with the client.
    async fn check_version(&self, lifetime: u64, session: &DaemonSession) {
        let mut backoff = CHECK_RETRY_FIRST;
        loop {
            let checked = self
                .handshake
                .ensure_checked(&self.events, session.zenoh.zid(), || {
                    fetch_service_info(session, M::SERVICE)
                })
                .await;
            // Stop once the check has settled, even on a mismatch. Stop
            // too if the service went away: its next lifetime gets its
            // own check.
            if self.handshake.info().is_some() || self.handshake.lifetime() != lifetime {
                return;
            }
            if let Err(e) = checked {
                debug!(service = %M::SERVICE, error = &e as &(dyn std::error::Error + 'static), ?backoff, "version check failed; retrying");
            }
            tokio::time::sleep(backoff).await;
            backoff = (backoff * 2).min(CHECK_RETRY_MAX);
        }
    }

    /// Asks the service for what the mirror keeps beside what is
    /// published, once its version is known to be compatible, and keeps
    /// the answer.
    ///
    /// A refusal, or no answer, is kept too, for a client to show, and
    /// the question is asked again with the waits the version check
    /// has, until it is answered or the lifetime ends. This runs on the
    /// lifetime's setup task, so it ends with the lifetime and with the
    /// client. A service of a mismatched version isn't asked.
    async fn ask(&self, session: &DaemonSession, mut events: broadcast::Receiver<StateEvent>) {
        while self.handshake.info().is_none() {
            // Any event, a lag included, is a cue to look again.
            if matches!(
                events.recv().await,
                Err(broadcast::error::RecvError::Closed)
            ) {
                return;
            }
        }
        if self.handshake.known_mismatch().is_some() {
            return;
        }
        let mut backoff = CHECK_RETRY_FIRST;
        loop {
            let Some(answer) = M::ask(session).await else {
                return;
            };
            let answered = answer.is_ok();
            if let Err(error) = &answer {
                debug!(service = %M::SERVICE, error = error as &(dyn std::error::Error + 'static), ?backoff, "the service didn't answer what the client keeps of it; asking again");
            }
            let event = self.lock().mirror.keep(answer);
            self.arrived.notify_one();
            if let Some(event) = event {
                let _ = self.events.send(event);
            }
            if answered {
                return;
            }
            tokio::time::sleep(backoff).await;
            backoff = (backoff * 2).min(CHECK_RETRY_MAX);
        }
    }

    /// Waits until the mirror is hydrated, then marks it so and sends
    /// [`StateEvent::Hydrated`].
    ///
    /// Waits first for the version check's `info` reply, then for a
    /// sample on each cached key the reply lists that this mirror
    /// subscribes to, and for the answer to what the mirror asks the
    /// service itself, a refusal counting as one. Every wait stops at
    /// `deadline`. A service with a mismatched version lists nothing
    /// this client can read and isn't asked, so the mirror is hydrated
    /// at once.
    async fn wait_hydrated(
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
        let asked = info.is_some() && self.handshake.known_mismatch().is_none();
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
            let arrived_all = {
                let state = self.lock();
                expected.iter().all(|key| state.seen.contains(key))
                    && (!asked || state.mirror.is_answered())
            };
            if arrived_all {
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

    /// Subscribes to every key `M` mirrors, with history and recovery,
    /// retrying until all are declared. Each task that reads a
    /// subscription is registered in `pumps` as soon as it is spawned.
    ///
    /// The samples a subscription delivers are queued without a bound.
    /// Its history arrives while it is still being declared, before
    /// anything can read from it. zenoh's own queue holds 256 samples
    /// and blocks the session's reader when it is full, so a daemon with
    /// more state than that under one key would block the declaration
    /// forever, and the client would never find the daemon alive. The
    /// queue is bounded in practice by what the daemon publishes, which
    /// is its state.
    async fn subscribe(&self, session: &Session, pumps: &PumpTasks) {
        let mut backoff = SUBSCRIBE_RETRY_FIRST;
        loop {
            let mut failed = None;
            for key in M::keys() {
                let (samples, arriving) = mpsc::unbounded_channel();
                let declared = session
                    .declare_subscriber(key)
                    .callback(move |sample| {
                        // The send fails once the pump has stopped,
                        // when nothing reads the samples any more.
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
            // Dropping each pump drops its subscription.
            drop(pumps.take());
            tokio::time::sleep(backoff).await;
            backoff = (backoff * 2).min(SUBSCRIBE_RETRY_MAX);
        }
    }

    /// Applies the samples a subscription delivers, for as long as the
    /// subscription lives. This task holds the subscription, which is
    /// dropped when the task ends.
    async fn pump(
        self,
        subscriber: AdvancedSubscriber<()>,
        mut arriving: mpsc::UnboundedReceiver<Sample>,
    ) {
        let _subscriber = subscriber;
        while let Some(sample) = arriving.recv().await {
            let event = {
                let mut state = self.lock();
                state.seen.insert(sample.key_expr().to_string());
                state.mirror.apply(&sample)
            };
            self.arrived.notify_one();
            if let Some(event) = event {
                let _ = self.events.send(event);
            }
        }
    }
}

/// Asks `service` on `session` for its version and what it publishes.
pub(crate) async fn fetch_service_info(
    session: &DaemonSession,
    service: Service,
) -> Result<ServiceInfo> {
    match service {
        Service::Daemon => session.call::<daemon::Info>(service, &()).await,
        Service::Tray => session.call::<tray::Info>(service, &()).await,
    }
}

#[cfg(test)]
mod tests {
    use tokio::sync::oneshot;

    use super::*;

    /// Spawns a pump that holds `alive` for as long as its task lives.
    fn pump(alive: oneshot::Sender<()>) -> Task {
        Task::spawn(async move {
            let _alive = alive;
            std::future::pending::<()>().await;
        })
    }

    /// Checks that dropping a lifetime while its setup task is busy
    /// declaring still stops the pumps that task goes on to spawn.
    /// zenoh declares without yielding, so an abort can't stop the task
    /// there.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_lifetime_dropped_while_subscribing_stops_its_pumps() {
        let pumps = PumpTasks::default();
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

    /// Checks that ending a lifetime stops every pump, and waits for
    /// each.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn ending_a_lifetime_stops_every_pump() {
        let pumps = PumpTasks::default();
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
