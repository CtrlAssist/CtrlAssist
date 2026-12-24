//! The SDK against a live daemon, and against a stand-in where the test
//! needs a daemon that misbehaves: availability, the version check,
//! hydration, the mirror and the watcher's events.

use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use ctrlassist::{DaemonClient, Error, ErrorCode, StateEvent, StateWatcher, StateWatcherConfig};
use ctrlassist_daemon::{Daemon, Paths};
use ctrlassist_protocol::caller::RPC_TIMEOUT;
use ctrlassist_protocol::endpoint::{pad, setup};
use ctrlassist_protocol::error::WireError;
use ctrlassist_protocol::rpc::Ack;
use ctrlassist_protocol::serve::Responder;
use ctrlassist_protocol::{VERSION, keys};
use serde_json::json;
use tempfile::TempDir;
use zenoh::Session;
use zenoh::liveliness::LivelinessToken;

use crate::fake::{FakeDaemon, answer_info, answer_info_from};

/// How long a case waits for the client to converge.
const CONVERGE: Duration = Duration::from_secs(20);

/// A socket path short enough for the kernel's limit.
pub(crate) fn socket() -> (TempDir, PathBuf) {
    let dir = tempfile::Builder::new()
        .prefix("ca")
        .tempdir_in("/tmp")
        .unwrap();
    let socket = dir.path().join("zenoh.sock");
    (dir, socket)
}

/// A bare zenoh router on `socket`, as a daemon that serves nothing.
pub(crate) async fn router(socket: &std::path::Path) -> Session {
    zenoh::open(ctrlassist_protocol::bootstrap::router_config(socket).unwrap())
        .await
        .unwrap()
}

/// A session in client mode on `socket`, as a command opens its own and
/// a tray has its client's.
pub(crate) async fn session(socket: &std::path::Path) -> Session {
    zenoh::open(ctrlassist_protocol::bootstrap::client_config(socket).unwrap())
        .await
        .unwrap()
}

/// Poll `check` until it holds, failing with `what` at the deadline.
pub(crate) async fn eventually<F, Fut>(what: &str, mut check: F)
where
    F: FnMut() -> Fut,
    Fut: Future<Output = bool>,
{
    let deadline = tokio::time::Instant::now() + CONVERGE;
    while !check().await {
        assert!(tokio::time::Instant::now() < deadline, "{what}");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

pub(crate) async fn next_matching(
    watcher: &mut StateWatcher,
    want: impl Fn(&StateEvent) -> bool,
) -> StateEvent {
    tokio::time::timeout(CONVERGE, async {
        loop {
            let event = watcher.next().await.expect("watcher open");
            if want(&event) {
                return event;
            }
        }
    })
    .await
    .expect("the event never arrived")
}

pub(crate) async fn start_daemon(socket: &std::path::Path) -> Daemon {
    start_daemon_taking(socket, true).await
}

/// A daemon that takes the tests' fake pads for pads, or one that
/// doesn't, as a daemon in use doesn't.
pub(crate) async fn start_daemon_taking(socket: &std::path::Path, test_pads: bool) -> Daemon {
    let (input, reports) = Daemon::input_thread().unwrap();
    let paths = Paths {
        socket: socket.to_path_buf(),
        state: socket.with_file_name("state"),
        config: socket.with_file_name("config"),
        hider: socket.with_file_name("hider.sock"),
        test_pads,
        // Steam's, if a test puts one there; never the user's own.
        steam: vec![socket.with_file_name("config.vdf")],
        audio: Err("none in a test".to_string()),
    };
    Daemon::start(&paths, input, reports).await.unwrap()
}

/// No start-order assumptions: a client opened before the daemon's
/// socket even exists connects once the daemon appears, hydrates, and
/// reads the daemon's state; the state goes when the daemon does, and the
/// next lifetime is mirrored afresh.
#[tokio::test(flavor = "multi_thread")]
async fn a_client_follows_the_daemon_through_its_lifetimes() {
    let (_dir, socket) = socket();
    let client = DaemonClient::connect(&socket).unwrap();
    let mut watcher = StateWatcher::new(&client, None, StateWatcherConfig::default());
    assert!(!client.is_available(), "nothing is listening yet");
    assert!(!client.is_hydrated());
    assert!(client.service_info().is_none());
    assert_eq!(client.daemon_state().unwrap(), None);
    assert!(matches!(
        client.fetch_version().await,
        Err(Error::Unavailable { .. })
    ));

    for lifetime in 1..=2 {
        let daemon = start_daemon(&socket).await;
        next_matching(&mut watcher, |e| *e == StateEvent::DaemonAppeared).await;
        assert!(client.is_available(), "lifetime {lifetime}");
        next_matching(&mut watcher, |e| {
            *e == StateEvent::Hydrated(ctrlassist::Service::Daemon)
        })
        .await;
        assert!(client.is_hydrated(), "lifetime {lifetime}");
        // Hydrated means the listed state is in: no wait before the read.
        let state = client.daemon_state().unwrap().expect("hydrated");
        assert_eq!(state.version, VERSION);
        assert_eq!(state.realtime, daemon.is_realtime());
        assert_eq!(client.service_info().unwrap().version, VERSION);
        assert_eq!(client.fetch_version().await.unwrap(), VERSION);
        client.check_version().await.unwrap();

        daemon.stop().await;
        next_matching(&mut watcher, |e| *e == StateEvent::DaemonStateChanged).await;
        next_matching(&mut watcher, |e| *e == StateEvent::DaemonDisappeared).await;
        assert!(!client.is_available(), "lifetime {lifetime}");
        assert!(!client.is_hydrated(), "lifetime {lifetime}");
        assert_eq!(client.daemon_state().unwrap(), None);
        assert!(
            client.service_info().is_none(),
            "the version clears before the disappearance is announced"
        );
    }
}

/// A watcher built once the daemon is up and checked still hears of
/// both, and a change the daemon publishes reaches the mirror.
#[tokio::test(flavor = "multi_thread")]
async fn a_watcher_built_late_hears_what_already_happened() {
    let (_dir, socket) = socket();
    let mut daemon = FakeDaemon::start(&socket, VERSION).await;
    daemon
        .put(
            &keys::daemon(),
            &json!({"version": VERSION, "realtime": false, "hiding": "grab", "audio": {"state": "idle"}}),
        )
        .await;
    let client = DaemonClient::connect(&socket).unwrap();
    eventually("the client never hydrated", async || client.is_hydrated()).await;
    assert!(!client.daemon_state().unwrap().unwrap().realtime);

    // Handed over at once, in order, before anything forwarded.
    let mut watcher = StateWatcher::new(&client, None, StateWatcherConfig::default());
    assert_eq!(watcher.try_next(), Some(StateEvent::DaemonAppeared));
    assert_eq!(
        watcher.try_next(),
        Some(StateEvent::VersionChecked(ctrlassist::Service::Daemon))
    );

    daemon
        .put(
            &keys::daemon(),
            &json!({"version": VERSION, "realtime": true, "hiding": "grab", "audio": {"state": "idle"}}),
        )
        .await;
    next_matching(&mut watcher, |e| *e == StateEvent::DaemonStateChanged).await;
    assert!(client.daemon_state().unwrap().unwrap().realtime);

    daemon.delete(&keys::daemon()).await;
    next_matching(&mut watcher, |e| *e == StateEvent::DaemonStateChanged).await;
    assert_eq!(client.daemon_state().unwrap(), None);
    daemon.stop().await;
}

/// Dropping every copy of a client releases its session: its connection, and
/// the tasks that follow the daemon, don't outlive it.
#[tokio::test(flavor = "multi_thread")]
async fn a_dropped_client_closes_its_session() {
    let (_dir, socket) = socket();
    let mut daemon = FakeDaemon::start(&socket, VERSION).await;
    let client = DaemonClient::connect(&socket).unwrap();
    let copy = client.clone();
    eventually("the client never had a session", async || {
        client.is_hydrated() && daemon.sessions().await != 0
    })
    .await;

    // What the daemon publishes once the first copy has gone still
    // reaches the other: the session is there, and followed.
    drop(client);
    assert_eq!(copy.daemon_state().unwrap(), None);
    daemon
        .put(
            &keys::daemon(),
            &json!({"version": VERSION, "realtime": false, "hiding": "grab", "audio": {"state": "idle"}}),
        )
        .await;
    eventually("the remaining copy stopped following", async || {
        copy.daemon_state().unwrap().is_some()
    })
    .await;
    assert_eq!(
        daemon.sessions().await,
        1,
        "a remaining copy keeps the session"
    );
    drop(copy);
    eventually("the dropped client's session stayed open", async || {
        daemon.sessions().await == 0
    })
    .await;
}

/// A daemon on another release line is refused, gated reads included,
/// until it restarts on a matching version.
#[tokio::test(flavor = "multi_thread")]
async fn a_daemon_on_another_version_is_refused_until_it_restarts() {
    let (_dir, socket) = socket();
    let daemon = FakeDaemon::start(&socket, "99.0.0").await;
    let client = DaemonClient::connect(&socket).unwrap();
    let mut watcher = StateWatcher::new(&client, None, StateWatcherConfig::default());

    // The check runs as soon as the daemon appears, so the watcher hears
    // of its version, and of the mismatch, without a call.
    next_matching(&mut watcher, |e| {
        *e == StateEvent::VersionChecked(ctrlassist::Service::Daemon)
    })
    .await;
    let event = next_matching(&mut watcher, |e| {
        matches!(e, StateEvent::VersionMismatch { .. })
    })
    .await;
    assert_eq!(
        event,
        StateEvent::VersionMismatch {
            service: ctrlassist::Service::Daemon,
            ours: VERSION.to_string(),
            theirs: "99.0.0".to_string(),
        }
    );
    assert!(matches!(
        client.check_version().await,
        Err(Error::VersionMismatch { .. })
    ));
    assert!(matches!(
        client.daemon_state(),
        Err(Error::VersionMismatch { .. })
    ));
    assert_eq!(client.fetch_version().await.unwrap(), "99.0.0", "ungated");
    assert_eq!(client.service_info().unwrap().version, "99.0.0", "ungated");
    // A mismatched daemon lists nothing this client can read, so there is
    // nothing to wait for.
    eventually(
        "a mismatched daemon never counted as hydrated",
        async || client.is_hydrated(),
    )
    .await;

    // The daemon restarts on this version: its next lifetime is checked
    // afresh, and calls go through.
    daemon.stop().await;
    next_matching(&mut watcher, |e| *e == StateEvent::DaemonDisappeared).await;
    assert!(client.service_info().is_none());
    let _restarted = FakeDaemon::start(&socket, VERSION).await;
    next_matching(&mut watcher, |e| *e == StateEvent::DaemonAppeared).await;
    next_matching(&mut watcher, |e| {
        *e == StateEvent::VersionChecked(ctrlassist::Service::Daemon)
    })
    .await;
    assert_eq!(client.service_info().unwrap().version, VERSION);
    client.check_version().await.unwrap();
    assert!(client.daemon_state().is_ok());
}

/// A watcher built after the mismatch is already known still hears of it:
/// the announcement went out before it subscribed, so it replays it.
#[tokio::test(flavor = "multi_thread")]
async fn a_watcher_built_late_still_hears_of_a_known_mismatch() {
    let (_dir, socket) = socket();
    let _daemon = FakeDaemon::start(&socket, "99.0.0").await;
    let client = DaemonClient::connect(&socket).unwrap();
    // The verdict settles before any watcher exists.
    eventually("the version check never settled", async || {
        client.service_info().is_some()
    })
    .await;
    assert!(matches!(
        client.check_version().await,
        Err(Error::VersionMismatch { .. })
    ));
    let mut watcher = StateWatcher::new(&client, None, StateWatcherConfig::default());
    next_matching(&mut watcher, |e| {
        *e == StateEvent::VersionChecked(ctrlassist::Service::Daemon)
    })
    .await;
    let event = next_matching(&mut watcher, |e| {
        matches!(e, StateEvent::VersionMismatch { .. })
    })
    .await;
    assert!(matches!(
        event,
        StateEvent::VersionMismatch { theirs, .. } if theirs == "99.0.0"
    ));
}

/// A version check that fails is retried while the daemon stays up, so
/// its version is known without any call: here the daemon's liveliness
/// token comes up before it serves its `info` rpc.
#[tokio::test(flavor = "multi_thread")]
async fn a_failed_version_check_is_retried() {
    let (_dir, socket) = socket();
    let session = router(&socket).await;
    let _token = session
        .liveliness()
        .declare_token(keys::daemon_alive())
        .await
        .unwrap();
    let client = DaemonClient::connect(&socket).unwrap();
    let mut watcher = StateWatcher::new(&client, None, StateWatcherConfig::default());
    next_matching(&mut watcher, |e| *e == StateEvent::DaemonAppeared).await;
    // Outlast the first check, which waits out the matching deadline.
    tokio::time::sleep(ctrlassist_protocol::caller::MATCHING_DEADLINE + Duration::from_millis(500))
        .await;
    assert!(client.service_info().is_none());
    let _serve = answer_info(&session, VERSION, &Arc::new(Mutex::new(BTreeSet::new()))).await;
    next_matching(&mut watcher, |e| {
        *e == StateEvent::VersionChecked(ctrlassist::Service::Daemon)
    })
    .await;
    assert_eq!(client.service_info().unwrap().version, VERSION);
}

/// A listed key that never arrives (deleted after the `info` reply) holds
/// hydration only until the deadline.
#[tokio::test(flavor = "multi_thread")]
async fn hydration_ends_at_the_deadline_without_a_listed_key() {
    let (_dir, socket) = socket();
    let daemon = FakeDaemon::start(&socket, VERSION).await;
    daemon.list_unpublished(&keys::daemon());
    let client = DaemonClient::connect(&socket).unwrap();
    eventually("the daemon never appeared", async || {
        client.service_info().is_some()
    })
    .await;
    assert!(!client.is_hydrated(), "a listed key is missing");
    eventually("hydration never ended", async || client.is_hydrated()).await;
    assert_eq!(client.daemon_state().unwrap(), None);
}

/// A daemon that has withdrawn its token, and still answers while it
/// drains, can't settle the version check for the daemon that comes
/// next: that one is checked afresh once it appears, and its check is
/// announced after its appearance.
#[tokio::test(flavor = "multi_thread")]
async fn a_draining_daemon_s_version_is_not_kept_for_the_next() {
    let (_dir, socket) = socket();
    let session = router(&socket).await;
    let version = Arc::new(Mutex::new("99.0.0".to_string()));
    let _serve = answer_info_from(&session, &version, &Arc::default()).await;
    let token = session
        .liveliness()
        .declare_token(keys::daemon_alive())
        .await
        .unwrap();
    let client = DaemonClient::connect(&socket).unwrap();
    let mut watcher = StateWatcher::new(&client, None, StateWatcherConfig::default());
    next_matching(&mut watcher, |e| {
        matches!(e, StateEvent::VersionMismatch { .. })
    })
    .await;
    assert!(client.is_token_present());

    // The token goes, and the daemon answers on as it drains.
    token.undeclare().await.unwrap();
    next_matching(&mut watcher, |e| *e == StateEvent::DaemonDisappeared).await;
    assert!(!client.is_token_present());
    assert!(matches!(
        client.check_version().await,
        Err(Error::VersionMismatch { .. })
    ));
    assert!(
        client.service_info().is_none(),
        "nothing kept with no token"
    );

    // The next daemon, on this version.
    *version.lock().unwrap() = VERSION.to_string();
    let _token = session
        .liveliness()
        .declare_token(keys::daemon_alive())
        .await
        .unwrap();
    let lifecycle = |e: &StateEvent| {
        matches!(
            e,
            StateEvent::DaemonAppeared
                | StateEvent::DaemonDisappeared
                | StateEvent::VersionChecked(_)
                | StateEvent::VersionMismatch { .. }
        )
    };
    assert_eq!(
        next_matching(&mut watcher, lifecycle).await,
        StateEvent::DaemonAppeared
    );
    assert_eq!(
        next_matching(&mut watcher, lifecycle).await,
        StateEvent::VersionChecked(ctrlassist::Service::Daemon)
    );
    assert_eq!(client.service_info().unwrap().version, VERSION);
    client.check_version().await.unwrap();
}

/// A client dropped while its version check still retries lets go of
/// its connection: the retrying ends with the client.
#[tokio::test(flavor = "multi_thread")]
async fn a_client_dropped_before_its_version_check_settles_closes_its_session() {
    let (_dir, socket) = socket();
    let session = router(&socket).await;
    // Present, but never answering `info`.
    let _token = session
        .liveliness()
        .declare_token(keys::daemon_alive())
        .await
        .unwrap();
    let client = DaemonClient::connect(&socket).unwrap();
    let mut watcher = StateWatcher::new(&client, None, StateWatcherConfig::default());
    next_matching(&mut watcher, |e| *e == StateEvent::DaemonAppeared).await;
    assert!(client.service_info().is_none());
    drop(client);
    eventually("the dropped client's session stayed open", async || {
        session.info().transports().await.count() == 0
    })
    .await;
    let ended = tokio::time::timeout(CONVERGE, watcher.next()).await;
    assert_eq!(ended.ok(), Some(None), "the watcher ends with the client");
}

/// A client dropped at any point while it takes up a daemon, its
/// subscriptions half declared included, lets go of its connection: no task
/// that reads them outlives it.
#[tokio::test(flavor = "multi_thread")]
async fn a_client_dropped_as_it_subscribes_closes_its_session() {
    let (_dir, socket) = socket();
    let mut daemon = FakeDaemon::start(&socket, VERSION).await;
    daemon
        .put(
            &keys::daemon(),
            &json!({"version": VERSION, "realtime": false, "hiding": "grab", "audio": {"state": "idle"}}),
        )
        .await;
    // How many were dropped with a session open: with none, nothing
    // here was tried.
    let mut connected = 0;
    for wait in 0..20 {
        let client = DaemonClient::connect(&socket).unwrap();
        tokio::time::sleep(Duration::from_millis(wait)).await;
        connected += usize::from(client.session().is_some());
        drop(client);
        eventually("a dropped client's session stayed open", async || {
            daemon.sessions().await == 0
        })
        .await;
    }
    assert!(connected > 0, "no client had a session to close");
    daemon.stop().await;
}

/// A stand-in daemon on this version with its token up, which answers
/// `info` and hands each setup rpc to the test: the session (whose
/// dropping takes the token, the rpcs and the connection) and the setup rpcs
/// as they arrive.
async fn stand_in(socket: &std::path::Path) -> (Session, LivelinessToken, Queryable) {
    let session = router(socket).await;
    // Answers for as long as the session is open.
    drop(answer_info(&session, VERSION, &Arc::default()).await);
    let setups = session
        .declare_queryable(setup::Incoming::wild())
        .await
        .unwrap();
    let token = session
        .liveliness()
        .declare_token(keys::daemon_alive())
        .await
        .unwrap();
    (session, token, setups)
}

type Queryable = zenoh::query::Queryable<zenoh::handlers::FifoChannelHandler<zenoh::query::Query>>;

/// The next `start` the stand-in is asked, with the responder that owes
/// its reply.
async fn asked_to_start(setups: &Queryable) -> Responder<setup::Start> {
    let query = setups.recv_async().await.unwrap();
    let start = match setup::Incoming::receive(query).await {
        Some(((), setup::Incoming::Start(_, responder))) => Some(responder),
        _ => None,
    };
    start.unwrap()
}

/// A refusal with a code that a later release of the daemon added is
/// still a refusal to the caller, with its message and the code as it
/// came.
#[tokio::test(flavor = "multi_thread")]
async fn a_refusal_with_a_code_from_a_later_release_keeps_its_message() {
    let (_dir, socket) = socket();
    let (_session, _token, setups) = stand_in(&socket).await;
    let client = DaemonClient::connect(&socket).unwrap();
    let refusing = tokio::spawn(async move {
        let newer: WireError =
            serde_json::from_str(r#"{"code":"pad-on-fire","message":"the pad is on fire"}"#)
                .unwrap();
        asked_to_start(&setups).await.err(&newer).await;
    });
    let refused = client.start_setup("couch").await.unwrap_err();
    assert!(
        matches!(
            &refused,
            Error::Rpc {
                code: ErrorCode::Unknown(code),
                message,
            } if code.as_str() == "pad-on-fire" && message == "the pad is on fire"
        ),
        "{refused:?}"
    );
    assert_eq!(refused.to_string(), "the pad is on fire (pad-on-fire)");
    refusing.await.unwrap();
}

/// A start answered later than a read would wait is still answered: it
/// is waited for while the daemon's token is there, however long.
#[tokio::test(flavor = "multi_thread")]
async fn a_slow_start_is_waited_for_while_the_daemon_is_there() {
    let (_dir, socket) = socket();
    let (_session, _token, setups) = stand_in(&socket).await;
    let client = DaemonClient::connect(&socket).unwrap();
    let answering = tokio::spawn(async move {
        let responder = asked_to_start(&setups).await;
        tokio::time::sleep(RPC_TIMEOUT + Duration::from_secs(1)).await;
        responder.ok(&Ack {}).await;
    });
    let asked = tokio::time::Instant::now();
    client.start_setup("couch").await.unwrap();
    assert!(asked.elapsed() > RPC_TIMEOUT, "answered as late as it was");
    answering.await.unwrap();
}

/// A daemon whose token goes while it holds a start, unanswered, fails
/// the call as the token goes, not at any time limit; and a start asked
/// of a daemon without its token fails at once, unasked.
#[tokio::test(flavor = "multi_thread")]
async fn a_start_fails_as_the_daemon_s_token_goes() {
    let (_dir, socket) = socket();
    let (_session, token, setups) = stand_in(&socket).await;
    let client = DaemonClient::connect(&socket).unwrap();
    let (held, holding) = tokio::sync::oneshot::channel();
    let holder = tokio::spawn(async move {
        let responder = asked_to_start(&setups).await;
        held.send(()).unwrap();
        // Unanswered until the test lets go of it.
        std::future::pending::<()>().await;
        drop((responder, setups));
    });
    let starting = tokio::spawn({
        let client = client.clone();
        async move { client.start_setup("couch").await }
    });
    holding.await.unwrap();
    let went = tokio::time::Instant::now();
    token.undeclare().await.unwrap();
    let outcome = starting.await.unwrap();
    assert!(
        matches!(
            outcome,
            Err(Error::Gone {
                service: ctrlassist::Service::Daemon
            })
        ),
        "{outcome:?}"
    );
    assert!(went.elapsed() < RPC_TIMEOUT, "failed as the token went");
    assert_eq!(
        outcome.unwrap_err().to_string(),
        "the daemon went away before it answered"
    );

    // Without its token, the daemon isn't asked.
    let again = client.start_setup("couch").await;
    assert!(matches!(again, Err(Error::Gone { .. })), "{again:?}");
    holder.abort();
}

/// `try_next` hands over a queued event without waiting, and nothing when
/// the queue is empty.
#[tokio::test(flavor = "multi_thread")]
async fn try_next_drains_without_waiting() {
    let (_dir, socket) = socket();
    let client = DaemonClient::connect(&socket).unwrap();
    let mut idle = StateWatcher::new(&client, None, StateWatcherConfig::default());
    assert!(idle.try_next().is_none(), "no daemon, no events");
    let mut config = StateWatcherConfig::default();
    config.fallback_poll_interval = Duration::ZERO;
    let mut silent = StateWatcher::new(&client, None, config.clone());
    config.fallback_poll_interval = Duration::from_millis(20);
    let mut polling = StateWatcher::new(&client, None, config);
    // A poll that zero hadn't turned off would have come due no later
    // than this one.
    eventually("the fallback poll never came due", || {
        std::future::ready(polling.try_next() == Some(StateEvent::FallbackPoll))
    })
    .await;
    assert!(silent.try_next().is_none(), "zero turns the poll off");
}

/// A new client reads as not available before it has found out either
/// way. With no daemon, its presence is known once the client's connection has
/// found nobody on the socket, and the client reads as not available
/// from then; a tray's client at the same socket finds out the same way.
#[tokio::test(flavor = "multi_thread")]
async fn presence_is_known_once_nobody_is_found_on_the_socket() {
    let (dir, _socket) = socket();
    // Once for a socket that was never there, once for one a stopped
    // daemon left behind.
    for stale in [false, true] {
        let socket = dir.path().join(format!("absent-{stale}.sock"));
        if stale {
            drop(std::os::unix::net::UnixListener::bind(&socket).unwrap());
        }
        let daemon = DaemonClient::connect(&socket).unwrap();
        let tray = ctrlassist::TrayClient::connect(&socket).unwrap();
        tokio::time::timeout(CONVERGE, daemon.wait_presence_known())
            .await
            .expect("nobody on the socket is no daemon");
        tokio::time::timeout(CONVERGE, tray.wait_presence_known())
            .await
            .expect("no daemon is no tray seen through it");
        assert!(daemon.is_presence_known() && !daemon.is_available());
        assert!(tray.is_presence_known() && !tray.is_available());
    }
}

/// With a daemon up before the client, its presence is never known as
/// absent: the moment it is known, the client reads as available. A
/// tray that isn't on that daemon's socket is known as absent from the
/// tokens the daemon holds, whether its client has a connection of its own or
/// shares the daemon client's.
#[tokio::test(flavor = "multi_thread")]
async fn presence_is_known_as_available_for_a_daemon_already_up() {
    let (_dir, socket) = socket();
    let _daemon = start_daemon(&socket).await;
    // Each client has a connection of its own, so each run races its first
    // session against the mirror's first lifetime anew.
    for _ in 0..20 {
        let daemon = DaemonClient::connect(&socket).unwrap();
        // Known first: it is set only once the client reads as available.
        let known = daemon.is_presence_known();
        assert!(!known || daemon.is_available(), "known as absent");
        tokio::time::timeout(CONVERGE, daemon.wait_presence_known())
            .await
            .expect("a running daemon is found");
        assert!(
            daemon.is_available(),
            "known with the daemon up means available"
        );
    }
    let daemon = DaemonClient::connect(&socket).unwrap();
    let beside = ctrlassist::TrayClient::with_daemon(&daemon);
    let alone = ctrlassist::TrayClient::connect(&socket).unwrap();
    for tray in [beside, alone] {
        tokio::time::timeout(CONVERGE, tray.wait_presence_known())
            .await
            .expect("a daemon that holds no tray's token has no tray");
        assert!(!tray.is_available());
    }
}

/// With a tray's token up before its client, the tray's presence is
/// never known as absent either.
#[tokio::test(flavor = "multi_thread")]
async fn presence_is_known_as_available_for_a_tray_already_up() {
    let (_dir, socket) = socket();
    let _daemon = start_daemon(&socket).await;
    // As a tray says so: on a session of its own, in client mode, which
    // the daemon relays to its other clients.
    let serving = session(&socket).await;
    let _there = ctrlassist::Announcement::declare(&serving, ctrlassist::ClientKind::Tray)
        .await
        .unwrap();
    // Declared is sent, not yet the daemon's to relay: up, for a client,
    // is from when the daemon holds it.
    let looking = DaemonClient::connect(&socket).unwrap();
    eventually("the tray's token never reached the daemon", async || {
        !looking.clients().is_empty()
    })
    .await;
    for _ in 0..20 {
        let tray = ctrlassist::TrayClient::connect(&socket).unwrap();
        let known = tray.is_presence_known();
        assert!(!known || tray.is_available(), "known as absent");
        tokio::time::timeout(CONVERGE, tray.wait_presence_known())
            .await
            .expect("a running tray is found");
        assert!(
            tray.is_available(),
            "known with the tray up means available"
        );
    }
}

/// A client over a session it was handed knows the daemon's presence
/// by that session: what listens there holds no daemon's token.
#[tokio::test(flavor = "multi_thread")]
async fn a_client_over_its_callers_session_knows_no_daemon_is_behind_it() {
    let (_dir, socket) = socket();
    let _router = router(&socket).await;
    let session = session(&socket).await;
    let daemon = DaemonClient::with_session(session).await;
    tokio::time::timeout(CONVERGE, daemon.wait_presence_known())
        .await
        .expect("a session with no daemon's token behind it is no daemon");
    assert!(!daemon.is_available());
}

/// A socket file left by a daemon that died is nobody: the client
/// reads as not available on it, and takes up the daemon that starts
/// over it, on one connection.
#[tokio::test(flavor = "multi_thread")]
async fn a_socket_left_behind_is_waited_past() {
    let (_dir, socket) = socket();
    drop(std::os::unix::net::UnixListener::bind(&socket).unwrap());
    let client = DaemonClient::connect(&socket).unwrap();
    tokio::time::timeout(CONVERGE, client.wait_presence_known())
        .await
        .expect("a socket with nobody behind it is no daemon");
    assert!(!client.is_available());

    let daemon = FakeDaemon::start(&socket, VERSION).await;
    eventually(
        "the daemon that started over it was never found",
        async || client.is_hydrated(),
    )
    .await;
    eventually("the client has other than its one session", async || {
        daemon.sessions().await == 1
    })
    .await;
    daemon.stop().await;
}

/// A pad's mirror kept through a daemon's restart is the pad's again
/// under the next daemon, without being asked for again.
#[tokio::test(flavor = "multi_thread")]
async fn a_pad_s_mirror_follows_the_daemon_through_its_lifetimes() {
    let (_dir, socket) = socket();
    let client = DaemonClient::connect(&socket).unwrap();
    // Asked for with no daemon there: it waits for one, as the client does.
    let mirror = client.mirror_pad("address:0a:1b:2c:3d:4e:14");
    assert_eq!(mirror.latest(), None);
    let key = keys::mirror(&keys::pad_id("address:0a:1b:2c:3d:4e:14"));
    let held = |left: f32| ctrlassist::PadSnapshot {
        left: [left, 0.0],
        right: [0.0, 0.0],
        triggers: [0.0, 0.0],
        buttons: Vec::new(),
        touched: Vec::new(),
        motion: None,
        touchpad: None,
        second_touchpad: None,
    };
    let mut sessions = Vec::new();
    for lifetime in [1.0, 0.5] {
        let daemon = router(&socket).await;
        let _token = daemon
            .liveliness()
            .declare_token(keys::daemon_alive())
            .await
            .unwrap();
        // What isn't a pad's state is passed over.
        daemon.put(&key, "not a mirror").await.unwrap();
        // Published as the daemon does, to whoever subscribes by then.
        eventually("the pad's mirror never reached the client", async || {
            daemon
                .put(&key, serde_json::to_vec(&held(lifetime)).unwrap())
                .await
                .unwrap();
            mirror.latest() == Some(held(lifetime))
        })
        .await;
        sessions.push(client.session().unwrap().zid());
        daemon.close().await.unwrap();
        eventually("the session outlived its daemon", async || {
            client.session().is_none()
        })
        .await;
    }
    assert_ne!(
        sessions[0], sessions[1],
        "subscribed again, on the session the next daemon has"
    );
}

/// What the client's connection rests on, held to. A session that subscribes
/// to liveliness tokens, asking for those there already, and then asks
/// which there are, has heard every one of them by the time the answer
/// ends: the answer comes on the same connection after them, so its end is
/// theirs, which a subscription's history has none of its own to say.
/// What the answer itself holds can't be gone by: zenoh, in the
/// client's own process, passes over what it has already handed that
/// session, so it holds none of them, some or all as the history
/// arrives. Seen of zenoh 1.10.2, and promised by nothing. If a release
/// changes it, this says so; that a token so heard is said to go when
/// its daemon is killed is `a_daemon_that_dies_is_gone_to_a_client_that_found_it_there`.
#[tokio::test(flavor = "multi_thread")]
async fn zenoh_has_told_a_session_its_tokens_by_the_time_it_answers_which_there_are() {
    let (_dir, socket) = socket();
    let daemon = router(&socket).await;
    let _daemons = daemon
        .liveliness()
        .declare_token(keys::daemon_alive())
        .await
        .unwrap();
    // One the daemon relays, as well as its own.
    let other = session(&socket).await;
    let _others = ctrlassist::Announcement::declare(&other, ctrlassist::ClientKind::Tui)
        .await
        .unwrap();
    eventually("the other's token never reached the daemon", async || {
        let replies = daemon.liveliness().get(keys::alive_wild()).await.unwrap();
        let mut told = 0;
        while let Ok(reply) = replies.recv_async().await {
            told += usize::from(reply.result().is_ok());
        }
        told == 2
    })
    .await;

    // As the connection does, several times over: each is a session anew.
    for _ in 0..20 {
        let asking = session(&socket).await;
        let heard = Arc::new(Mutex::new(BTreeSet::new()));
        let _subscriber = asking
            .liveliness()
            .declare_subscriber(keys::alive_wild())
            .history(true)
            .callback({
                let heard = Arc::clone(&heard);
                move |sample| {
                    heard.lock().unwrap().insert(sample.key_expr().to_string());
                }
            })
            .await
            .unwrap();
        let replies = asking.liveliness().get(keys::alive_wild()).await.unwrap();
        while replies.recv_async().await.is_ok() {}
        // With no wait: the answer's end is the history's.
        assert_eq!(heard.lock().unwrap().len(), 2, "heard by the answer's end");
    }
}

/// A session the caller gave that is closed later is no daemon from
/// then: the client says so, and what it keeps on the session, its own
/// token and a pad's mirror, is kept by nothing and fails nothing.
#[tokio::test(flavor = "multi_thread")]
async fn a_client_whose_own_session_closes_has_no_daemon_from_then() {
    let (_dir, socket) = socket();
    let daemon = FakeDaemon::start(&socket, VERSION).await;
    let given = session(&socket).await;
    let client = DaemonClient::with_session(given.clone()).await;
    let mut watcher = StateWatcher::new(&client, None, StateWatcherConfig::default());
    next_matching(&mut watcher, |e| *e == StateEvent::DaemonAppeared).await;
    assert!(client.is_token_present());

    given.close().await.unwrap();
    next_matching(&mut watcher, |e| *e == StateEvent::DaemonDisappeared).await;
    assert!(!client.is_available() && !client.is_token_present());
    assert_eq!(client.session().map(|session| session.zid()), None);
    // Asked of nobody.
    let _there = client.announce(ctrlassist::ClientKind::Tui);
    let mirror = client.mirror_pad("address:0a:1b:2c:3d:4e:14");
    assert_eq!(mirror.latest(), None);
    assert!(matches!(
        client.fetch_version().await,
        Err(Error::Unavailable { .. })
    ));
    daemon.stop().await;
}

/// Somebody at the socket who takes a connection and says nothing, as a
/// daemon that is stalled, is neither a daemon nor nobody: its presence
/// isn't known, and a call gives it the time a service has to be found
/// in, and no longer.
#[tokio::test(flavor = "multi_thread")]
async fn somebody_who_says_nothing_is_neither_there_nor_known_absent() {
    let (_dir, socket) = socket();
    let _silent = std::os::unix::net::UnixListener::bind(&socket).unwrap();
    let client = DaemonClient::connect(&socket).unwrap();
    let asked = std::time::Instant::now();
    assert!(matches!(
        client.fetch_version().await,
        Err(Error::Unavailable { .. })
    ));
    assert!(
        asked.elapsed() >= ctrlassist_protocol::caller::MATCHING_DEADLINE,
        "given up on before a service's time to be found"
    );
    assert!(asked.elapsed() < RPC_TIMEOUT + ctrlassist_protocol::caller::MATCHING_DEADLINE);
    assert!(!client.is_presence_known() && !client.is_available());
}

/// A session that is closed when it is handed over is no daemon: the
/// client says so, and what is asked of it, to say it is there or to
/// mirror a pad, is asked of nobody and fails nothing.
#[tokio::test(flavor = "multi_thread")]
async fn a_client_over_a_closed_session_has_no_daemon() {
    let (_dir, socket) = socket();
    let router = router(&socket).await;
    let session = session(&socket).await;
    session.close().await.unwrap();
    assert!(
        ctrlassist::Announcement::declare(&session, ctrlassist::ClientKind::Tray)
            .await
            .is_err()
    );
    let client = DaemonClient::with_session(session).await;
    tokio::time::timeout(CONVERGE, client.wait_presence_known())
        .await
        .expect("a closed session is no daemon");
    assert!(!client.is_available() && !client.is_token_present());
    assert_eq!(client.session().map(|session| session.zid()), None);
    let _there = client.announce(ctrlassist::ClientKind::Tui);
    let mirror = client.mirror_pad("address:0a:1b:2c:3d:4e:14");
    assert_eq!(mirror.latest(), None);
    assert_eq!(client.clients(), Vec::new());
    assert!(matches!(
        client.fetch_version().await,
        Err(Error::Unavailable { .. })
    ));
    drop(router);
}

/// A socket path that zenoh can't be given is refused as the client is
/// made, for the daemon's client and the tray's alike.
#[tokio::test(flavor = "multi_thread")]
async fn a_socket_path_zenoh_can_t_be_given_is_refused() {
    use std::os::unix::ffi::OsStrExt;

    let path = std::path::Path::new(std::ffi::OsStr::from_bytes(b"/tmp/\xff.sock"));
    assert!(matches!(
        DaemonClient::connect(path),
        Err(Error::Transport { .. })
    ));
    assert!(matches!(
        ctrlassist::TrayClient::connect(path),
        Err(Error::Transport { .. })
    ));
}

/// A daemon that dies takes its token with it, for a client that found
/// it already there: killed, it withdraws nothing, and it is the lost
/// session that says it went. The daemon here is a process of its own,
/// so that it can be killed.
#[tokio::test(flavor = "multi_thread")]
async fn a_daemon_that_dies_is_gone_to_a_client_that_found_it_there() {
    let (_dir, socket) = socket();
    let daemon = Dying::on(&socket);
    let client = DaemonClient::connect(&socket).unwrap();
    let mut watcher = StateWatcher::new(&client, None, StateWatcherConfig::default());
    next_matching(&mut watcher, |e| *e == StateEvent::DaemonAppeared).await;
    assert!(client.is_token_present());
    let first = client.session().unwrap().zid();

    drop(daemon);
    next_matching(&mut watcher, |e| *e == StateEvent::DaemonDisappeared).await;
    assert!(!client.is_available() && !client.is_token_present());
    assert_eq!(client.clients(), Vec::new());

    // And the next one is found, as a daemon of its own.
    let _next = Dying::on(&socket);
    next_matching(&mut watcher, |e| *e == StateEvent::DaemonAppeared).await;
    assert_ne!(client.session().unwrap().zid(), first);
}

/// This test binary run again as a stand-in daemon, which holds a
/// daemon's token, says its version and answers nothing else: killed as this is dropped, by a
/// test that fails as by one that is done with it.
struct Dying(std::process::Child);

impl Drop for Dying {
    fn drop(&mut self) {
        // Gone already is as good.
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

impl Dying {
    fn on(socket: &std::path::Path) -> Self {
        let child = Self::spawned(socket);
        // Its token declared, and so there to be found already holding
        // it: it says so by a file beside its socket.
        let ready = socket.with_extension("ready");
        let deadline = std::time::Instant::now() + CONVERGE;
        while !ready.exists() {
            assert!(
                std::time::Instant::now() < deadline,
                "the stand-in never came up"
            );
            std::thread::sleep(Duration::from_millis(20));
        }
        std::fs::remove_file(ready).unwrap();
        child
    }

    fn spawned(socket: &std::path::Path) -> Self {
        let child = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "client::a_stand_in_daemon_to_be_killed",
                "--ignored",
            ])
            .env("CTRLASSIST_TEST_DYING_DAEMON", socket)
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .unwrap();
        Self(child)
    }
}

/// Not a test: what [`Dying`] runs, until it is killed.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "run by another test, as a process to kill"]
async fn a_stand_in_daemon_to_be_killed() {
    let Some(socket) = std::env::var_os("CTRLASSIST_TEST_DYING_DAEMON") else {
        return;
    };
    let session = zenoh::open(
        ctrlassist_protocol::bootstrap::router_config(std::path::Path::new(&socket)).unwrap(),
    )
    .await
    .unwrap();
    let _token = session
        .liveliness()
        .declare_token(keys::daemon_alive())
        .await
        .unwrap();
    // Its version is answered, and what else is asked of it is held and
    // never answered: how many it holds is said by a file beside its
    // socket.
    let _info = answer_info(&session, VERSION, &Arc::default()).await;
    let asked = std::path::Path::new(&socket).with_extension("asked");
    let held = Arc::new(Mutex::new(Vec::new()));
    let mut holding = Vec::new();
    for keys in [
        HELD.to_string(),
        setup::Incoming::wild(),
        pad::Incoming::wild(),
    ] {
        let (asked, held) = (asked.clone(), Arc::clone(&held));
        let queryable = session
            .declare_queryable(keys)
            .callback(move |query| {
                let mut held = held.lock().unwrap();
                held.push(query);
                std::fs::write(&asked, held.len().to_string()).unwrap();
            })
            .await
            .unwrap();
        holding.push(queryable);
    }
    std::fs::write(std::path::Path::new(&socket).with_extension("ready"), "").unwrap();
    std::future::pending::<()>().await;
}

/// Waits until the stand-in daemon on `socket` holds `calls` unanswered.
async fn asked(socket: &std::path::Path, calls: usize) {
    eventually("the stand-in was never asked", async || {
        std::fs::read_to_string(socket.with_extension("asked")).ok() == Some(calls.to_string())
    })
    .await;
}

/// A call a daemon holds as it is killed fails as its daemon gone, and
/// at once: one that waits for as long as the daemon is there, and one
/// that waits the protocol's own time, alike. So does one made on the
/// session before the client has let go of it.
#[tokio::test(flavor = "multi_thread")]
async fn a_call_held_by_a_daemon_that_is_killed_fails_as_its_daemon_gone() {
    let (_dir, socket) = socket();
    let daemon = Dying::on(&socket);
    let client = DaemonClient::connect(&socket).unwrap();
    client.check_version().await.unwrap();
    let starting = tokio::spawn({
        let client = client.clone();
        async move { client.start_setup("couch").await }
    });
    let identifying = tokio::spawn({
        let client = client.clone();
        async move { client.identify_pad("pad", Duration::from_secs(1)).await }
    });
    asked(&socket, 2).await;

    let went = tokio::time::Instant::now();
    drop(daemon);
    for outcome in [starting.await.unwrap(), identifying.await.unwrap()] {
        assert!(
            matches!(
                outcome,
                Err(Error::Gone {
                    service: ctrlassist::Service::Daemon
                })
            ),
            "{outcome:?}"
        );
    }
    assert!(
        went.elapsed() < RPC_TIMEOUT,
        "failed as the daemon was killed"
    );
    // Whatever the client has of the daemon by now, it isn't one that
    // didn't answer.
    let after = client.identify_pad("pad", Duration::from_secs(1)).await;
    assert!(
        matches!(after, Err(Error::Gone { .. } | Error::Unavailable { .. })),
        "{after:?}"
    );
}

/// What the stand-in daemon holds and never answers.
const HELD: &str = "ctrlassist/test/held";

/// zenoh says a session's connection is lost before it ends what was asked
/// on that session, and takes the session's tokens back only after: so
/// a call that ends with no answer can be told from one its daemon let
/// drop, by the connection, and not by the daemon's token. Seen of zenoh
/// 1.10.2 through an API it calls unstable, and promised by nothing.
#[tokio::test(flavor = "multi_thread")]
async fn zenoh_says_a_link_is_lost_before_it_ends_what_was_asked_on_it() {
    use std::sync::atomic::{AtomicBool, Ordering};
    use zenoh::sample::SampleKind;

    let (_dir, socket) = socket();
    let daemon = Dying::on(&socket);
    let asking = session(&socket).await;
    let lost = Arc::new(AtomicBool::new(false));
    let _links = asking
        .info()
        .link_events_listener()
        .callback({
            let lost = Arc::clone(&lost);
            move |event| {
                if event.kind() == SampleKind::Delete {
                    lost.store(true, Ordering::SeqCst);
                }
            }
        })
        .await
        .unwrap();
    let replies = asking
        .get(HELD)
        .timeout(Duration::from_secs(60))
        .await
        .unwrap();
    asked(&socket, 1).await;
    assert!(!lost.load(Ordering::SeqCst), "no link is lost yet");

    drop(daemon);
    assert!(replies.recv_async().await.is_err(), "ended with no answer");
    assert!(
        lost.load(Ordering::SeqCst),
        "what was asked ended before the link was said to be lost"
    );
}
