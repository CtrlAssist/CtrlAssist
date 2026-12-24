//! Clients saying they are there, over a stand-in daemon: the list each
//! reads, through a client's coming and going and the daemon's, and the
//! tray's lifetime where more than one tray runs.

use std::collections::BTreeSet;
use std::time::Duration;

use ctrlassist::{
    Announcement, Client, ClientKind, DaemonClient, StateEvent, StateWatcher, StateWatcherConfig,
    TrayClient,
};
use ctrlassist_protocol::VERSION;

use crate::client::{eventually, next_matching, session, socket};
use crate::fake::FakeDaemon;

/// The kinds listed, one for each instance.
fn kinds(client: &DaemonClient) -> Vec<String> {
    client
        .list_clients()
        .into_iter()
        .map(|client| client.kind)
        .collect()
}

/// Each client that announces itself is listed by every client, with its
/// version, one entry for each running instance; one that goes is gone
/// from the list, and all are with the daemon that relayed them. A
/// client says so again, as another instance, to the daemon that comes
/// next.
#[tokio::test(flavor = "multi_thread")]
async fn each_client_that_says_it_is_there_is_listed_by_the_others() {
    let (_dir, socket) = socket();
    let daemon = FakeDaemon::start(&socket, VERSION).await;
    let window = DaemonClient::connect(&socket).unwrap();
    let mut watcher = StateWatcher::new(&window, None, StateWatcherConfig::default());
    assert_eq!(window.list_clients(), Vec::new(), "nobody has said so yet");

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
    let listed = window.list_clients();
    assert!(listed.iter().all(|client| client.version == VERSION));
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
    let before = window.list_clients();
    daemon.stop().await;
    eventually("the list outlived the daemon", async || {
        window.list_clients().is_empty()
    })
    .await;
    let daemon = FakeDaemon::start(&socket, VERSION).await;
    eventually("the next daemon wasn't told", async || {
        kinds(&window) == ["gui"]
    })
    .await;
    assert_ne!(window.list_clients(), before, "a session is one daemon's");
    // One session for each client still there, and none left over from
    // the daemon before: the window, the terminal that stayed, the quiet
    // one.
    eventually("a client has other than its one session", async || {
        daemon.sessions().await == 3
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

    let command = DaemonClient::with_session(session(&socket).await).await;
    assert_eq!(
        command.list_clients(),
        window.list_clients(),
        "with no wait"
    );
    daemon.stop().await;
}

/// The tray a client follows is the one it found. A second tray's
/// coming is nothing to it. The first one's going, with the second
/// still there, is that tray gone and another come, whose version is
/// its own to be asked; and the second's going is the tray gone.
#[tokio::test(flavor = "multi_thread")]
async fn a_tray_that_goes_with_another_there_is_followed_by_that_one() {
    let (_dir, socket) = socket();
    let daemon = FakeDaemon::start(&socket, VERSION).await;
    let client = DaemonClient::connect(&socket).unwrap();
    let tray = TrayClient::with_daemon(&client);
    let mut watcher = StateWatcher::new(&client, Some(&tray), StateWatcherConfig::default());

    // As a tray says so: on its own session, once it serves.
    let serving = async || {
        let serving = session(&socket).await;
        let there = Announcement::declare(&serving, ClientKind::Tray)
            .await
            .unwrap();
        (serving, there)
    };
    let (first, first_there) = serving().await;
    next_matching(&mut watcher, |e| *e == StateEvent::TrayAppeared).await;
    assert!(tray.is_available());
    // The list is the connection's, read at once; the tray's coming is said by
    // the tray's mirror, after it.
    assert_eq!(
        client.list_clients(),
        [Client {
            kind: "tray".into(),
            instance: first.zid().to_string(),
            version: VERSION.into(),
        }]
    );
    let (_second, second_there) = serving().await;
    eventually("the second tray was never listed", async || {
        kinds(&client) == ["tray", "tray"]
    })
    .await;
    // What isn't a client's token, under the clients' own keys, is no
    // client and no tray.
    let _odd = first
        .liveliness()
        .declare_token("ctrlassist/alive/client/tray/NOT-AN-ID/0.0.0")
        .await
        .unwrap();

    // A client that finds the two of them there follows them as one
    // tray, whichever of them answered it.
    let late = DaemonClient::connect(&socket).unwrap();
    let late_tray = TrayClient::with_daemon(&late);
    let mut late_watcher =
        StateWatcher::new(&late, Some(&late_tray), StateWatcherConfig::default());
    next_matching(&mut late_watcher, |e| *e == StateEvent::TrayAppeared).await;

    // The second tray's coming said nothing: no event of a tray's is
    // waiting, the list having had it since.
    let of_a_tray =
        |e: &StateEvent| matches!(e, StateEvent::TrayAppeared | StateEvent::TrayDisappeared);
    let said = tokio::time::timeout(
        Duration::from_millis(100),
        next_matching(&mut watcher, of_a_tray),
    );
    assert!(said.await.is_err(), "a second tray's coming was said");

    // Every event of a tray's from here to the end, in order: each
    // going is said once, and the first, with a tray left, is followed
    // by that one's coming, for the client that found both too.
    drop(first_there);
    for watcher in [&mut watcher, &mut late_watcher] {
        assert_eq!(
            next_matching(watcher, of_a_tray).await,
            StateEvent::TrayDisappeared
        );
        assert_eq!(
            next_matching(watcher, of_a_tray).await,
            StateEvent::TrayAppeared
        );
    }
    assert!(
        tray.is_available() && late_tray.is_available(),
        "the second tray is there"
    );
    assert_eq!(kinds(&client), ["tray"]);
    drop(second_there);
    let mut came_again = 0;
    loop {
        match next_matching(&mut watcher, |_| true).await {
            StateEvent::TrayDisappeared => break,
            StateEvent::TrayAppeared => came_again += 1,
            _ => {}
        }
    }
    assert_eq!(
        came_again, 0,
        "the token that is no tray's was taken for one"
    );
    assert!(!tray.is_available());
    assert_eq!(client.list_clients(), Vec::new());
    daemon.stop().await;
}
