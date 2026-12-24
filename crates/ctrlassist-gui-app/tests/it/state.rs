//! The daemon's state in the window: what a snapshot of the mirror
//! says, and what the window shows of it.

use ctrlassist::{DaemonClient, Hiding, Problem, Profile, Reloaded, TrayClient};
use ctrlassist_daemon::{Daemon, Paths};
use ctrlassist_gui::state::{
    Presence, Snapshot, ask_for_services, health, reload_banner, reload_summary, watch,
};
use ctrlassist_gui::{AppWindow, Errors, Pane, ServiceHealth, Tray};
use ctrlassist_protocol::VERSION;
use slint::ComponentHandle;
use tokio::sync::mpsc;

use crate::support::find_by_accessible_id;

fn app() -> AppWindow {
    i_slint_backend_testing::init_no_event_loop();
    AppWindow::new().expect("the window builds on the testing backend")
}

#[test]
fn health_goes_by_whether_a_service_runs_and_the_release_it_reports() {
    let (unknown, away, up) = (Presence::Unknown, Presence::Away, Presence::Up);
    assert_eq!(health(away, None), ServiceHealth::Offline);
    assert_eq!(health(away, Some(VERSION)), ServiceHealth::Offline);
    // Not known yet whether it runs: neither there nor absent.
    assert_eq!(health(unknown, None), ServiceHealth::Looking);
    assert_eq!(health(unknown, Some(VERSION)), ServiceHealth::Looking);
    // Running, and nothing against it yet.
    assert_eq!(health(up, None), ServiceHealth::Ok);
    assert_eq!(health(up, Some(VERSION)), ServiceHealth::Ok);
    assert_eq!(health(up, Some("99.0.0")), ServiceHealth::Incompatible);
    assert_eq!(
        health(up, Some("not a release")),
        ServiceHealth::Incompatible
    );
}

/// A client that hasn't found out yet reads as neither: only one that
/// knows its service is away reads as away.
#[test]
fn a_presence_is_away_only_once_known() {
    assert_eq!(Presence::read(false, false), Presence::Unknown);
    assert_eq!(Presence::read(true, false), Presence::Away);
    assert_eq!(Presence::read(true, true), Presence::Up);
    // Found between the two reads.
    assert_eq!(Presence::read(false, true), Presence::Up);
    // Loading until found, and then until its state has arrived.
    assert!(Presence::Unknown.is_loading(false));
    assert!(Presence::Up.is_loading(false));
    assert!(!Presence::Up.is_loading(true));
    assert!(!Presence::Away.is_loading(false));
}

/// What the pads and the profiles panes say in place of an empty list.
fn empty_lines(app: &AppWindow) -> [String; 2] {
    let was = app.get_active_pane();
    let lines = [
        (Pane::Pads, "pads-empty"),
        (Pane::Profiles, "profiles-empty"),
    ]
    .map(|(pane, id)| {
        app.set_active_pane(pane);
        find_by_accessible_id(app, id)
            .and_then(|text| text.accessible_label())
            .map(|label| label.to_string())
            .unwrap_or_default()
    });
    app.set_active_pane(was);
    lines
}

#[test]
fn the_window_shows_a_snapshot_and_the_banner_for_another_release() {
    let app = app();
    // As it opens: nothing known yet, of any of the three.
    assert!(!app.get_daemon_available());
    assert!(app.get_daemon_loading());
    assert_eq!(app.get_daemon_health(), ServiceHealth::Looking);
    assert_eq!(app.get_hider_health(), ServiceHealth::Looking);
    assert_eq!(app.get_tray_health(), ServiceHealth::Looking);
    assert!(app.global::<Tray>().get_loading());

    // Still not known: a snapshot says the same.
    Snapshot {
        presence: Presence::Unknown,
        tray_presence: Presence::Unknown,
        ..Snapshot::default()
    }
    .show(&app);
    assert!(!app.get_daemon_available());
    assert!(app.get_daemon_loading());
    assert_eq!(app.get_daemon_health(), ServiceHealth::Looking);
    assert_eq!(app.get_hider_health(), ServiceHealth::Looking);
    assert_eq!(app.get_tray_health(), ServiceHealth::Looking);
    assert!(app.global::<Tray>().get_loading());
    assert_eq!(app.global::<Errors>().get_version().title, "");
    assert_eq!(empty_lines(&app), ["Loading", "Loading"]);

    let loading = Snapshot {
        presence: Presence::Up,
        hydrated: false,
        version: None,
        hiding: None,
        ..Snapshot::default()
    };
    loading.show(&app);
    assert!(app.get_daemon_available());
    assert!(app.get_daemon_loading());
    assert_eq!(app.get_daemon_health(), ServiceHealth::Ok);
    assert_eq!(app.get_hider_health(), ServiceHealth::Offline);
    assert!(
        find_by_accessible_id(&app, "sidebar-reload").is_some(),
        "Reload is there to press"
    );

    let running = Snapshot {
        presence: Presence::Up,
        hydrated: true,
        version: Some(VERSION.to_string()),
        hiding: Some(Hiding::Service),
        ..Snapshot::default()
    };
    running.show(&app);
    assert!(!app.get_daemon_loading());
    assert_eq!(app.get_hider_health(), ServiceHealth::Ok);
    assert_eq!(app.global::<Errors>().get_version().title, "");

    // Pads only grabbed: the hiding service isn't there.
    Snapshot {
        hiding: Some(Hiding::Grab),
        ..running.clone()
    }
    .show(&app);
    assert_eq!(app.get_hider_health(), ServiceHealth::Offline);

    // The daemon just started and still looking for the service: being
    // looked for, not absent.
    Snapshot {
        hiding: Some(Hiding::Looking),
        ..running.clone()
    }
    .show(&app);
    assert_eq!(app.get_hider_health(), ServiceHealth::Looking);

    Snapshot {
        version: Some("99.0.0".to_string()),
        ..running
    }
    .show(&app);
    assert_eq!(app.get_daemon_health(), ServiceHealth::Incompatible);
    let banner = app.global::<Errors>().get_version();
    assert!(banner.message.contains("99.0.0"), "{}", banner.message);
    // Gone again, and the banner with it.
    Snapshot::default().show(&app);
    assert!(!app.get_daemon_loading());
    assert!(!app.global::<Tray>().get_loading());
    assert_eq!(app.get_daemon_health(), ServiceHealth::Offline);
    assert_eq!(app.get_hider_health(), ServiceHealth::Offline);
    assert_eq!(app.get_tray_health(), ServiceHealth::Offline);
    assert_eq!(empty_lines(&app), ["Daemon offline", "Daemon offline"]);
    assert_eq!(app.global::<Errors>().get_version().title, "");
}

#[test]
fn a_reload_is_summed_up_and_its_wrong_profiles_listed() {
    assert_eq!(
        reload_summary(&Reloaded::default()),
        "Nothing changed on disk"
    );
    let reloaded = Reloaded {
        changed: vec!["couch".into(), "den".into()],
        removed: vec!["desk".into()],
        wrong: vec![Profile {
            name: "den".into(),
            toml: String::new(),
            unset: Vec::new(),
            problem: Some(Problem {
                at: "mode".into(),
                message: "needs a primary".into(),
            }),
        }],
        updating: vec!["couch".into()],
    };
    assert_eq!(
        reload_summary(&reloaded),
        "Profiles: 2 read again, 1 gone, 1 running updated"
    );
    assert_eq!(reload_banner(&Reloaded::default()).title, "");
    let banner = reload_banner(&reloaded);
    assert_eq!(banner.message, "den.toml: mode: needs a primary");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_snapshot_reads_a_live_daemon_and_its_going() {
    let dir = tempfile::Builder::new()
        .prefix("ca")
        .tempdir_in("/tmp")
        .unwrap();
    let socket = dir.path().join("zenoh.sock");
    let client = DaemonClient::connect(&socket).await.unwrap();
    // Not known to be away until the client's lookup has answered so.
    let first = Snapshot::read(&client, None);
    assert!(first.presence != Presence::Up);
    tokio::time::timeout(std::time::Duration::from_secs(20), client.presence_known())
        .await
        .expect("the lookup answers for a daemon that isn't there");
    assert_eq!(Snapshot::read(&client, None), Snapshot::default());

    let (input, reports) = Daemon::input_thread().unwrap();
    let paths = Paths {
        socket: socket.clone(),
        state: socket.with_file_name("state"),
        config: socket.with_file_name("config"),
        hider: socket.with_file_name("hider.sock"),
        test_pads: false,
        steam: vec![socket.with_file_name("config.vdf")],
        audio: Err("none in a test".to_string()),
    };
    let daemon = Daemon::start(&paths, input, reports).await.unwrap();
    let mut snapshot = Snapshot::default();
    for _ in 0..500 {
        snapshot = Snapshot::read(&client, None);
        // Until the daemon has looked for the hiding service, it says
        // it is looking.
        if snapshot.hydrated
            && snapshot.version.is_some()
            && snapshot.hiding != Some(Hiding::Looking)
        {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
    assert_eq!(
        snapshot,
        Snapshot {
            audio: Some(ctrlassist::Audio::Off {
                reason: "none in a test".to_string(),
            }),
            presence: Presence::Up,
            hydrated: true,
            version: Some(VERSION.to_string()),
            // No hiding service at that socket: pads would be grabbed.
            hiding: Some(Hiding::Grab),
            hider: None,
            config: socket.with_file_name("config").display().to_string(),
            // Granted or not is the machine's to say.
            realtime: snapshot.realtime,
            tray_presence: Presence::Away,
            tray: None,
            tray_config: String::new(),
            notifications: None,
            // Whatever pads this machine has are its own.
            pads: snapshot.pads.clone(),
            setups: Vec::new(),
            // The default profile, which a daemon always keeps.
            profiles: snapshot.profiles.clone(),
            identities: snapshot.identities.clone(),
            // Asked for by the loop that follows the daemon, not read.
            fields: Vec::new(),
        }
    );
    assert_eq!(snapshot.daemon_health(), ServiceHealth::Ok);

    daemon.stop().await;
    for _ in 0..500 {
        snapshot = Snapshot::read(&client, None);
        if !snapshot.presence.is_up() {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
    assert_eq!(snapshot.daemon_health(), ServiceHealth::Offline);
    assert_eq!(snapshot.hiding, None);
}

/// How long a case waits for the clients to converge.
const CONVERGE: std::time::Duration = std::time::Duration::from_secs(20);

/// A daemon at `socket` that takes no pads of this machine's for its own.
async fn start_daemon(socket: &std::path::Path) -> Daemon {
    let (input, reports) = Daemon::input_thread().expect("an input thread starts");
    let paths = Paths {
        socket: socket.to_path_buf(),
        state: socket.with_file_name("state"),
        config: socket.with_file_name("config"),
        hider: socket.with_file_name("hider.sock"),
        test_pads: false,
        steam: vec![socket.with_file_name("config.vdf")],
        audio: Err("none in a test".to_string()),
    };
    Daemon::start(&paths, input, reports)
        .await
        .expect("a daemon starts on a socket of its own")
}

/// The snapshots a window's loop would show, over fresh clients at
/// `socket` set up as the window sets its own up.
async fn watched(socket: &std::path::Path) -> mpsc::UnboundedReceiver<Snapshot> {
    let daemon = DaemonClient::connect(socket)
        .await
        .expect("a client needs no daemon to connect");
    let tray = TrayClient::beside(&daemon)
        .await
        .expect("a tray client shares the daemon client's session");
    let (shown, snapshots) = mpsc::unbounded_channel();
    tokio::spawn(watch(daemon, Some(tray), move |snapshot| {
        // Nobody is reading once the case has ended.
        let _ = shown.send(snapshot);
    }));
    snapshots
}

/// A window opened beside a running daemon and tray never shows either
/// as away: its clients read neither until their links are up and the
/// services' keys subscribed, and until then each is being looked for.
#[tokio::test(flavor = "multi_thread")]
async fn a_window_opened_beside_a_running_daemon_and_tray_shows_neither_as_away() {
    let dir = tempfile::Builder::new()
        .prefix("ca")
        .tempdir_in("/tmp")
        .unwrap();
    let socket = dir.path().join("zenoh.sock");
    let _daemon = start_daemon(&socket).await;
    // As a tray declares that it is there: on a link in client mode,
    // which the daemon relays to its other clients.
    let serving = zenoh::open(ctrlassist_protocol::bootstrap::client_config(&socket).unwrap())
        .await
        .unwrap();
    let _token = serving
        .liveliness()
        .declare_token(
            ctrlassist_protocol::keys::client_alive("tray", &serving.zid().to_string(), VERSION)
                .unwrap(),
        )
        .await
        .unwrap();
    // Declared is sent, not yet the daemon's to relay: up, for a window,
    // is from when a lookup through the daemon finds it.
    let looking = zenoh::open(ctrlassist_protocol::bootstrap::client_config(&socket).unwrap())
        .await
        .unwrap();
    tokio::time::timeout(CONVERGE, async {
        loop {
            let mut found = false;
            if let Ok(replies) = looking
                .liveliness()
                .get(ctrlassist_protocol::keys::client_alive_of("tray"))
                .await
            {
                while let Ok(reply) = replies.recv_async().await {
                    found |= reply.result().is_ok();
                }
            }
            if found {
                return;
            }
            tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        }
    })
    .await
    .expect("the tray's token reaches the daemon");
    // Each window's clients dial a link of their own, so each run races
    // the first snapshots against the services being found anew.
    for _ in 0..10 {
        let mut snapshots = watched(&socket).await;
        tokio::time::timeout(CONVERGE, async {
            loop {
                let snapshot = snapshots.recv().await.expect("the loop is running");
                assert!(snapshot.presence != Presence::Away, "{snapshot:?}");
                assert!(snapshot.tray_presence != Presence::Away, "{snapshot:?}");
                assert!(snapshot.daemon_health() != ServiceHealth::Offline);
                assert!(
                    snapshot.hider_health() != ServiceHealth::Offline || snapshot.presence.is_up()
                );
                assert!(snapshot.tray_health() != ServiceHealth::Offline);
                if snapshot.presence.is_up() && snapshot.tray_presence.is_up() {
                    return;
                }
            }
        })
        .await
        .expect("the window never found the daemon and the tray");
    }
}

/// With no daemon, the window shows the daemon and the tray as being
/// looked for until each client's lookup has answered that it isn't
/// there, and as away from then. No event comes with those answers: the
/// loop reads again for them.
#[tokio::test(flavor = "multi_thread")]
async fn a_window_opened_with_no_daemon_shows_it_away_once_the_lookups_have_answered() {
    let dir = tempfile::Builder::new()
        .prefix("ca")
        .tempdir_in("/tmp")
        .unwrap();
    let socket = dir.path().join("zenoh.sock");
    let mut snapshots = watched(&socket).await;
    let last = tokio::time::timeout(CONVERGE, async {
        loop {
            let snapshot = snapshots.recv().await.expect("the loop is running");
            assert!(!snapshot.presence.is_up() && !snapshot.tray_presence.is_up());
            if snapshot.presence == Presence::Away && snapshot.tray_presence == Presence::Away {
                return snapshot;
            }
        }
    })
    .await
    .expect("the window never showed the daemon and the tray as away");
    assert_eq!(last, Snapshot::default());
}

/// Opened on a socket that isn't the user's own, with no daemon and no
/// tray there, the window asks no bus for either: the bus starts them on
/// the user's own socket and nowhere else. With no client for a tray it
/// asks for the daemon alone.
#[tokio::test(flavor = "multi_thread")]
async fn on_a_socket_not_the_users_own_the_window_asks_no_bus_for_a_daemon_or_a_tray() {
    let dir = tempfile::Builder::new()
        .prefix("ca")
        .tempdir_in("/tmp")
        .unwrap();
    let socket = dir.path().join("zenoh.sock");
    let daemon = DaemonClient::connect(&socket).await.unwrap();
    let tray = TrayClient::beside(&daemon).await.unwrap();
    assert_eq!(
        ask_for_services(daemon.clone(), Some(tray), socket.clone()).await,
        (false, false)
    );
    assert_eq!(ask_for_services(daemon, None, socket).await, (false, false));
}
