//! Spike: a pad's state out of the input thread, for a client to draw.
//! See the README beside this for the question and how to run it.

mod slot;
mod watch;

use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};

use ctrlassist_core::{
    Graph, GraphSpec, Input, Layout, Mode, MuxConfig, NodeId, NodeSpec, PadState, SourceId,
    SourceSpec, gamepad,
};
use ctrlassist_protocol::bootstrap::router_config;
use rustix::process::{Pid, Signal, kill_process};
use rustix::time::{ClockId, clock_gettime};
use zenoh::Wait;
use zenoh::pubsub::Publisher;
use zenoh::qos::CongestionControl;

use slot::{Slot, WORDS};

/// One frame of a display at 60 Hz.
pub(crate) const DISPLAY: Duration = Duration::from_micros(16_667);
/// One report frame of a pad at 1,000 Hz, the rate the input path is
/// timed at.
const FRAME: Duration = Duration::from_millis(1);
const KEY: &str = "ctrlassist/mirror/00000000000000aa";
const OTHER: &str = "ctrlassist/mirror/00000000000000bb";

macro_rules! say {
    ($($arg:tt)*) => {{
        let mut out = std::io::stdout().lock();
        writeln!(out, $($arg)*).expect("standard output is there");
    }};
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.get(1).map(String::as_str) == Some("watch") {
        watch::run(&args[2..]);
        return;
    }
    let want = |name: &str| args.get(1).is_none_or(|only| only == name);
    if want("slot") {
        slot_cost();
    }
    if want("matching") {
        matching();
    }
    if want("pacing") {
        pacing();
    }
    if want("stall") {
        stall();
    }
}

pub(crate) fn now_ns() -> u64 {
    let now = clock_gettime(ClockId::Monotonic);
    now.tv_sec as u64 * 1_000_000_000 + now.tv_nsec as u64
}

/// What every thread of this process has spent on a CPU, in
/// milliseconds.
pub(crate) fn cpu_ms() -> f64 {
    let mut ns = 0u64;
    for task in std::fs::read_dir("/proc/self/task").expect("procfs") {
        let path = task.expect("a task").path().join("schedstat");
        if let Ok(text) = std::fs::read_to_string(path) {
            ns += text
                .split_whitespace()
                .next()
                .and_then(|field| field.parse::<u64>().ok())
                .unwrap_or(0);
        }
    }
    ns as f64 / 1e6
}

fn rss_kb() -> u64 {
    std::fs::read_to_string("/proc/self/status")
        .expect("procfs")
        .lines()
        .find_map(|line| line.strip_prefix("VmRSS:"))
        .and_then(|rest| rest.split_whitespace().next()?.parse().ok())
        .unwrap_or(0)
}

pub(crate) struct Summary {
    pub(crate) p50: u64,
    pub(crate) p99: u64,
    pub(crate) max: u64,
}

impl Summary {
    pub(crate) fn of(mut values: Vec<u64>) -> Self {
        values.sort_unstable();
        let at = |part: f64| {
            values
                .get(((values.len() as f64 * part) as usize).min(values.len().saturating_sub(1)))
                .copied()
                .unwrap_or(0)
        };
        Self {
            p50: at(0.50),
            p99: at(0.99),
            max: values.last().copied().unwrap_or(0),
        }
    }
}

/// The graph the input path is timed through: two pads into a priority
/// mux, one virtual pad.
fn graph() -> Graph {
    let source = || SourceSpec {
        deadzone: 0.1,
        layout: Layout::gamepad(),
    };
    Graph::build(GraphSpec {
        switches: Vec::new(),
        sources: vec![source(), source()],
        nodes: vec![NodeSpec::Mux {
            inputs: vec![Input::Source(SourceId(0)), Input::Source(SourceId(1))],
            config: MuxConfig::new(Mode::Priority, &Layout::gamepad()),
        }],
        sinks: vec![Input::Node(NodeId(0), 0)],
    })
    .expect("the bench's graph")
}

// ---------------------------------------------------------------------
// What the offer costs the thread that makes it.

#[derive(Clone, Copy, PartialEq, Debug)]
enum Offer {
    /// Nothing between the two readings of the clock.
    Clock,
    /// The flag read, and found off.
    Off,
    /// A put, sampled by a reader at a display's rate.
    Put,
    /// A put, and a taker woken if it sleeps.
    PutWake,
}

fn slot_cost() {
    say!("## slot");
    say!("pad state: {} bytes", size_of::<PadState>());

    // Flat out, against a reader that never stops looking.
    let slot = Arc::new(Slot::new());
    let stop = Arc::new(AtomicBool::new(false));
    let reader = {
        let (slot, stop) = (Arc::clone(&slot), Arc::clone(&stop));
        std::thread::spawn(move || {
            let (mut looks, mut again, mut torn) = (0u64, 0u64, 0u64);
            while !stop.load(Ordering::Acquire) {
                let (_, words, retried) = slot.get();
                looks += 1;
                again += u64::from(retried);
                torn += u64::from(words.iter().any(|word| *word != words[0]));
            }
            (looks, again, torn)
        })
    };
    const PUTS: u64 = 20_000_000;
    let start = Instant::now();
    for count in 0..PUTS {
        slot.put([count; WORDS]);
    }
    let took = start.elapsed();
    stop.store(true, Ordering::Release);
    let (looks, again, torn) = reader.join().expect("the reader");
    say!(
        "flat out: {PUTS} puts, {:.1} ns each; the reader looked {looks} times, tried again {again}, read a torn state {torn}",
        took.as_nanos() as f64 / PUTS as f64
    );

    say!("paced at 1000 frames/s, 5 s each, ns:");
    say!("| offer | step p50 | p99 | max | offer p50 | p99 | max | taken |");
    say!("|---|---|---|---|---|---|---|---|");
    for offer in [Offer::Clock, Offer::Off, Offer::Put, Offer::PutWake] {
        let (step, offered, taken) = paced(offer);
        say!(
            "| {offer:?} | {} | {} | {} | {} | {} | {} | {taken} |",
            step.p50,
            step.p99,
            step.max,
            offered.p50,
            offered.p99,
            offered.max
        );
    }
}

fn paced(offer: Offer) -> (Summary, Summary, u64) {
    const FRAMES: u32 = 5_000;
    let slot = Arc::new(Slot::new());
    let stop = Arc::new(AtomicBool::new(false));
    let watched = AtomicBool::new(matches!(offer, Offer::Put | Offer::PutWake));
    let reader = {
        let (slot, stop) = (Arc::clone(&slot), Arc::clone(&stop));
        std::thread::spawn(move || {
            let (mut seen, mut taken) = (0u64, 0u64);
            while !stop.load(Ordering::Acquire) {
                match offer {
                    Offer::PutWake => slot.wait_past(seen, &stop),
                    _ => std::thread::sleep(DISPLAY),
                }
                if slot.sequence() != seen {
                    seen = slot.get().0;
                    taken += 1;
                }
            }
            taken
        })
    };
    let mut graph = graph();
    let (mut steps, mut offers) = (Vec::new(), Vec::new());
    let start = Instant::now();
    for frame in 0..FRAMES {
        std::thread::sleep((start + FRAME * frame).saturating_duration_since(Instant::now()));
        let state = PadState::NEUTRAL.with(gamepad::LEFT_X, (frame % 200) as f32 / 100.0 - 1.0);
        let before = Instant::now();
        graph.update(SourceId(0), state, &mut |_| {});
        let stepped = Instant::now();
        match offer {
            Offer::Clock => {}
            Offer::Off | Offer::Put => {
                if watched.load(Ordering::Relaxed) {
                    slot.put([u64::from(frame); WORDS]);
                }
            }
            Offer::PutWake => {
                if watched.load(Ordering::Relaxed) {
                    slot.put_and_wake([u64::from(frame); WORDS], reader.thread());
                }
            }
        }
        let offered = Instant::now();
        steps.push((stepped - before).as_nanos() as u64);
        offers.push((offered - stepped).as_nanos() as u64);
    }
    stop.store(true, Ordering::Release);
    reader.thread().unpark();
    let taken = reader.join().expect("the reader");
    (Summary::of(steps), Summary::of(offers), taken)
}

// ---------------------------------------------------------------------
// The daemon's stand-in and its watchers.

struct Hub {
    session: zenoh::Session,
    socket: String,
    _dir: tempfile::TempDir,
}

impl Hub {
    /// A session as the daemon's is: a router listening on a Unix
    /// socket.
    fn open() -> Self {
        let dir = tempfile::tempdir().expect("a directory for the socket");
        let socket = dir.path().join("zenoh.sock");
        let config = router_config(&socket).expect("the daemon's config");
        let session = zenoh::open(config).wait().expect("the daemon's session");
        Self {
            session,
            socket: socket.to_str().expect("a path in UTF-8").to_string(),
            _dir: dir,
        }
    }

    fn publisher(&self, key: &str, congestion: CongestionControl) -> Publisher<'static> {
        self.session
            .declare_publisher(key.to_string())
            .congestion_control(congestion)
            .wait()
            .expect("a publisher")
    }

    fn close(self) {
        self.session.close().wait().expect("the session closes");
    }
}

struct Watcher {
    child: Child,
    lines: BufReader<ChildStdout>,
    stdin: ChildStdin,
}

impl Watcher {
    fn spawn(socket: &str, key: &str, mode: &str, seconds: u64) -> Self {
        let mut child = Command::new(std::env::current_exe().expect("this program"))
            .args(["watch", socket, key, mode, &seconds.to_string()])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .expect("a watcher");
        let lines = BufReader::new(child.stdout.take().expect("its output"));
        let stdin = child.stdin.take().expect("its input");
        let mut watcher = Self {
            child,
            lines,
            stdin,
        };
        assert_eq!(watcher.line(), "ready");
        watcher
    }

    fn line(&mut self) -> String {
        let mut line = String::new();
        self.lines.read_line(&mut line).expect("a line");
        line.trim_end().to_string()
    }

    fn tell(&mut self, word: &str) {
        writeln!(self.stdin, "{word}").expect("the watcher listens");
    }

    fn signal(&self, signal: Signal) {
        kill_process(Pid::from_child(&self.child), signal).expect("the watcher is there");
    }

    fn end(mut self) {
        let _ = self.child.wait();
    }
}

// ---------------------------------------------------------------------
// Whether the daemon can tell that a client asks.

fn matching() {
    say!("## matching");
    let hub = Hub::open();
    let one = hub.publisher(KEY, CongestionControl::Drop);
    let other = hub.publisher(OTHER, CongestionControl::Drop);
    let heard = one.matching_listener().wait().expect("a listener");
    let is = |publisher: &Publisher<'_>| {
        publisher
            .matching_status()
            .wait()
            .expect("a status")
            .matching()
    };
    // Waits for the listener to say `want` of the first key, and says
    // how long that took; `None` if it never did in the spike's patience.
    let until = |want: bool| {
        let start = Instant::now();
        while is(&one) != want {
            if start.elapsed() > Duration::from_secs(5) {
                return None;
            }
            let _ = heard.recv_timeout(Duration::from_millis(100));
        }
        Some(start.elapsed().as_secs_f64() * 1e3)
    };
    let row = |what: &str, took: Option<f64>| {
        let took = took.map_or("never".to_string(), |ms| format!("{ms:.1}"));
        say!("| {what} | {} | {} | {took} |", is(&one), is(&other));
    };
    say!("| after | the pad's key asked for | another pad's | ms until the listener said so |");
    say!("|---|---|---|---|");
    row("nothing", Some(0.0));

    let mut first = Watcher::spawn(&hub.socket, KEY, "hold", 0);
    row("a client subscribes the pad's key", until(true));

    let wild = Watcher::spawn(&hub.socket, "ctrlassist/mirror/*", "hold", 0);
    let start = Instant::now();
    while !is(&other) && start.elapsed() < Duration::from_secs(5) {
        std::thread::sleep(Duration::from_millis(1));
    }
    row(
        "a second subscribes every pad's",
        Some(start.elapsed().as_secs_f64() * 1e3),
    );

    first.tell("undeclare");
    assert_eq!(first.line(), "undeclared");
    std::thread::sleep(Duration::from_millis(500));
    row("the first undeclares, 0.5 s on", Some(0.0));

    wild.signal(Signal::STOP);
    std::thread::sleep(Duration::from_secs(2));
    row("the second is stopped (SIGSTOP), 2 s on", Some(0.0));
    wild.signal(Signal::CONT);

    wild.signal(Signal::KILL);
    row("the second is killed", until(false));

    first.tell("quit");
    first.end();
    wild.end();

    let mut third = Watcher::spawn(&hub.socket, KEY, "hold", 0);
    row("a third subscribes", until(true));
    third.tell("quit");
    row("it closes its session", until(false));
    third.end();
    hub.close();
}

// ---------------------------------------------------------------------
// What reaches a client, at what rate, and what it costs.

#[derive(Clone, Copy, PartialEq, Debug)]
enum Pace {
    /// Nobody asks.
    Nobody,
    /// The latest state each time the last publish has returned.
    Completion,
    /// The latest state every frame of a display, by a clock of the
    /// daemon's.
    Interval,
    /// The latest state when the client asks, which it does every frame
    /// of its display.
    Pull,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Coding {
    Raw,
    Json,
}

#[derive(serde::Serialize, serde::Deserialize)]
struct Wire {
    at: u64,
    buttons: u64,
    axes: [f32; 16],
    gyro: [f32; 3],
    accel: [f32; 3],
    readings: u32,
    interval_us: u32,
    touchpad: [(bool, f32, f32); 2],
}

fn encode(words: &[u64; WORDS], coding: Coding) -> Vec<u8> {
    match coding {
        Coding::Raw => words.iter().flat_map(|word| word.to_le_bytes()).collect(),
        Coding::Json => {
            // A pad in use: every axis off rest, the sensors reading.
            let turn = (words[1] % 200) as f32 / 100.0 - 1.0;
            serde_json::to_vec(&Wire {
                at: words[0],
                buttons: words[1],
                axes: [turn * 0.731_942; 16],
                gyro: [turn * 123.456_79; 3],
                accel: [turn * 0.987_654_3; 3],
                readings: words[1] as u32,
                interval_us: 4000,
                touchpad: [(true, 0.123_456_79, 0.987_654_3); 2],
            })
            .expect("it is numbers")
        }
    }
}

/// When a payload's state was put in the slot.
pub(crate) fn at_of(bytes: &[u8]) -> u64 {
    if bytes.len() != WORDS * 8 {
        serde_json::from_slice::<Wire>(bytes).map_or(0, |wire| wire.at)
    } else {
        bytes
            .first_chunk::<8>()
            .map_or(0, |at| u64::from_le_bytes(*at))
    }
}

/// The input thread's stand-in and whatever takes its states on, for as
/// long as it is kept.
struct Feed {
    stop: Arc<AtomicBool>,
    put: Arc<AtomicU64>,
    threads: Vec<std::thread::JoinHandle<Vec<u64>>>,
    _queryable: Option<zenoh::query::Queryable<()>>,
}

impl Feed {
    fn start(hub: &Hub, pace: Pace, coding: Coding, congestion: CongestionControl) -> Self {
        let slot = Arc::new(Slot::new());
        let stop = Arc::new(AtomicBool::new(false));
        let watched = Arc::new(AtomicBool::new(pace == Pace::Pull));
        let put = Arc::new(AtomicU64::new(0));
        let publisher = hub.publisher(KEY, congestion);
        // The flag follows whether anything subscribes the key.
        if pace != Pace::Pull {
            let watched = Arc::clone(&watched);
            publisher
                .matching_listener()
                .callback(move |status| watched.store(status.matching(), Ordering::Release))
                .background()
                .wait()
                .expect("a listener");
        }
        let queryable = (pace == Pace::Pull).then(|| {
            let slot = Arc::clone(&slot);
            hub.session
                .declare_queryable(KEY)
                .callback(move |query| {
                    let (_, words, _) = slot.get();
                    let _ = query.reply(KEY, encode(&words, coding)).wait();
                })
                .wait()
                .expect("a queryable")
        });
        let taker = {
            let (slot, stop) = (Arc::clone(&slot), Arc::clone(&stop));
            std::thread::spawn(move || {
                let (mut seen, mut puts) = (0u64, Vec::new());
                let start = Instant::now();
                for tick in 0u32.. {
                    match pace {
                        Pace::Completion => slot.wait_past(seen, &stop),
                        _ => std::thread::sleep(
                            (start + DISPLAY * tick).saturating_duration_since(Instant::now()),
                        ),
                    }
                    if stop.load(Ordering::Acquire) {
                        break;
                    }
                    if matches!(pace, Pace::Completion | Pace::Interval) && slot.sequence() != seen
                    {
                        let (sequence, words, _) = slot.get();
                        seen = sequence;
                        let before = Instant::now();
                        publisher
                            .put(encode(&words, coding))
                            .wait()
                            .expect("a publish");
                        puts.push(before.elapsed().as_nanos() as u64);
                    }
                }
                puts
            })
        };
        let feeder = {
            let (stop, put) = (Arc::clone(&stop), Arc::clone(&put));
            let waker = taker.thread().clone();
            std::thread::spawn(move || {
                let start = Instant::now();
                for frame in 0u32.. {
                    if stop.load(Ordering::Acquire) {
                        break;
                    }
                    std::thread::sleep(
                        (start + FRAME * frame).saturating_duration_since(Instant::now()),
                    );
                    if watched.load(Ordering::Relaxed) {
                        let mut words = [u64::from(frame); WORDS];
                        words[0] = now_ns();
                        slot.put_and_wake(words, &waker);
                        put.fetch_add(1, Ordering::Relaxed);
                    }
                }
                Vec::new()
            })
        };
        Self {
            stop,
            put,
            threads: vec![taker, feeder],
            _queryable: queryable,
        }
    }

    /// How many states the input thread's stand-in put in the slot, and
    /// how long each publish took to return.
    fn end(self) -> (u64, Summary, usize) {
        self.stop.store(true, Ordering::Release);
        let mut puts = Vec::new();
        for thread in self.threads {
            thread.thread().unpark();
            puts.extend(thread.join().expect("a thread of the feed"));
        }
        let count = puts.len();
        (self.put.load(Ordering::Relaxed), Summary::of(puts), count)
    }
}

fn pacing() {
    say!("## pacing");
    say!(
        "a pad at 1000 frames/s, one watcher, 5 s each; the daemon's CPU is every thread of the stand-in, its input thread's stand-in among them"
    );
    say!(
        "| pace | coding | slot puts | publishes | publish µs p50 | p99 | max | daemon CPU ms | watcher |"
    );
    say!("|---|---|---|---|---|---|---|---|---|");
    let runs = [
        (Pace::Nobody, Coding::Raw),
        (Pace::Completion, Coding::Raw),
        (Pace::Completion, Coding::Json),
        (Pace::Interval, Coding::Raw),
        (Pace::Interval, Coding::Json),
        (Pace::Pull, Coding::Raw),
        (Pace::Pull, Coding::Json),
    ];
    for (pace, coding) in runs {
        let hub = Hub::open();
        let feed = Feed::start(&hub, pace, coding, CongestionControl::Drop);
        let (cpu, result) = match pace {
            Pace::Nobody => {
                let cpu = cpu_ms();
                std::thread::sleep(Duration::from_secs(5));
                (cpu_ms() - cpu, "none".to_string())
            }
            _ => {
                let mode = if pace == Pace::Pull { "pull" } else { "sub" };
                let mut watcher = Watcher::spawn(&hub.socket, KEY, mode, 5);
                let cpu = cpu_ms();
                let result = watcher.line();
                let cpu = cpu_ms() - cpu;
                watcher.end();
                (cpu, result)
            }
        };
        let (put, publish, publishes) = feed.end();
        say!(
            "| {pace:?} | {coding:?} | {put} | {publishes} | {} | {} | {} | {cpu:.0} | {result} |",
            publish.p50 / 1000,
            publish.p99 / 1000,
            publish.max / 1000
        );
        hub.close();
    }
}

// ---------------------------------------------------------------------
// What a client that stops reading does to the daemon and to another
// client.

fn stall() {
    say!("## stall");
    say!(
        "two watchers for 9 s; one is stopped (SIGSTOP) from 3 s to 6 s; the daemon's memory is its resident size as the stop begins and ends"
    );
    say!(
        "| pace | congestion | publishes | publish µs p99 | max | daemon RSS kB | the other watcher | the stopped one |"
    );
    say!("|---|---|---|---|---|---|---|---|");
    for pace in [Pace::Completion, Pace::Interval] {
        for congestion in [CongestionControl::Drop, CongestionControl::Block] {
            let hub = Hub::open();
            let feed = Feed::start(&hub, pace, Coding::Json, congestion);
            let mut other = Watcher::spawn(&hub.socket, KEY, "sub", 9);
            let mut stopped = Watcher::spawn(&hub.socket, KEY, "sub", 9);
            std::thread::sleep(Duration::from_secs(3));
            stopped.signal(Signal::STOP);
            let before = rss_kb();
            std::thread::sleep(Duration::from_secs(3));
            let after = rss_kb();
            stopped.signal(Signal::CONT);
            let (other_result, stopped_result) = (other.line(), stopped.line());
            other.end();
            stopped.end();
            let (_, publish, publishes) = feed.end();
            say!(
                "| {pace:?} | {congestion:?} | {publishes} | {} | {} | {before} to {after} | {other_result} | {stopped_result} |",
                publish.p99 / 1000,
                publish.max / 1000
            );
            hub.close();
        }
    }
}
