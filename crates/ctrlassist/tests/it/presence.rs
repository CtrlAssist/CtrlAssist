//! Clients saying they are there, over a stand-in daemon: the list each
//! reads, through a client's coming and going and the daemon's, and the
//! tray's lifetime where more than one tray runs.

use std::collections::BTreeSet;

use ctrlassist::{
    Announcement, Client, ClientKind, DaemonClient, StateEvent, StateWatcher, StateWatcherConfig,
    TrayClient,
};
use ctrlassist_protocol::{VERSION, bootstrap};

use crate::client::{eventually, next_matching, socket};
use crate::fake::FakeDaemon;

/// The kinds listed, one for each instance.
fn kinds(client: &DaemonClient) -> Vec<String> {
    client
        .clients()
        .into_iter()
        .map(|client| client.kind)
        .collect()
}

/// Each client that announces itself is listed by every client, with its
/// release, one entry for each running instance; one that goes is gone
/// from the list, and all are with the daemon that relayed them. A
/// client says so again, as another instance, to the daemon that comes
/// next.
#[tokio::test(flavor = "multi_thread")]
async fn each_client_that_says_it_is_there_is_listed_by_the_others() {
    let (_dir, socket) = socket();
    let daemon = FakeDaemon::start(&socket, VERSION).await;
    let window = DaemonClient::connect(&socket).unwrap();
    let mut watcher = StateWatcher::new(&window, None, StateWatcherConfig::default());
    assert_eq!(window.clients(), Vec::new(), "nobody has said so yet");

    let _window_there = window.announce(ClientKind::Gui);
    let terminals = [
        DaemonClient::connect(&socket).unwrap(),
        DaemonClient::connect(&socket).unwrap(),
    ];
    let mut there: Vec<Announcement> = terminals
        .iter()
        .map(|terminal| terminal.announce(ClientKind::Tui))
        .collect();
    // A client that doesn't say so is on the socket and in no list.
    let quiet = DaemonClient::connect(&socket).unwrap();
    for reader in [&window, &terminals[0], &quiet] {
        eventually("a client was never listed", async || {
            kinds(reader) == ["gui", "tui", "tui"]
        })
        .await;
    }
    next_matching(&mut watcher, |e| *e == StateEvent::ClientsChanged).await;
    let listed = window.clients();
    assert!(listed.iter().all(|client| client.release == VERSION));
    let instances: BTreeSet<&str> = listed.iter().map(|c| c.instance.as_str()).collect();
    assert_eq!(instances.len(), 3, "each is an instance of its own");

    // One terminal's saying so ends, and then that client itself.
    drop(there.pop());
    eventually(
        "a client that stopped saying so stayed listed",
        async || kinds(&window) == ["gui", "tui"],
    )
    .await;
    let [first, _stayed] = terminals;
    drop(there);
    drop(first);
    eventually("a client that went stayed listed", async || {
        kinds(&window) == ["gui"]
    })
    .await;

    // The daemon goes, and with it the list; the next daemon is told
    // again, by another instance's name.
    let before = window.clients();
    daemon.stop().await;
    eventually("the list outlived the daemon", async || {
        window.clients().is_empty()
    })
    .await;
    let daemon = FakeDaemon::start(&socket, VERSION).await;
    eventually("the next daemon wasn't told", async || {
        kinds(&window) == ["gui"]
    })
    .await;
    assert_ne!(window.clients(), before, "a session is one daemon's");
    // One link for each client still there, and none left over from the
    // daemon before: the window, the terminal that stayed, the quiet one.
    eventually("a client has other than its one link", async || {
        daemon.links().await == 3
    })
    .await;
    daemon.stop().await;
}

/// A command's client, over a session it opened itself, reads the list
/// whole at once: every client the daemon held as the session was given.
#[tokio::test(flavor = "multi_thread")]
async fn a_command_reads_the_whole_list_at_once() {
    let (_dir, socket) = socket();
    let daemon = FakeDaemon::start(&socket, VERSION).await;
    let window = DaemonClient::connect(&socket).unwrap();
    let _there = window.announce(ClientKind::Gui);
    // Heard by another client, and so the daemon's to tell: the window
    // hears its own token before the daemon has it.
    let other = DaemonClient::connect(&socket).unwrap();
    eventually("the window was never listed", async || {
        kinds(&other) == ["gui"]
    })
    .await;

    let session = zenoh::open(bootstrap::client_config(&socket).unwrap())
        .await
        .unwrap();
    let command = DaemonClient::with_session(session).await;
    assert_eq!(command.clients(), window.clients(), "with no wait");
    daemon.stop().await;
}

/// The tray is there while any tray says so: a second tray's coming and
/// the first one's going are neither its coming nor its going.
#[tokio::test(flavor = "multi_thread")]
async fn the_tray_is_there_while_any_tray_is() {
    let (_dir, socket) = socket();
    let daemon = FakeDaemon::start(&socket, VERSION).await;
    let client = DaemonClient::connect(&socket).unwrap();
    let tray = TrayClient::beside(&client);
    let mut watcher = StateWatcher::new(&client, Some(&tray), StateWatcherConfig::default());

    // As a tray says so: on its own session, once it serves.
    let serving = async || {
        let session = zenoh::open(bootstrap::client_config(&socket).unwrap())
            .await
            .unwrap();
        let there = Announcement::on(&session, ClientKind::Tray).await.unwrap();
        (session, there)
    };
    let (first, first_there) = serving().await;
    next_matching(&mut watcher, |e| *e == StateEvent::TrayAppeared).await;
    assert!(tray.is_available());
    // The list is the link's, read at once; the tray's coming is said by
    // the tray's mirror, after it.
    assert_eq!(
        client.clients(),
        [Client {
            kind: "tray".into(),
            instance: first.zid().to_string(),
            release: VERSION.into(),
        }]
    );
    let (_second, second_there) = serving().await;
    eventually("the second tray was never listed", async || {
        kinds(&client) == ["tray", "tray"]
    })
    .await;
    drop(first_there);
    eventually("the first tray stayed listed", async || {
        kinds(&client) == ["tray"]
    })
    .await;
    assert!(tray.is_available(), "one tray is still there");
    // What isn't a client's token, under the clients' own keys, is none.
    let _odd = first
        .liveliness()
        .declare_token("ctrlassist/alive/client/tray/NOT-AN-ID/0.0.0")
        .await
        .unwrap();

    drop(second_there);
    // Every event up to the tray's going: it went once, and only now.
    let mut went = 0;
    loop {
        match next_matching(&mut watcher, |_| true).await {
            StateEvent::TrayDisappeared => break,
            StateEvent::TrayAppeared => went += 1,
            _ => {}
        }
    }
    assert_eq!(went, 0, "the tray came again without having gone");
    assert!(!tray.is_available());
    eventually("a tray that went stayed listed", async || {
        client.clients().is_empty()
    })
    .await;
    daemon.stop().await;
}
