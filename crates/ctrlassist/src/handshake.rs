//! The version check a client runs against a service, such as the
//! daemon.
//!
//! The SDK talks only to a service whose version has the same
//! `major.minor` as its own, and a pre-release only to exactly itself
//! (see [`ctrlassist_protocol::is_compatible`]). The `info` rpc, whose format
//! is frozen, gives the service's version before anything else is
//! decoded.
//!
//! The answer holds for one lifetime of the service, from its liveliness
//! token appearing to the token going, and is kept only while the token
//! is present. A daemon that has withdrawn its token may still answer
//! while it drains, and its answer must not be taken for that of the
//! next daemon, as when a package is upgraded under a running client. A
//! call made while no token is present still gets its answer, but only a
//! check made within a lifetime settles the answer for that lifetime.
//! The client keeps the whole `info` reply for the lifetime, so the
//! service's version is read from the mirror without a call.
//!
//! The appearance and disappearance of the service's liveliness token
//! are announced here too, under the same lock as a settled check, so a
//! watcher receives them in the order they happened. A check's
//! [`StateEvent::VersionChecked`] always comes after its lifetime's
//! appearance and before its disappearance.

use std::future::Future;
use std::sync::Mutex;

use crate::connection::SessionId;
use ctrlassist_protocol::{VERSION, rpc};
use tokio::sync::broadcast;

use crate::{Error, Result, Service, StateEvent};

/// What a client knows about its service's version.
#[derive(Debug)]
pub(crate) struct Handshake {
    service: Service,
    /// Serializes checks, so that calls wait for the one in flight and
    /// don't each ask. Never held while `state` is locked.
    checking: tokio::sync::Mutex<()>,
    /// The settled answer for the current lifetime, if there is one.
    /// This is a plain mutex that is never held across an await, so a
    /// reader never waits on a check in flight: it sees the last settled
    /// answer, or none.
    state: Mutex<HandshakeState>,
}

#[derive(Debug, Default)]
struct HandshakeState {
    /// A counter incremented each time the service's token appears or
    /// goes. It keeps a check started in one lifetime, or between two,
    /// from settling the answer of the next.
    lifetime: u64,
    /// The session on which the service's token is present, or `None` if
    /// it isn't present. An answer is kept only while this is set, and
    /// holds only for this session: a client's connection has another
    /// session for the next daemon.
    session: Option<SessionId>,
    outcome: Option<CheckOutcome>,
}

#[derive(Debug, Clone)]
struct CheckOutcome {
    info: rpc::ServiceInfo,
    compatible: bool,
}

impl Handshake {
    pub(crate) fn new(service: Service) -> Self {
        Self {
            service,
            checking: tokio::sync::Mutex::new(()),
            state: Mutex::new(HandshakeState::default()),
        }
    }

    /// Checks the service's version, unless this lifetime already has an
    /// answer. Succeeds if the version is compatible.
    ///
    /// A call waits for a check already in flight, so nothing is sent to
    /// a daemon whose version isn't known yet. Settling an answer sends
    /// [`StateEvent::VersionChecked`] on `events`, followed by
    /// [`StateEvent::VersionMismatch`] if the versions don't match.
    ///
    /// `session` is the session the caller goes on to use for its own
    /// call, and `info` must ask on that same session. An answer settled
    /// for another session, such as the previous daemon's, isn't
    /// accepted.
    ///
    /// # Errors
    ///
    /// Fails with [`Error::VersionMismatch`] if the service's version is
    /// incompatible, and with the error from `info` if the service
    /// couldn't be asked, as when the daemon is down or the call times
    /// out. Such a failure isn't remembered, and neither is an answer
    /// received while the service's token isn't present: the next call
    /// asks again.
    pub(crate) async fn ensure_checked<F, Fut>(
        &self,
        events: &broadcast::Sender<StateEvent>,
        session: SessionId,
        info: F,
    ) -> Result<()>
    where
        F: FnOnce() -> Fut,
        Fut: Future<Output = Result<rpc::ServiceInfo>>,
    {
        if let Some(outcome) = self.outcome_for(&session) {
            return self.result_of(&outcome);
        }
        let _checking = self.checking.lock().await;
        let (lifetime, alive) = {
            let state = self.lock();
            let alive = state.session.as_ref() == Some(&session);
            if alive && let Some(outcome) = state.outcome.clone() {
                return self.result_of(&outcome);
            }
            (state.lifetime, alive)
        };
        let info = info().await?;
        let outcome = CheckOutcome {
            compatible: ctrlassist_protocol::is_compatible(VERSION, &info.version),
            info,
        };
        // Settle it only if the token was present on this session when
        // the check began and hasn't gone or come since; the answer
        // still stands for this call either way.
        let mut state = self.lock();
        if alive && state.lifetime == lifetime {
            state.outcome = Some(outcome.clone());
            for event in self.events(&outcome) {
                let _ = events.send(event);
            }
        }
        drop(state);
        self.result_of(&outcome)
    }

    /// Begins a lifetime, the service's token having appeared on
    /// `session`, and announces it. The lifetime has no answer yet.
    ///
    /// Returns the lifetime's number. A check that retries stops when
    /// that number changes.
    pub(crate) fn begin_lifetime(
        &self,
        events: &broadcast::Sender<StateEvent>,
        session: SessionId,
    ) -> u64 {
        let mut state = self.lock();
        state.lifetime += 1;
        state.session = Some(session);
        state.outcome = None;
        let _ = events.send(appeared(self.service));
        state.lifetime
    }

    /// Ends the lifetime, the service's token having gone, and announces
    /// it. The answer is cleared before the announcement, so a reader
    /// acting on the announcement finds none.
    ///
    /// Doesn't wait for a check in flight, whose answer won't be kept.
    pub(crate) fn end_lifetime(&self, events: &broadcast::Sender<StateEvent>) {
        let mut state = self.lock();
        state.lifetime += 1;
        state.session = None;
        state.outcome = None;
        let _ = events.send(disappeared(self.service));
    }

    /// Returns the service's `info` reply for this lifetime, once a check
    /// has settled.
    pub(crate) fn info(&self) -> Option<rpc::ServiceInfo> {
        self.current_outcome().map(|outcome| outcome.info)
    }

    /// Returns the current lifetime's number, which changes each time
    /// the service's token appears or goes.
    pub(crate) fn lifetime(&self) -> u64 {
        self.lock().lifetime
    }

    /// Returns the mismatch, if one is already known, without asking the
    /// service. Reads of the mirror are refused on it. A check still in
    /// flight counts as not known yet.
    pub(crate) fn known_mismatch(&self) -> Option<Error> {
        let outcome = self.current_outcome()?;
        (!outcome.compatible).then(|| self.mismatch(&outcome.info.version))
    }

    /// Returns a receiver of `events` from now on, and the earlier
    /// announcements that still hold: the appearance of a service that
    /// is up, and its settled check.
    ///
    /// Both are taken under the lock those announcements are sent under,
    /// so each announcement reaches the caller exactly once, either in
    /// the returned list or through the receiver.
    pub(crate) fn subscribe(
        &self,
        events: &broadcast::Sender<StateEvent>,
    ) -> (broadcast::Receiver<StateEvent>, Vec<StateEvent>) {
        let state = self.lock();
        let receiver = events.subscribe();
        let mut replay = Vec::new();
        if state.session.is_some() {
            replay.push(appeared(self.service));
            if let Some(outcome) = &state.outcome {
                replay.extend(self.events(outcome));
            }
        }
        (receiver, replay)
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, HandshakeState> {
        self.state
            .lock()
            .expect("nothing panics while the handshake lock is held")
    }

    fn current_outcome(&self) -> Option<CheckOutcome> {
        self.lock().outcome.clone()
    }

    /// Returns the settled answer, if it is for `session`.
    fn outcome_for(&self, session: &SessionId) -> Option<CheckOutcome> {
        let state = self.lock();
        (state.session.as_ref() == Some(session))
            .then(|| state.outcome.clone())
            .flatten()
    }

    fn result_of(&self, outcome: &CheckOutcome) -> Result<()> {
        if outcome.compatible {
            Ok(())
        } else {
            Err(self.mismatch(&outcome.info.version))
        }
    }

    fn events(&self, outcome: &CheckOutcome) -> Vec<StateEvent> {
        let mut events = vec![StateEvent::VersionChecked(self.service)];
        if !outcome.compatible {
            events.push(StateEvent::VersionMismatch {
                service: self.service,
                ours: VERSION.to_owned(),
                theirs: outcome.info.version.clone(),
            });
        }
        events
    }

    fn mismatch(&self, theirs: &str) -> Error {
        Error::VersionMismatch {
            service: self.service,
            ours: VERSION.to_owned(),
            theirs: theirs.to_owned(),
        }
    }
}

fn appeared(service: Service) -> StateEvent {
    match service {
        Service::Daemon => StateEvent::DaemonAppeared,
        Service::Tray => StateEvent::TrayAppeared,
    }
}

fn disappeared(service: Service) -> StateEvent {
    match service {
        Service::Daemon => StateEvent::DaemonDisappeared,
        Service::Tray => StateEvent::TrayDisappeared,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Returns a session id, a different one for each `which`.
    fn session(which: u8) -> SessionId {
        format!("{which:x}").parse().unwrap()
    }

    fn info(version: &str) -> rpc::ServiceInfo {
        rpc::ServiceInfo {
            version: version.to_string(),
            keys: Vec::new(),
            config: String::new(),
        }
    }

    fn drain(events: &mut broadcast::Receiver<StateEvent>) -> Vec<StateEvent> {
        std::iter::from_fn(|| events.try_recv().ok()).collect()
    }

    /// Checks that the answer of a daemon that has withdrawn its token,
    /// and still answers while it drains, stands for that call only. It
    /// isn't kept for the next daemon, which is checked afresh.
    #[tokio::test]
    async fn an_answer_got_with_no_token_is_not_kept_for_the_next_daemon() {
        let handshake = Handshake::new(Service::Daemon);
        let (events, mut receiver) = broadcast::channel(16);
        handshake.begin_lifetime(&events, session(1));
        handshake.end_lifetime(&events);
        // The old daemon runs another version, and still answers while
        // it drains.
        let old = handshake
            .ensure_checked(&events, session(1), || async { Ok(info("99.0.0")) })
            .await;
        assert!(matches!(old, Err(Error::VersionMismatch { .. })));
        assert!(handshake.info().is_none(), "nothing settled with no token");
        assert!(handshake.known_mismatch().is_none());

        // The new daemon runs this version, and its own check settles.
        handshake.begin_lifetime(&events, session(1));
        assert!(
            handshake.info().is_none(),
            "the new lifetime starts unchecked"
        );
        handshake
            .ensure_checked(&events, session(1), || async { Ok(info(VERSION)) })
            .await
            .unwrap();
        assert_eq!(handshake.info().unwrap().version, VERSION);
        assert_eq!(
            drain(&mut receiver),
            [
                StateEvent::DaemonAppeared,
                StateEvent::DaemonDisappeared,
                StateEvent::DaemonAppeared,
                StateEvent::VersionChecked(Service::Daemon),
            ],
            "a check settles only after its lifetime's appearance"
        );
    }

    /// Checks that a version check that began before the token appeared
    /// doesn't settle the lifetime that began while it was in flight.
    #[tokio::test]
    async fn a_check_begun_before_the_token_does_not_settle_its_lifetime() {
        let handshake = Handshake::new(Service::Daemon);
        let (events, _heard) = broadcast::channel(16);
        handshake
            .ensure_checked(&events, session(1), || async {
                handshake.begin_lifetime(&events, session(1));
                Ok(info(VERSION))
            })
            .await
            .unwrap();
        assert!(handshake.info().is_none());
    }

    /// Checks that a late subscriber gets each announcement exactly
    /// once, either in the replay it is handed or through its receiver.
    #[tokio::test]
    async fn a_late_subscriber_hears_each_announcement_once() {
        let handshake = Handshake::new(Service::Daemon);
        let (events, _heard) = broadcast::channel(16);
        let (_, replay) = handshake.subscribe(&events);
        assert!(replay.is_empty(), "nothing is up");

        handshake.begin_lifetime(&events, session(1));
        handshake
            .ensure_checked(&events, session(1), || async { Ok(info("99.0.0")) })
            .await
            .unwrap_err();
        let (mut late, replay) = handshake.subscribe(&events);
        assert_eq!(
            replay,
            [
                StateEvent::DaemonAppeared,
                StateEvent::VersionChecked(Service::Daemon),
                StateEvent::VersionMismatch {
                    service: Service::Daemon,
                    ours: VERSION.to_string(),
                    theirs: "99.0.0".to_string(),
                },
            ]
        );
        assert!(drain(&mut late).is_empty(), "not sent again");
        handshake.end_lifetime(&events);
        assert_eq!(drain(&mut late), [StateEvent::DaemonDisappeared]);
        let (_, replay) = handshake.subscribe(&events);
        assert!(replay.is_empty(), "nothing holds once it went");
    }

    /// Checks that an answer settled on one session isn't used for a
    /// call on another, such as the next daemon's. That call asks on
    /// its own session, and its answer settles nothing while the
    /// lifetime is still the first session's.
    #[tokio::test]
    async fn an_answer_is_the_session_s_it_was_got_on() {
        let handshake = Handshake::new(Service::Daemon);
        let (events, _) = broadcast::channel(16);
        handshake.begin_lifetime(&events, session(1));
        handshake
            .ensure_checked(&events, session(1), || async { Ok(info(VERSION)) })
            .await
            .unwrap();
        // A call on the next daemon's session, made before this client
        // has recorded that the first daemon went.
        let refused = handshake
            .ensure_checked(&events, session(2), || async { Ok(info("99.0.0")) })
            .await;
        assert!(matches!(refused, Err(Error::VersionMismatch { .. })));
        assert_eq!(handshake.info().unwrap().version, VERSION);
        assert!(handshake.known_mismatch().is_none(), "nothing was settled");
        handshake
            .ensure_checked(&events, session(1), || async { unreachable!("settled") })
            .await
            .unwrap();
    }
}
