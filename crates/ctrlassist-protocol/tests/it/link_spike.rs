//! A spike, to be deleted: a client's one link in client mode. How it
//! waits for a router that isn't there yet, and what it does when the
//! router goes and comes back. A bare router on a temporary socket
//! stands in for the daemon. What it asserts is what was seen on
//! 2026-12-24, not what is wanted.
//!
//! Each test has five seconds and says what it had seen by then. How
//! long things took is written to the file `SPIKE_NOTES` names, if set.

use std::future::Future;
use std::io::Write;
use std::mem::MaybeUninit;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use ctrlassist_protocol::bootstrap;
use rustix::fs::inotify;
use zenoh::Session;
use zenoh::sample::SampleKind;

const DAEMON: &str = "ctrlassist/alive/daemon";
const CLIENT: &str = "ctrlassist/alive/client/gui/c1/0.5.1";
const ALL: &str = "ctrlassist/alive/**";

type Lines = Arc<Mutex<Vec<String>>>;

fn say(lines: &Lines, what: &str, seen: bool) {
    lines
        .lock()
        .unwrap()
        .push(format!("{}: {what}", if seen { "yes" } else { "NO" }));
}

fn note(what: &str, took: Duration) {
    let Some(path) = std::env::var_os("SPIKE_NOTES") else {
        return;
    };
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .unwrap();
    writeln!(file, "{what}: {} ms", took.as_millis()).unwrap();
}

/// What `body` had said after five seconds at most, on a thread left
/// behind: nothing here waits for zenoh to shut down.
fn within_five<F, Fut>(body: F) -> Vec<String>
where
    F: FnOnce(Lines) -> Fut + Send + 'static,
    Fut: Future<Output = ()>,
{
    let lines = Lines::default();
    let (done, finished) = std::sync::mpsc::channel();
    let theirs = Arc::clone(&lines);
    std::thread::spawn(move || {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .unwrap();
        runtime.block_on(body(theirs));
        let _ = done.send(());
        std::mem::forget(runtime);
    });
    if finished.recv_timeout(Duration::from_secs(5)).is_err() {
        lines.lock().unwrap().push("UNFINISHED".to_string());
    }
    let said = lines.lock().unwrap().clone();
    drop(lines);
    said
}

fn socket() -> PathBuf {
    let dir = tempfile::Builder::new()
        .prefix("ca")
        .tempdir_in("/tmp")
        .unwrap();
    let socket = dir.path().join("zenoh.sock");
    std::mem::forget(dir);
    socket
}

async fn router(socket: &Path) -> zenoh::Result<Session> {
    zenoh::open(bootstrap::router_config(socket).unwrap()).await
}

/// A link in client mode that gives up at once, as a command's is.
fn at_once(socket: &Path) -> zenoh::Config {
    bootstrap::client_config(socket).unwrap()
}

/// A link in client mode that keeps trying, first after `period`
/// milliseconds; zenoh's own is 1000, doubling to 4000.
fn trying(socket: &Path, period: Option<u32>) -> zenoh::Config {
    let mut config = bootstrap::client_config(socket).unwrap();
    config.insert_json5("connect/timeout_ms", "-1").unwrap();
    config
        .insert_json5("connect/exit_on_failure", "false")
        .unwrap();
    if let Some(period) = period {
        config
            .insert_json5(
                "connect/retry",
                &format!(
                    "{{period_init_ms: {period}, period_max_ms: {period}, period_increase_factor: 1}}"
                ),
            )
            .unwrap();
    }
    config
}

type Heard = Arc<Mutex<Vec<String>>>;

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

fn count(heard: &Heard, line: &str) -> usize {
    heard
        .lock()
        .unwrap()
        .iter()
        .filter(|said| *said == line)
        .count()
}

async fn settle() {
    tokio::time::sleep(Duration::from_millis(300)).await;
}

/// Whether `what` comes true within `limit`, and after how long.
async fn until(limit: Duration, what: impl Fn() -> bool) -> Option<Duration> {
    let from = Instant::now();
    while from.elapsed() < limit {
        if what() {
            return Some(from.elapsed());
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    None
}

/// The names made and removed in `dir`, as inotify says them, on a
/// thread left behind.
fn watching(dir: &Path) -> tokio::sync::mpsc::UnboundedReceiver<String> {
    let (said, hears) = tokio::sync::mpsc::unbounded_channel();
    let watch = inotify::init(inotify::CreateFlags::CLOEXEC).unwrap();
    inotify::add_watch(
        &watch,
        dir,
        inotify::WatchFlags::CREATE | inotify::WatchFlags::DELETE,
    )
    .unwrap();
    std::thread::spawn(move || {
        let mut buffer = [MaybeUninit::<u8>::uninit(); 4096];
        let mut reader = inotify::Reader::new(&watch, &mut buffer);
        while let Ok(event) = reader.next() {
            let kind = if event.events().contains(inotify::ReadFlags::CREATE) {
                "+"
            } else {
                "-"
            };
            let name = event
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_default();
            if said.send(format!("{kind}{name}")).is_err() {
                return;
            }
        }
    });
    hears
}

/// A link that keeps trying, opened before the router, on a thread of
/// its own: whether it returns as the router comes.
fn opened_before(period: Option<u32>) -> Vec<String> {
    within_five(move |lines| async move {
        let at = socket();
        let (opened, returns) = tokio::sync::oneshot::channel();
        let config = trying(&at, period);
        std::thread::spawn(move || {
            let runtime = tokio::runtime::Builder::new_multi_thread()
                .enable_all()
                .build()
                .unwrap();
            let session = runtime.block_on(async { zenoh::open(config).await });
            let _ = opened.send(session.is_ok());
            std::mem::forget((session, runtime));
        });
        settle().await;
        std::mem::forget(router(&at).await.unwrap());
        let came = Instant::now();
        let returned = tokio::time::timeout(Duration::from_millis(4500), returns).await;
        say(
            &lines,
            "a link opened before the router returns open once it comes",
            matches!(returned, Ok(Ok(true))),
        );
        note(
            &format!(
                "an open begun before the router, retrying every {period:?} ms, returned after the router came"
            ),
            came.elapsed(),
        );
    })
}

#[test]
fn a_link_opened_before_the_router_returns_when_zenoh_next_tries() {
    assert_eq!(
        opened_before(None),
        ["yes: a link opened before the router returns open once it comes"]
    );
}

#[test]
fn a_link_opened_before_the_router_with_a_short_retry() {
    assert_eq!(
        opened_before(Some(50)),
        ["yes: a link opened before the router returns open once it comes"]
    );
}

/// The socket's file watched for, and a link that gives up at once
/// opened the moment it appears.
#[test]
fn a_link_opened_as_the_socket_appears() {
    let said = within_five(|lines| async move {
        let mut opened = 0;
        let rounds = 100;
        for _ in 0..rounds {
            let at = socket();
            let mut names = watching(at.parent().unwrap());
            let theirs = at.clone();
            tokio::spawn(async move {
                tokio::time::sleep(Duration::from_millis(5)).await;
                std::mem::forget(router(&theirs).await.unwrap());
            });
            while let Some(name) = names.recv().await {
                if name == "+zenoh.sock" {
                    break;
                }
            }
            let appeared = Instant::now();
            if let Ok(session) = zenoh::open(at_once(&at)).await {
                opened += 1;
                note("a link opened as the socket appeared", appeared.elapsed());
                std::mem::forget(session);
            }
        }
        say(
            &lines,
            "every link opened the moment the socket appeared was let in",
            opened == rounds,
        );
        note(
            &format!("links let in at the socket's appearing, of {rounds}: {opened}"),
            Duration::ZERO,
        );
    });
    assert_eq!(
        said,
        ["yes: every link opened the moment the socket appeared was let in"]
    );
}

/// A socket file with nobody behind it, as a daemon that was killed
/// leaves.
#[test]
fn a_socket_left_behind() {
    let said = within_five(|lines| async move {
        let at = socket();
        drop(std::os::unix::net::UnixListener::bind(&at).unwrap());
        say(&lines, "the file is still there", at.exists());
        let began = Instant::now();
        let refused = zenoh::open(at_once(&at)).await.is_err();
        note(
            "a link to a socket left behind was refused",
            began.elapsed(),
        );
        say(&lines, "a link to it is refused at once", refused);
        let mut names = watching(at.parent().unwrap());
        let came = router(&at).await;
        say(&lines, "a router starts over it", came.is_ok());
        settle().await;
        let mut events = Vec::new();
        while let Ok(name) = names.try_recv() {
            events.push(name);
        }
        say(
            &lines,
            "the router's start is heard as the file made anew",
            events.iter().any(|name| name == "+zenoh.sock"),
        );
        note(
            &format!("events as a router started over it: {events:?}"),
            Duration::ZERO,
        );
        if let Ok(came) = came {
            let mut names = watching(at.parent().unwrap());
            came.close().await.unwrap();
            settle().await;
            let mut events = Vec::new();
            while let Ok(name) = names.try_recv() {
                events.push(name);
            }
            say(
                &lines,
                "a router that closes takes its file away",
                !at.exists(),
            );
            say(
                &lines,
                "and that is heard",
                events.iter().any(|name| name == "-zenoh.sock"),
            );
        }
    });
    assert_eq!(
        said,
        [
            "yes: the file is still there",
            "yes: a link to it is refused at once",
            "yes: a router starts over it",
            "yes: the router's start is heard as the file made anew",
            "yes: a router that closes takes its file away",
            "yes: and that is heard",
        ]
    );
}

/// What every kind of link in client mode was seen to do.
const BACK_BY_ITSELF: [&str; 6] = [
    "yes: before: the client hears the daemon's token, and another its own",
    "yes: the router going is heard as its token going",
    "yes: the other hears the client's token going too",
    "yes: the client hears the daemon's token again, nothing declared again",
    "yes: each token is heard once more and no oftener",
    "yes: the other hears the client's token again, nothing declared again",
];

/// A router gone and back under two links made by `config`, one with a
/// token and each with a subscriber.
fn gone_and_back(name: &'static str, config: fn(&Path) -> zenoh::Config) -> Vec<String> {
    within_five(move |lines| async move {
        let at = socket();
        let first = router(&at).await.unwrap();
        let alive = first.liveliness().declare_token(DAEMON).await.unwrap();
        let holder = zenoh::open(config(&at)).await.unwrap();
        std::mem::forget(holder.liveliness().declare_token(CLIENT).await.unwrap());
        let holder_heard = hearing(&holder).await;
        let other = zenoh::open(config(&at)).await.unwrap();
        let other_heard = hearing(&other).await;
        settle().await;
        say(
            &lines,
            "before: the client hears the daemon's token, and another its own",
            count(&holder_heard, &format!("+{DAEMON}")) == 1
                && count(&other_heard, &format!("+{CLIENT}")) == 1,
        );

        drop(alive);
        first.close().await.unwrap();
        drop(first);
        let went = Instant::now();
        let heard_going = until(Duration::from_millis(500), || {
            count(&holder_heard, &format!("-{DAEMON}")) == 1
        })
        .await;
        say(
            &lines,
            "the router going is heard as its token going",
            heard_going.is_some(),
        );
        if let Some(took) = heard_going {
            note(&format!("{name}: the daemon's token heard going"), took);
        }
        let other_heard_going = until(Duration::from_millis(500), || {
            count(&other_heard, &format!("-{CLIENT}")) == 1
        })
        .await;
        say(
            &lines,
            "the other hears the client's token going too",
            other_heard_going.is_some(),
        );
        let _ = std::fs::remove_file(&at);

        let second = router(&at).await.unwrap();
        std::mem::forget(second.liveliness().declare_token(DAEMON).await.unwrap());
        let back = Instant::now();
        let again = until(Duration::from_millis(2500), || {
            count(&holder_heard, &format!("+{DAEMON}")) == 2
        })
        .await;
        say(
            &lines,
            "the client hears the daemon's token again, nothing declared again",
            again.is_some(),
        );
        if let Some(took) = again {
            note(
                &format!("{name}: the daemon's token heard again after the router came back"),
                took,
            );
        }
        let token_again = until(Duration::from_millis(1200), || {
            count(&other_heard, &format!("+{CLIENT}")) == 2
        })
        .await;
        if let Some(took) = token_again {
            note(
                &format!("{name}: the client's token heard again, after the daemon's was"),
                took,
            );
        }
        say(
            &lines,
            "each token is heard once more and no oftener",
            count(&holder_heard, &format!("+{DAEMON}")) == 2
                && count(&other_heard, &format!("+{CLIENT}")) <= 2,
        );
        say(
            &lines,
            "the other hears the client's token again, nothing declared again",
            token_again.is_some(),
        );
        note(
            &format!("{name}: from the router going to the end"),
            went.elapsed(),
        );
        note(
            &format!("{name}: from the router back to the end"),
            back.elapsed(),
        );
        for session in [holder, other, second] {
            std::mem::forget(session);
        }
    })
}

#[test]
fn a_router_gone_and_back_under_a_link_that_gives_up() {
    assert_eq!(gone_and_back("gives up", at_once), BACK_BY_ITSELF);
}

#[test]
fn a_router_gone_and_back_under_a_link_that_keeps_trying() {
    assert_eq!(
        gone_and_back("keeps trying", |at| trying(at, None)),
        BACK_BY_ITSELF
    );
}

#[test]
fn a_router_gone_and_back_under_a_link_with_a_short_retry() {
    assert_eq!(
        gone_and_back("short retry", |at| trying(at, Some(50))),
        BACK_BY_ITSELF
    );
}

/// One session that both asks which tokens there are and subscribes to
/// them: whether either spoils the other, in each order.
#[test]
fn asking_and_subscribing_on_one_session() {
    let said = within_five(|lines| async move {
        let at = socket();
        let daemon = router(&at).await.unwrap();
        std::mem::forget(daemon.liveliness().declare_token(DAEMON).await.unwrap());
        let asked = async |session: &Session| {
            let replies = session.liveliness().get(ALL).await.unwrap();
            let mut found = false;
            while let Ok(reply) = replies.recv_async().await {
                found |= reply.result().is_ok();
            }
            found
        };

        let first = zenoh::open(at_once(&at)).await.unwrap();
        let told = asked(&first).await;
        let heard = hearing(&first).await;
        settle().await;
        say(&lines, "asked first: the token is told", told);
        say(
            &lines,
            "asked first: a subscription made after it still hears the token",
            count(&heard, &format!("+{DAEMON}")) == 1,
        );
        say(
            &lines,
            "asked first: and asked again, it is told again",
            asked(&first).await,
        );

        let second = zenoh::open(at_once(&at)).await.unwrap();
        let heard = hearing(&second).await;
        settle().await;
        say(
            &lines,
            "subscribed first: the token is heard",
            count(&heard, &format!("+{DAEMON}")) == 1,
        );
        say(
            &lines,
            "subscribed first: asked after it, the token is told",
            asked(&second).await,
        );
        // And with no wait between the two, ten times each way.
        let mut told_after = 0;
        let mut untold_after = 0;
        let mut unanswered_after = 0;
        let mut heard_after = 0;
        for _ in 0..10 {
            let session = zenoh::open(at_once(&at)).await.unwrap();
            let heard = hearing(&session).await;
            match tokio::time::timeout(Duration::from_millis(150), asked(&session)).await {
                Ok(true) => told_after += 1,
                Ok(false) => untold_after += 1,
                Err(_) => unanswered_after += 1,
            }
            std::mem::forget((session, heard));
            let session = zenoh::open(at_once(&at)).await.unwrap();
            let told = asked(&session).await;
            let heard = hearing(&session).await;
            tokio::time::sleep(Duration::from_millis(100)).await;
            heard_after += usize::from(told && count(&heard, &format!("+{DAEMON}")) == 1);
            std::mem::forget(session);
        }
        note(
            &format!(
                "asked at once after subscribing, of 10: told {told_after}, told of none {untold_after}, no answer in 150 ms {unanswered_after}"
            ),
            Duration::ZERO,
        );
        say(
            &lines,
            "subscribed, then asked at once: the token is told every time",
            told_after == 10,
        );
        say(
            &lines,
            "asked, then subscribed at once: told and heard every time",
            heard_after == 10,
        );
        for session in [daemon, first, second] {
            std::mem::forget(session);
        }
    });
    assert_eq!(
        said,
        [
            "yes: asked first: the token is told",
            "yes: asked first: a subscription made after it still hears the token",
            "yes: asked first: and asked again, it is told again",
            "yes: subscribed first: the token is heard",
            "yes: subscribed first: asked after it, the token is told",
            "NO: subscribed, then asked at once: the token is told every time",
            "yes: asked, then subscribed at once: told and heard every time",
        ]
    );
}
