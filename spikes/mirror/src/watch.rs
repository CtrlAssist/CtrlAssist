//! The client's side, as a process of its own so that it can be stopped
//! or killed under the daemon's stand-in: a connect-only peer, as every
//! client of the daemon's socket is.

use std::io::{BufRead, Write};
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use ctrlassist_protocol::bootstrap::client_config_resilient;
use zenoh::Wait;

use crate::{DISPLAY, Summary, at_of, cpu_ms, now_ns};

/// `watch <socket> <key> <hold|sub|pull> <seconds>`.
pub(crate) fn run(args: &[String]) {
    let [socket, key, mode, seconds] = args else {
        panic!("watch takes a socket, a key, a mode and a number of seconds");
    };
    let seconds: u64 = seconds.parse().expect("a number of seconds");
    let config = client_config_resilient(Path::new(socket)).expect("a client's config");
    let session = zenoh::open(config).wait().expect("a client's session");
    match mode.as_str() {
        "hold" => hold(&session, key),
        "sub" => sub(&session, key, seconds),
        "pull" => pull(&session, key, seconds),
        other => panic!("no mode {other}"),
    }
    session.close().wait().expect("the session closes");
}

fn say(line: &str) {
    let mut out = std::io::stdout().lock();
    writeln!(out, "{line}").expect("the spike reads this");
    out.flush().expect("the spike reads this");
}

/// Subscribes, and does as told on standard input.
fn hold(session: &zenoh::Session, key: &str) {
    let mut subscriber = Some(
        session
            .declare_subscriber(key.to_string())
            .callback(|_| {})
            .wait()
            .expect("a subscriber"),
    );
    say("ready");
    for line in std::io::stdin().lock().lines() {
        match line.expect("a line").as_str() {
            "undeclare" => {
                if let Some(subscriber) = subscriber.take() {
                    subscriber.undeclare().wait().expect("undeclared");
                }
                say("undeclared");
            }
            _ => break,
        }
    }
}

/// Subscribes for `seconds` from its first sample and says what came.
fn sub(session: &zenoh::Session, key: &str, seconds: u64) {
    // When each sample came, how old it was, and its size.
    let got: Arc<Mutex<Vec<(u64, u64, usize)>>> = Arc::new(Mutex::new(Vec::new()));
    let into = Arc::clone(&got);
    let _subscriber = session
        .declare_subscriber(key.to_string())
        .callback(move |sample| {
            let now = now_ns();
            let bytes = sample.payload().to_bytes();
            let age = now.saturating_sub(at_of(&bytes));
            into.lock()
                .expect("no panic under it")
                .push((now, age, bytes.len()));
        })
        .wait()
        .expect("a subscriber");
    say("ready");
    while got.lock().expect("no panic under it").is_empty() {
        std::thread::sleep(Duration::from_millis(1));
    }
    let cpu = cpu_ms();
    std::thread::sleep(Duration::from_secs(seconds));
    let cpu = cpu_ms() - cpu;
    let got = got.lock().expect("no panic under it").clone();
    let ages = Summary::of(got.iter().map(|&(_, age, _)| age).collect());
    let gap = got
        .windows(2)
        .map(|pair| pair[1].0 - pair[0].0)
        .max()
        .unwrap_or(0);
    let late = got.iter().filter(|&&(_, age, _)| age > 100_000_000).count();
    let size = got.first().map_or(0, |&(_, _, size)| size);
    say(&format!(
        "result n={} per_s={:.0} age_us p50={} p99={} max={} max_gap_ms={:.1} older_than_100ms={} bytes={} cpu_ms={:.0}",
        got.len(),
        got.len() as f64 / seconds as f64,
        ages.p50 / 1000,
        ages.p99 / 1000,
        ages.max / 1000,
        gap as f64 / 1e6,
        late,
        size,
        cpu,
    ));
}

/// Asks for the state at a display's rate for `seconds` and says what
/// came.
fn pull(session: &zenoh::Session, key: &str, seconds: u64) {
    let querier = session
        .declare_querier(key.to_string())
        .wait()
        .expect("a querier");
    say("ready");
    while !querier
        .matching_status()
        .wait()
        .expect("a status")
        .matching()
    {
        std::thread::sleep(Duration::from_millis(1));
    }
    let cpu = cpu_ms();
    let start = Instant::now();
    let (mut trips, mut ages, mut size, mut unanswered) = (Vec::new(), Vec::new(), 0, 0u32);
    for tick in 0.. {
        let due = start + DISPLAY * tick;
        if due >= start + Duration::from_secs(seconds) {
            break;
        }
        std::thread::sleep(due.saturating_duration_since(Instant::now()));
        let asked = now_ns();
        let replies = querier.get().wait().expect("a query");
        match replies.recv() {
            Ok(reply) => match reply.result() {
                Ok(sample) => {
                    let now = now_ns();
                    let bytes = sample.payload().to_bytes();
                    trips.push(now - asked);
                    ages.push(now.saturating_sub(at_of(&bytes)));
                    size = bytes.len();
                }
                Err(_) => unanswered += 1,
            },
            Err(_) => unanswered += 1,
        }
    }
    let cpu = cpu_ms() - cpu;
    let n = trips.len();
    let (trips, ages) = (Summary::of(trips), Summary::of(ages));
    say(&format!(
        "result n={} per_s={:.0} age_us p50={} p99={} max={} trip_us p50={} p99={} max={} unanswered={} bytes={} cpu_ms={:.0}",
        n,
        n as f64 / seconds as f64,
        ages.p50 / 1000,
        ages.p99 / 1000,
        ages.max / 1000,
        trips.p50 / 1000,
        trips.p99 / 1000,
        trips.max / 1000,
        unanswered,
        size,
        cpu,
    ));
}
