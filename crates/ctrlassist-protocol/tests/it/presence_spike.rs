//! A spike, to be deleted: which link a client's liveliness token must
//! be declared on for the daemon's other clients to see it. A bare
//! router on a temporary socket stands in for the daemon. What it
//! asserts is what was seen on 2026-12-23, not what is wanted.
//!
//! Each run has five seconds, and is given up on past them: what
//! arrives over a Unix socket arrives in milliseconds, so what hasn't
//! in a third of a second is taken as not coming.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use ctrlassist_protocol::bootstrap;
use tempfile::TempDir;
use zenoh::Session;
use zenoh::sample::SampleKind;

const ALL: &str = "ctrlassist/alive/client/**";
const ON_OWN: &str = "ctrlassist/alive/client/gui/p1/0.5.1";
const ON_CLIENT: &str = "ctrlassist/alive/client/tray/c1/0.5.1";
const EARLY: &str = "ctrlassist/alive/client/tui/p3/0.5.1";

/// How the sessions of a run are made.
#[derive(Clone, Copy)]
struct Run {
    /// Whether they gossip, which this project's don't.
    gossip: bool,
    /// Whether a long-running client's own link is in client mode,
    /// still dialing in the background, where this project's is a
    /// peer's.
    own_as_client: bool,
}

fn socket() -> (TempDir, PathBuf) {
    let dir = tempfile::Builder::new()
        .prefix("ca")
        .tempdir_in("/tmp")
        .unwrap();
    let socket = dir.path().join("zenoh.sock");
    (dir, socket)
}

impl Run {
    fn gossiping(self, mut config: zenoh::Config) -> zenoh::Config {
        if self.gossip {
            config
                .insert_json5("scouting/gossip/enabled", "true")
                .unwrap();
        }
        config
    }

    async fn router(self, socket: &Path) -> Session {
        zenoh::open(self.gossiping(bootstrap::router_config(socket).unwrap()))
            .await
            .unwrap()
    }

    /// As a long-running client's own link; none if it didn't open in a
    /// second.
    async fn own(self, socket: &Path) -> Option<Session> {
        // As a client's own link was until this plan: a peer that only
        // connects, dialing in the background.
        let mut config = bootstrap::client_config(socket).unwrap();
        for (key, value) in [
            ("mode", "\"peer\""),
            ("listen/endpoints", "[]"),
            ("connect/exit_on_failure", "false"),
            ("connect/timeout_ms", "-1"),
            ("open/return_conditions/connect_scouted", "false"),
        ] {
            config.insert_json5(key, value).unwrap();
        }
        let mut config = self.gossiping(config);
        if self.own_as_client {
            config.insert_json5("mode", "\"client\"").unwrap();
        }
        tokio::time::timeout(Duration::from_secs(1), zenoh::open(config))
            .await
            .ok()
            .map(Result::unwrap)
    }

    /// As a command's link, and the tray's second one.
    async fn client(self, socket: &Path) -> Session {
        zenoh::open(self.gossiping(bootstrap::client_config(socket).unwrap()))
            .await
            .unwrap()
    }

    /// The tokens a session opened for the question is told of.
    async fn asked(self, socket: &Path) -> Vec<String> {
        let asking = self.client(socket).await;
        let replies = asking.liveliness().get(ALL).await.unwrap();
        let mut keys = Vec::new();
        while let Ok(reply) = replies.recv_async().await {
            if let Ok(sample) = reply.result() {
                keys.push(sample.key_expr().to_string());
            }
        }
        // Left open: nothing here waits on a session closing.
        std::mem::forget(asking);
        keys
    }
}

type Heard = Arc<Mutex<Vec<String>>>;

/// What a subscriber on `session` hears, tokens there before it included.
async fn hearing(session: &Session) -> Heard {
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
    std::mem::forget(subscriber);
    heard
}

fn has(heard: &Heard, line: &str) -> bool {
    heard.lock().unwrap().iter().any(|said| said == line)
}

/// Long enough for anything that is coming over a Unix socket.
async fn settle() {
    tokio::time::sleep(Duration::from_millis(300)).await;
}

type Found = Vec<(&'static str, bool)>;

/// The steps begun, for a run that doesn't finish to be asked where it
/// stopped.
static BEGUN: Mutex<Vec<(bool, bool, &'static str)>> = Mutex::new(Vec::new());

fn begin(run: Run, step: &'static str) {
    BEGUN
        .lock()
        .unwrap()
        .push((run.gossip, run.own_as_client, step));
}

/// A router there first.
async fn router_first(run: Run) -> Found {
    let mut found = Found::new();
    let (dir, at) = socket();
    std::mem::forget(dir);
    std::mem::forget(run.router(&at).await);
    begin(run, "first: opening the watcher");
    let watcher = run.own(&at).await.expect("opens with a router there");
    begin(run, "first: subscribing");
    let heard = hearing(&watcher).await;
    begin(run, "first: opening the declarer");
    let declaring = run.own(&at).await.expect("opens with a router there");
    begin(run, "first: declaring on the own link");
    let on_own = declaring.liveliness().declare_token(ON_OWN).await.unwrap();
    begin(run, "first: the second link and its token");
    let serving = run.client(&at).await;
    std::mem::forget(serving.liveliness().declare_token(ON_CLIENT).await.unwrap());
    settle().await;
    begin(run, "first: asking");
    let told = run.asked(&at).await;
    begin(run, "first: the later subscriber");
    found.push((
        "a token on a client's own link is told to a session that asks",
        told.iter().any(|key| key == ON_OWN),
    ));
    found.push((
        "a token on a client's own link is heard by another's subscriber",
        has(&heard, &format!("+{ON_OWN}")),
    ));
    found.push((
        "a token on a second, client link is told to a session that asks",
        told.iter().any(|key| key == ON_CLIENT),
    ));
    found.push((
        "a token on a second, client link is heard by another's subscriber",
        has(&heard, &format!("+{ON_CLIENT}")),
    ));

    let late = run.own(&at).await.expect("opens with a router there");
    let late_heard = hearing(&late).await;
    settle().await;
    found.push((
        "a later subscriber hears the own link's token as history",
        has(&late_heard, &format!("+{ON_OWN}")),
    ));
    found.push((
        "a later subscriber hears the client link's token as history",
        has(&late_heard, &format!("+{ON_CLIENT}")),
    ));

    begin(run, "first: withdrawing");
    drop(on_own);
    settle().await;
    found.push((
        "the own link's token withdrawn is heard as going",
        has(&heard, &format!("-{ON_OWN}")),
    ));
    begin(run, "first: asking again");
    found.push((
        "the own link's token withdrawn is no longer told",
        !run.asked(&at).await.iter().any(|key| key == ON_OWN),
    ));
    begin(run, "first: done");
    for session in [watcher, declaring, serving, late] {
        std::mem::forget(session);
    }
    found
}

/// A client there before any router.
async fn client_first(run: Run) -> Found {
    let mut found = Found::new();
    let (dir, at) = socket();
    std::mem::forget(dir);
    begin(run, "second: opening with no router");
    let early = run.own(&at).await;
    found.push(("a client's own link opens with no router", early.is_some()));
    let Some(early) = early else {
        return found;
    };
    begin(run, "second: declaring with no router");
    std::mem::forget(early.liveliness().declare_token(EARLY).await.unwrap());
    begin(run, "second: opening a watcher with no router");
    let watcher = run.own(&at).await.expect("opened once already");
    begin(run, "second: subscribing with no router");
    let heard = hearing(&watcher).await;
    begin(run, "second: starting the router");
    std::mem::forget(run.router(&at).await);
    begin(run, "second: waiting two seconds");
    // A link that was dialing when the router came redials on its own
    // schedule, so this one is given longer.
    tokio::time::sleep(Duration::from_secs(2)).await;
    begin(run, "second: asking");
    found.push((
        "a token declared before the router is told, two seconds after it comes",
        run.asked(&at).await.iter().any(|key| key == EARLY),
    ));
    found.push((
        "a token declared before the router is heard, two seconds after it comes",
        has(&heard, &format!("+{EARLY}")),
    ));
    begin(run, "second: done");
    for session in [early, watcher] {
        std::mem::forget(session);
    }
    found
}

/// What `run` shows within five seconds, each half on a thread of its
/// own, left behind: nothing here waits for zenoh to shut down, and a
/// half that never says is said to have hung, with the step it was at.
fn seen(run: Run) -> Vec<String> {
    let (said, hears) = std::sync::mpsc::channel();
    for half in 0..2 {
        let said = said.clone();
        std::thread::spawn(move || {
            let runtime = tokio::runtime::Builder::new_multi_thread()
                .enable_all()
                .build()
                .unwrap();
            let found = runtime.block_on(async {
                if half == 0 {
                    router_first(run).await
                } else {
                    client_first(run).await
                }
            });
            let _ = said.send((half, found));
            std::mem::forget(runtime);
        });
    }
    let until = std::time::Instant::now() + Duration::from_secs(5);
    let mut halves: [Option<Found>; 2] = [None, None];
    while halves.iter().any(Option::is_none) {
        let left = until.saturating_duration_since(std::time::Instant::now());
        let Ok((half, found)) = hears.recv_timeout(left) else {
            break;
        };
        halves[half] = Some(found);
    }
    let mut lines = Vec::new();
    for (half, found) in halves.into_iter().enumerate() {
        match found {
            Some(found) => lines.extend(
                found
                    .iter()
                    .map(|(what, seen)| format!("{}: {what}", if *seen { "yes" } else { "NO" })),
            ),
            None => {
                let prefix = if half == 0 { "first: " } else { "second: " };
                let at = BEGUN
                    .lock()
                    .unwrap()
                    .iter()
                    .rev()
                    .find(|(gossip, as_client, step)| {
                        (*gossip, *as_client) == (run.gossip, run.own_as_client)
                            && step.starts_with(prefix)
                    })
                    .map_or("nothing", |(_, _, step)| *step);
                lines.push(format!("HUNG at {at}"));
            }
        }
    }
    lines
}

/// What a run says of a router there first, `own` being whether a
/// token on a client's own link is heard.
fn router_first_says(own: bool) -> Vec<String> {
    let said = |seen: bool, what: &str| format!("{}: {what}", if seen { "yes" } else { "NO" });
    vec![
        said(
            true,
            "a token on a client's own link is told to a session that asks",
        ),
        said(
            own,
            "a token on a client's own link is heard by another's subscriber",
        ),
        said(
            true,
            "a token on a second, client link is told to a session that asks",
        ),
        said(
            true,
            "a token on a second, client link is heard by another's subscriber",
        ),
        said(
            own,
            "a later subscriber hears the own link's token as history",
        ),
        said(
            true,
            "a later subscriber hears the client link's token as history",
        ),
        said(own, "the own link's token withdrawn is heard as going"),
        said(true, "the own link's token withdrawn is no longer told"),
    ]
}

/// What a peer's own link says of a client there before any router.
fn a_peer_first_says() -> Vec<String> {
    [
        "yes: a client's own link opens with no router",
        "yes: a token declared before the router is told, two seconds after it comes",
        "NO: a token declared before the router is heard, two seconds after it comes",
    ]
    .map(str::to_string)
    .to_vec()
}

#[test]
fn a_peer_s_token_is_told_and_not_heard() {
    let run = Run {
        gossip: false,
        own_as_client: false,
    };
    assert_eq!(
        seen(run),
        [router_first_says(false), a_peer_first_says()].concat()
    );
}

#[test]
fn gossip_changes_nothing() {
    let run = Run {
        gossip: true,
        own_as_client: false,
    };
    assert_eq!(
        seen(run),
        [router_first_says(false), a_peer_first_says()].concat()
    );
}

/// One link does both where a router is there first, and can't be
/// opened where none is: the open never returns, nor lets a time limit
/// on it run.
#[test]
fn a_client_s_own_link_in_client_mode_is_heard_and_needs_the_router_first() {
    let run = Run {
        gossip: false,
        own_as_client: true,
    };
    let mut says = router_first_says(true);
    says.push("HUNG at second: opening with no router".to_string());
    assert_eq!(seen(run), says);
}
