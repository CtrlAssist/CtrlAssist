//! A spike, to be deleted: which link a client's liveliness token must
//! be declared on for the daemon's other clients to see it. A bare
//! router on a temporary socket stands in for the daemon. What it
//! asserts is what was seen on 2026-12-23, not what is wanted.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use ctrlassist_protocol::bootstrap;
use tempfile::TempDir;
use zenoh::Session;
use zenoh::sample::SampleKind;

const ALL: &str = "ctrlassist/alive/client/**";

fn socket() -> (TempDir, PathBuf) {
    let dir = tempfile::Builder::new()
        .prefix("ca")
        .tempdir_in("/tmp")
        .unwrap();
    let socket = dir.path().join("zenoh.sock");
    (dir, socket)
}

/// Whether the sessions gossip, which this project's turn off.
static GOSSIP: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

fn gossiping(mut config: zenoh::Config) -> zenoh::Config {
    if GOSSIP.load(std::sync::atomic::Ordering::Relaxed) {
        config
            .insert_json5("scouting/gossip/enabled", "true")
            .unwrap();
    }
    config
}

async fn router(socket: &Path) -> Session {
    zenoh::open(gossiping(bootstrap::router_config(socket).unwrap()))
        .await
        .unwrap()
}

/// As a long-running client's own link.
async fn peer(socket: &Path) -> Session {
    zenoh::open(gossiping(
        bootstrap::client_config_resilient(socket).unwrap(),
    ))
    .await
    .unwrap()
}

/// As a command's link, and the tray's second one.
async fn client(socket: &Path) -> Session {
    zenoh::open(gossiping(bootstrap::client_config(socket).unwrap()))
        .await
        .unwrap()
}

/// The tokens a session opened for the question is told of.
async fn asked(socket: &Path) -> Vec<String> {
    let Ok(asking) = zenoh::open(gossiping(bootstrap::client_config(socket).unwrap())).await else {
        return vec!["(no link)".to_string()];
    };
    let replies = asking.liveliness().get(ALL).await.unwrap();
    let mut keys = Vec::new();
    while let Ok(reply) = replies.recv_async().await {
        if let Ok(sample) = reply.result() {
            keys.push(sample.key_expr().to_string());
        }
    }
    let _ = asking.close().await;
    keys.sort();
    keys
}

type Heard = Arc<Mutex<Vec<String>>>;

/// What a subscriber on `session` hears, tokens there before it included.
async fn hearing(session: &Session) -> (Heard, impl Drop + use<>) {
    let heard = Heard::default();
    let into = Arc::clone(&heard);
    let subscriber = session
        .liveliness()
        .declare_subscriber(ALL)
        .history(true)
        .callback(move |sample| {
            let kind = match sample.kind() {
                SampleKind::Put => "+",
                SampleKind::Delete => "-",
            };
            into.lock()
                .unwrap()
                .push(format!("{kind}{}", sample.key_expr()));
        })
        .await
        .unwrap();
    (heard, subscriber)
}

/// Whether `what` comes true within three seconds.
async fn within(what: impl AsyncFn() -> bool) -> bool {
    within_tries(30, what).await
}

async fn within_tries(tries: u32, what: impl AsyncFn() -> bool) -> bool {
    for _ in 0..tries {
        if what().await {
            return true;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    false
}

fn has(heard: &Heard, line: &str) -> bool {
    heard.lock().unwrap().iter().any(|said| said == line)
}

/// Both runs in one test, one after the other: the switch is the
/// process's.
#[tokio::test(flavor = "multi_thread")]
async fn which_link_a_token_reaches_the_others_from() {
    let without = seen().await;
    GOSSIP.store(true, std::sync::atomic::Ordering::Relaxed);
    let with = seen().await;
    let told = |found: &[(&str, bool)]| found.iter().map(|(_, seen)| *seen).collect::<Vec<_>>();
    let expected = vec![
        true, false, true, true, false, true, false, true, true, false, false, true, false,
    ];
    // Gossip changed nothing.
    assert_eq!(
        (told(&without), told(&with)),
        (expected.clone(), expected),
        "without gossip {without:#?}\nwith gossip {with:#?}"
    );
}

async fn seen() -> Vec<(&'static str, bool)> {
    const ON_PEER: &str = "ctrlassist/alive/client/gui/p1/0.5.1";
    const ON_CLIENT: &str = "ctrlassist/alive/client/tray/c1/0.5.1";
    const EARLY: &str = "ctrlassist/alive/client/tui/p3/0.5.1";
    let mut found: Vec<(&'static str, bool)> = Vec::new();

    // A router there first.
    let (_dir, at) = socket();
    let _router = router(&at).await;
    let watcher = peer(&at).await;
    let (heard, _subscriber) = hearing(&watcher).await;

    let declaring = peer(&at).await;
    let _on_peer = declaring.liveliness().declare_token(ON_PEER).await.unwrap();
    found.push((
        "a token on a peer link is told to a session that asks",
        within(async || asked(&at).await.iter().any(|key| key == ON_PEER)).await,
    ));
    found.push((
        "a token on a peer link is heard by a peer's subscriber",
        within(async || has(&heard, &format!("+{ON_PEER}"))).await,
    ));

    let serving = client(&at).await;
    let _on_client = serving.liveliness().declare_token(ON_CLIENT).await.unwrap();
    found.push((
        "a token on a client link is told to a session that asks",
        within(async || asked(&at).await.iter().any(|key| key == ON_CLIENT)).await,
    ));
    found.push((
        "a token on a client link is heard by a peer's subscriber",
        within(async || has(&heard, &format!("+{ON_CLIENT}"))).await,
    ));

    let late = peer(&at).await;
    let (late_heard, _late_subscriber) = hearing(&late).await;
    found.push((
        "a later subscriber hears the peer link's token as history",
        within(async || has(&late_heard, &format!("+{ON_PEER}"))).await,
    ));
    found.push((
        "a later subscriber hears the client link's token as history",
        within(async || has(&late_heard, &format!("+{ON_CLIENT}"))).await,
    ));

    declaring.close().await.unwrap();
    found.push((
        "a peer link closed is heard as its token going",
        within(async || has(&heard, &format!("-{ON_PEER}"))).await,
    ));
    found.push((
        "a peer link closed is no longer told to a session that asks",
        within(async || !asked(&at).await.iter().any(|key| key == ON_PEER)).await,
    ));

    // A token declared before any router.
    let (_dir, at) = socket();
    let early = peer(&at).await;
    let _early = early.liveliness().declare_token(EARLY).await.unwrap();
    let early_watcher = peer(&at).await;
    let (early_heard, _early_subscriber) = hearing(&early_watcher).await;
    let first = router(&at).await;
    found.push((
        "a token declared before the router is told once it is there",
        within(async || asked(&at).await.iter().any(|key| key == EARLY)).await,
    ));
    found.push((
        "a token declared before the router is heard once it is there",
        within(async || has(&early_heard, &format!("+{EARLY}"))).await,
    ));

    // The router gone and back, the token's holder alive throughout.
    first.close().await.unwrap();
    drop(first);
    found.push((
        "the router gone is heard as the token going",
        within(async || has(&early_heard, &format!("-{EARLY}"))).await,
    ));
    let _ = std::fs::remove_file(&at);
    early_heard.lock().unwrap().clear();
    let _second = router(&at).await;
    found.push((
        "the token is told again by a router that came back, within 30 s",
        within_tries(300, async || {
            asked(&at).await.iter().any(|key| key == EARLY)
        })
        .await,
    ));
    found.push((
        "the token is heard again from a router that came back",
        within(async || has(&early_heard, &format!("+{EARLY}"))).await,
    ));

    found
}
