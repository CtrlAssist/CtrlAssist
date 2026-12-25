//! The daemon's state in the window: what a snapshot of the mirror
//! says, and what the window shows of it.

use ctrlassist::{DaemonClient, Hiding, Problem, Profile, ReloadReport, TrayClient};
use ctrlassist_daemon::{Daemon, Paths};
use ctrlassist_gui::state::{
    Presence, Snapshot, ask_for_services, health, reload_banner, reload_summary, watch,
};
use ctrlassist_gui::{AppWindow, Errors, Pane, ServiceHealth, Tray};
use ctrlassist_protocol::VERSION;
use slint::ComponentHandle;
use tokio::sync::mpsc;

use crate::support::find_by_accessible_id;

/// What a client holds of a daemon that has said everything, and hides
/// pads by `hiding`.
fn hiding_by(hiding: Hiding) -> ctrlassist::Snapshot {
    ctrlassist::Snapshot {
        hydrated: true,
        daemon: Some(ctrlassist::DaemonState {
            version: VERSION.to_string(),
            realtime: false,
            hiding,
            config: String::new(),
            hider_version: None,
            hider_socket: String::new(),
            audio: ctrlassist::Audio::Idle,
        }),
        ..ctrlassist::Snapshot::default()
    }
}

fn app() -> AppWindow {
    i_slint_backend_testing::init_no_event_loop();
    AppWindow::new().expect("the window builds on the testing backend")
}

#[test]
fn health_goes_by_whether_a_service_runs_and_the_version_it_reports() {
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
        health(up, Some("not a version")),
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
fn the_window_shows_a_snapshot_and_the_banner_for_another_version() {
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
        version: None,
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
        version: Some(VERSION.to_string()),
        daemon: hiding_by(Hiding::Service),
        ..Snapshot::default()
    };
    running.show(&app);
    assert!(!app.get_daemon_loading());
    assert_eq!(app.get_hider_health(), ServiceHealth::Ok);
    assert_eq!(app.global::<Errors>().get_version().title, "");

    // Pads only grabbed: the hiding service isn't there.
    Snapshot {
        daemon: hiding_by(Hiding::Grab),
        ..running.clone()
    }
    .show(&app);
    assert_eq!(app.get_hider_health(), ServiceHealth::Offline);

    // The daemon just started and still looking for the service: being
    // looked for, not absent.
    Snapshot {
        daemon: hiding_by(Hiding::Looking),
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
        reload_summary(&ReloadReport::default()),
        "Nothing changed on disk"
    );
    let reloaded = ReloadReport {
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
    assert_eq!(reload_banner(&ReloadReport::default()).title, "");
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
    let client = DaemonClient::connect(&socket).unwrap();
    let tray = TrayClient::with_daemon(&client);
    // Not known to be away until the client's connection has found nobody.
    let first = Snapshot::read(&client, &tray);
    assert!(first.presence != Presence::Up);
    tokio::time::timeout(std::time::Duration::from_secs(20), async {
        client.wait_presence_known().await;
        tray.wait_presence_known().await;
    })
    .await
    .expect("nobody on the socket is no daemon, and no tray");
    assert_eq!(Snapshot::read(&client, &tray), Snapshot::default());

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
        snapshot = Snapshot::read(&client, &tray);
        // Until the daemon has looked for the hiding service, it says
        // it is looking.
        if snapshot.daemon.hydrated
            && snapshot.version.is_some()
            && snapshot.hiding() != Some(Hiding::Looking)
        {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
    assert_eq!(
        snapshot,
        Snapshot {
            presence: Presence::Up,
            version: Some(VERSION.to_string()),
            // What the client holds of the daemon, looked at below.
            daemon: snapshot.daemon.clone(),
            tray_presence: Presence::Away,
            tray: None,
            tray_config: String::new(),
            notifications: None,
        }
    );
    assert_eq!(snapshot.daemon, client.snapshot());
    assert!(snapshot.daemon.hydrated);
    // No hiding service at that socket: pads would be grabbed.
    assert_eq!(snapshot.hiding(), Some(Hiding::Grab));
    assert_eq!(snapshot.hider(), None);
    // The socket this daemon was started with, as it says it.
    assert_eq!(
        snapshot.hider_socket(),
        socket.with_file_name("hider.sock").display().to_string()
    );
    assert_eq!(
        snapshot.config(),
        socket.with_file_name("config").display().to_string()
    );
    assert_eq!(
        snapshot.audio(),
        Some(&ctrlassist::Audio::Off {
            reason: "none in a test".to_string(),
        })
    );
    assert!(snapshot.daemon.setups.is_empty());
    // The default profile, which a daemon always keeps.
    assert!(!snapshot.daemon.profiles.is_empty());
    // A preset's fields, which the client asked the daemon for itself.
    assert_eq!(
        snapshot.daemon.preset_form.fields(),
        ctrlassist_protocol::form::fields()
    );
    assert_eq!(snapshot.daemon_health(), ServiceHealth::Ok);

    daemon.stop().await;
    for _ in 0..500 {
        snapshot = Snapshot::read(&client, &tray);
        if !snapshot.presence.is_up() {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
    assert_eq!(snapshot.daemon_health(), ServiceHealth::Offline);
    assert_eq!(snapshot.hiding(), None);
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
    let daemon = DaemonClient::connect(socket).expect("a client needs no daemon to connect");
    let tray = TrayClient::with_daemon(&daemon);
    let (shown, snapshots) = mpsc::unbounded_channel();
    tokio::spawn(watch(daemon, tray, move |snapshot| {
        // Nobody is reading once the case has ended.
        let _ = shown.send(snapshot);
    }));
    snapshots
}

/// A window opened beside a running daemon and tray never shows either
/// as away: its clients read neither until their connection has a session
/// and the services' keys subscribed, and until then each is being looked
/// for.
#[tokio::test(flavor = "multi_thread")]
async fn a_window_opened_beside_a_running_daemon_and_tray_shows_neither_as_away() {
    let dir = tempfile::Builder::new()
        .prefix("ca")
        .tempdir_in("/tmp")
        .unwrap();
    let socket = dir.path().join("zenoh.sock");
    let _daemon = start_daemon(&socket).await;
    // As a tray says that it is there: on a session of its own, in
    // client mode, which the daemon relays to its other clients.
    let serving = zenoh::open(ctrlassist_protocol::bootstrap::client_config(&socket).unwrap())
        .await
        .unwrap();
    let _there = ctrlassist::Announcement::declare(&serving, ctrlassist::ClientKind::Tray)
        .await
        .unwrap();
    // Declared is sent, not yet the daemon's to relay: up, for a window,
    // is from when the daemon holds it.
    let looking = DaemonClient::connect(&socket).unwrap();
    tokio::time::timeout(CONVERGE, async {
        while looking.list_clients().is_empty() {
            tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        }
    })
    .await
    .expect("the tray's token reaches the daemon");
    // Each window's clients have a connection of their own, so each run races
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
/// looked for until the clients' connection has found nobody on the socket,
/// and as away from then. No event comes with those answers: the
/// loop reads again for them.
#[tokio::test(flavor = "multi_thread")]
async fn a_window_opened_with_no_daemon_shows_it_away_once_nobody_is_found() {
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
    let daemon = DaemonClient::connect(&socket).unwrap();
    let tray = TrayClient::with_daemon(&daemon);
    assert_eq!(ask_for_services(daemon, tray, socket).await, (false, false));
}
