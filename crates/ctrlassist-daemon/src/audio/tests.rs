//! The audio thread against a PipeWire and a WirePlumber of its own, in a
//! directory of their own, neither of which opens any hardware. They have
//! no sound card, so a virtual sink and source made beside the thread's
//! stand in for a pad's, said to be a device's whose card the thread is
//! told of.
//!
//! The tests wait for what they expect; how long only bounds how long a
//! failing one takes to fail.

use std::collections::{BTreeMap, BTreeSet};
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use tokio::sync::mpsc::{UnboundedReceiver, unbounded_channel};

use super::route::World;
use super::*;

/// The device the stand-ins say they are of.
const CARD: u32 = 7777;
const PATIENCE: Duration = Duration::from_secs(20);

/// What a test changes in the thread.
#[derive(Clone, Debug, Default)]
pub(super) struct Rigged {
    /// The USB device of the stand-in card.
    usb: PathBuf,
    /// Whether the client is to panic at the next thing it is told.
    panic: Arc<AtomicBool>,
    /// Whether each link taken away is asked for once more, as where
    /// PipeWire had taken it away first.
    pub(super) late: Arc<AtomicBool>,
}

impl Rigged {
    pub(super) fn panic_if_told_to(&self) {
        assert!(
            !self.panic.swap(false, Ordering::Relaxed),
            "told to by the test"
        );
    }

    pub(super) fn world(&self) -> World {
        World {
            cards: BTreeMap::from([(CARD, self.usb.clone())]),
            ..World::default()
        }
    }
}

/// Whether `test` can run a PipeWire of its own here. Where it can't,
/// this says so and the test should return, unless it is required here.
fn can_run_pipewire(test: &str) -> bool {
    let path = std::env::var_os("PATH").unwrap_or_default();
    let missing: Vec<&str> = [
        "pipewire",
        "pipewire-pulse",
        "wireplumber",
        "pw-cat",
        "pw-cli",
        "pw-dump",
    ]
    .into_iter()
    .filter(|program| !std::env::split_paths(&path).any(|dir| dir.join(program).is_file()))
    .collect();
    let set = std::env::var_os("PIPEWIRE_REMOTE").is_some();
    if missing.is_empty() && plugins::baked_are_there() && !set {
        return true;
    }
    assert!(
        std::env::var_os("CTRLASSIST_REQUIRE_PIPEWIRE").is_none(),
        "{test} needs a PipeWire it can run: missing {missing:?}"
    );
    let _ = writeln!(
        io::stderr(),
        "skipping {test}: it needs a PipeWire it can run"
    );
    false
}

/// A program that ends with the test.
struct Running(Child);

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// A directory with a PipeWire's socket in it, and a pad in a `/sys` of
/// its own.
struct Rig {
    dir: tempfile::TempDir,
    server: Option<Running>,
    manager: Option<Running>,
    rigged: Rigged,
    said: UnboundedReceiver<Seen>,
    thread: Option<AudioThread>,
}

impl Rig {
    fn new() -> Self {
        let dir = tempfile::Builder::new().prefix("ca").tempdir().unwrap();
        let root = std::fs::canonicalize(dir.path()).unwrap();
        let usb = root.join("sys/devices/usb1/1-1");
        let event = usb.join("1-1:1.3/input/input5/event8");
        let input = root.join("sys/class/input");
        std::fs::create_dir_all(&event).unwrap();
        std::fs::create_dir_all(&input).unwrap();
        std::fs::write(usb.join("devnum"), "5\n").unwrap();
        std::os::unix::fs::symlink(&event, input.join("event8")).unwrap();
        let rigged = Rigged {
            usb,
            panic: Arc::default(),
            late: Arc::default(),
        };
        let (says, said) = unbounded_channel();
        let machine = Machine {
            server: root.join("pipewire-0"),
            sound_server: root.join("pulse/native"),
            sysfs: root.join("sys"),
            rigged: rigged.clone(),
        };
        let thread = AudioThread::on(machine, says, None).unwrap();
        Self {
            dir,
            server: None,
            manager: None,
            rigged,
            said,
            thread: Some(thread),
        }
    }

    /// `program`, kept to this rig's directory: none of the user's
    /// PipeWire, session bus, configuration or state.
    fn command(&self, program: &str) -> Command {
        let dir = self.dir.path();
        let mut command = Command::new(program);
        command
            .env("PIPEWIRE_RUNTIME_DIR", dir)
            .env("XDG_RUNTIME_DIR", dir)
            .env("XDG_STATE_HOME", dir.join("state"))
            .env("XDG_CONFIG_HOME", dir.join("config"))
            .env("DBUS_SESSION_BUS_ADDRESS", "unix:path=/nonexistent")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        command
    }

    fn start_server(&mut self) {
        self.server = Some(Running(self.command("pipewire").spawn().unwrap()));
        self.until("the server to answer", |rig| !rig.dump().is_empty());
        // `policy` is the profile that opens no hardware.
        self.start_manager();
        for (name, class, position) in [
            ("stand-in-sink", "Audio/Sink", "[FL,FR,RL,RR]"),
            ("stand-in-source", "Audio/Source", "[FL,FR]"),
        ] {
            self.make_stand_in(name, class, position);
        }
    }

    /// Makes one of the stand-ins for a pad's sound card.
    fn make_stand_in(&self, name: &str, class: &str, position: &str) {
        let made = self
            .command("pw-cli")
            .args(["create-node", "adapter"])
            .arg(format!(
                "{{ factory.name=support.null-audio-sink node.name={name} media.class={class} audio.position={position} device.id={CARD} object.linger=true }}"
            ))
            .status()
            .unwrap();
        assert!(made.success());
    }

    fn start_manager(&mut self) {
        let manager = self
            .command("wireplumber")
            .args(["--profile", "policy"])
            .spawn()
            .unwrap();
        self.manager = Some(Running(manager));
    }

    /// Everything in PipeWire, as `pw-dump` has it.
    fn dump(&self) -> Vec<serde_json::Value> {
        let said = self
            .command("pw-dump")
            .stdout(Stdio::piped())
            .output()
            .unwrap();
        serde_json::from_slice(&said.stdout).unwrap_or_default()
    }

    /// What the desktop would call each node of the thread's, and the
    /// ports joined, each as its node's name and its own.
    fn made(&self) -> (BTreeSet<String>, BTreeSet<String>) {
        let dump = self.dump();
        let text = |value: &serde_json::Value| match value {
            serde_json::Value::String(text) => text.clone(),
            other => other.to_string(),
        };
        let of_kind = |kind: &str| {
            let kind = format!("PipeWire:Interface:{kind}");
            dump.iter().filter(move |object| object["type"] == *kind)
        };
        let nodes: BTreeMap<String, String> = of_kind("Node")
            .map(|node| {
                let name = text(&node["info"]["props"]["node.name"]);
                (node["id"].to_string(), name)
            })
            .collect();
        let ports: BTreeMap<String, String> = of_kind("Port")
            .map(|port| {
                let props = &port["info"]["props"];
                let node = nodes.get(&props["node.id"].to_string());
                let name = format!(
                    "{}:{}",
                    node.map_or("?", String::as_str),
                    text(&props["port.name"])
                );
                (port["id"].to_string(), name)
            })
            .collect();
        let links = of_kind("Link")
            .map(|link| {
                let end = |end: &str| {
                    ports
                        .get(&link["info"][end].to_string())
                        .cloned()
                        .unwrap_or_default()
                };
                format!("{} > {}", end("output-port-id"), end("input-port-id"))
            })
            .collect();
        let ours = of_kind("Node")
            .filter(|node| text(&node["info"]["props"]["node.name"]).starts_with("ctrlassist_"))
            .map(|node| {
                let props = &node["info"]["props"];
                format!(
                    "{} {}",
                    text(&props["media.class"]),
                    text(&props["node.description"])
                )
            })
            .collect();
        (ours, links)
    }

    #[track_caller]
    fn until(&self, what: &str, so: impl Fn(&Self) -> bool) {
        let started = Instant::now();
        while !so(self) {
            assert!(
                started.elapsed() < PATIENCE,
                "waited for {what}; there is {:?}",
                self.made()
            );
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    #[track_caller]
    fn until_linked(&self, links: &[&str]) {
        let links: BTreeSet<String> = links.iter().map(ToString::to_string).collect();
        self.until(&format!("{links:?}"), |rig| rig.made().1 == links);
    }

    /// The next thing the thread says.
    #[track_caller]
    fn said(&mut self) -> Said {
        let started = Instant::now();
        loop {
            match self.said.try_recv() {
                Ok(Seen::Audio(_, said)) => return said,
                Ok(other) => panic!("the audio thread said {other:?}"),
                Err(_) => {
                    assert!(
                        started.elapsed() < PATIENCE,
                        "the audio thread said nothing"
                    );
                    std::thread::sleep(Duration::from_millis(5));
                }
            }
        }
    }

    /// Wants the virtual pad of `couch`, joined so.
    fn want(&self, attempt: u64, speakers: &[&str], microphones: &[&str]) {
        let owned = |pads: &[&str]| pads.iter().map(ToString::to_string).collect();
        self.ask(Wanted {
            voices: vec![Voice {
                speakers: owned(speakers),
                microphones: owned(microphones),
                ..Voice::new("couch", "pad", true)
            }],
            pads: pads(),
            feeds: BTreeMap::new(),
            attempt,
            fed_from: None,
        });
    }

    fn ask(&self, wanted: Wanted) {
        self.thread.as_ref().unwrap().want(wanted);
    }
}

/// A sound file of `seconds` with `level` on the channels numbered in
/// `on`, of four.
fn sound_file(path: &Path, seconds: u32, level: i16, on: &[usize]) {
    let frames = 48_000 * seconds;
    let mut sound = Vec::new();
    for frame in 0..frames {
        // 150 Hz.
        let turn = std::f32::consts::TAU * 150.0 * frame as f32 / 48_000.0;
        let sample = (turn.sin() * f32::from(level)) as i16;
        for channel in 0..4 {
            let sample = if on.contains(&channel) { sample } else { 0 };
            sound.extend_from_slice(&sample.to_le_bytes());
        }
    }
    let size = u32::try_from(sound.len()).unwrap();
    let mut file = b"RIFF".to_vec();
    file.extend_from_slice(&(36 + size).to_le_bytes());
    file.extend_from_slice(b"WAVEfmt ");
    file.extend_from_slice(&16u32.to_le_bytes());
    for half in [1u16, 4] {
        file.extend_from_slice(&half.to_le_bytes());
    }
    for word in [48_000u32, 48_000 * 8] {
        file.extend_from_slice(&word.to_le_bytes());
    }
    for half in [8u16, 16] {
        file.extend_from_slice(&half.to_le_bytes());
    }
    file.extend_from_slice(b"data");
    file.extend_from_slice(&size.to_le_bytes());
    file.extend_from_slice(&sound);
    std::fs::write(path, file).unwrap();
}

/// A pad that says what it feels, and whether it has heard anything.
struct Ear(std::sync::mpsc::Sender<[i8; 64]>, Arc<AtomicBool>);

impl Plays for Ear {
    fn way(&self) -> ctrlassist_device::Way {
        ctrlassist_device::Way::Speaker
    }

    fn play(&self, felt: &[i8; 64], heard: Option<(ctrlassist_device::Way, &[u8; 200])>) {
        let _ = self.0.send(*felt);
        if heard.is_some_and(|(_, frame)| frame[0] == 0xf4) {
            self.1.store(true, Ordering::Relaxed);
        }
    }
}

/// A pad with no card and a feed is carried what it is to feel, by the
/// side it was played on, for as long as it is to; through the server it
/// comes from being started again; and says it lacks nothing but while
/// there is no such server.
#[test]
fn a_pad_on_bluetooth_is_carried_what_it_is_to_feel() {
    const TEST: &str = "a_pad_on_bluetooth_is_carried_what_it_is_to_feel";
    if !can_run_pipewire(TEST) {
        return;
    }
    let mut rig = Rig::new();
    rig.start_server();
    let (fed, feels) = std::sync::mpsc::channel::<[i8; 64]>();
    let heard = Arc::new(AtomicBool::new(false));
    let feed = Feed::new(Ear(fed, Arc::clone(&heard)));
    let wanted = |attempt, haptics: &[&str]| Wanted {
        voices: vec![Voice {
            haptics: haptics.iter().map(ToString::to_string).collect(),
            speakers: haptics.iter().map(ToString::to_string).collect(),
            ..Voice::new("couch", "pad", true)
        }],
        pads: pads(),
        feeds: BTreeMap::from([("wireless".to_string(), feed.clone())]),
        attempt,
        fed_from: None,
    };
    // Nobody gives the sinks' sound yet.
    rig.ask(wanted(1, &["wireless"]));
    while rig.said() != on() {}

    let start_pulse = |rig: &Rig| {
        let pulse = Running(rig.command("pipewire-pulse").spawn().unwrap());
        let socket = rig.dir.path().join("pulse/native");
        rig.until("the PulseAudio server", |_| {
            std::os::unix::net::UnixStream::connect(&socket).is_ok()
        });
        pulse
    };
    let pulse = start_pulse(&rig);
    rig.ask(wanted(2, &["wireless"]));
    let has_sound = Said::On {
        cards: BTreeMap::from([("wired".to_string(), true), ("wireless".to_string(), true)]),
    };
    while rig.said() != has_sound {}

    let file = rig.dir.path().join("tone.wav");
    let play = |rig: &Rig, on: &[usize]| {
        sound_file(&file, 30, 16_384, on);
        let mut player = rig.command("pw-cat");
        player.args(["--playback", "--target", "ctrlassist_output.couch.pad"]);
        player.args(["--channel-map", "FL,FR,RL,RR"]).arg(&file);
        Running(player.spawn().unwrap())
    };
    // Waits for a report whose two sides are felt, or not, as asked.
    let until_felt = |left: bool, right: bool| {
        let started = Instant::now();
        loop {
            let frames = feels.recv_timeout(PATIENCE).unwrap();
            let peak = |side: usize| {
                frames
                    .iter()
                    .skip(side)
                    .step_by(2)
                    .map(|at| at.unsigned_abs())
                    .max()
            };
            let felt = |side| peak(side).is_some_and(|peak| (50..=70).contains(&peak));
            let still = |side| peak(side) == Some(0);
            let as_asked = |side, asked| if asked { felt(side) } else { still(side) };
            if as_asked(0, left) && as_asked(1, right) {
                return;
            }
            assert!(started.elapsed() < PATIENCE, "{frames:?}");
        }
    };
    let player = play(&rig, &[2]);
    until_felt(true, false);
    assert!(!heard.load(Ordering::Relaxed), "the front pair is silent");
    drop(player);
    let player = play(&rig, &[0, 1, 3]);
    until_felt(false, true);
    rig.until("it to be heard", |_| heard.load(Ordering::Relaxed));

    // The server goes, which says it can't be had, and is wanted again
    // once it is back.
    drop(pulse);
    while rig.said() != on() {}
    let _pulse = start_pulse(&rig);
    rig.ask(wanted(3, &["wireless"]));
    while feels.try_recv().is_ok() {}
    until_felt(false, true);

    // Felt by another pad: no more comes once this one is let go.
    rig.ask(wanted(3, &["wired"]));
    rig.until("nothing more carried", |_| {
        while feels.try_recv().is_ok() {}
        feels.recv_timeout(Duration::from_millis(200)).is_err()
    });
    drop(player);
}

/// The tone a pad is told by is heard by a pad that is fed, given to its
/// feed; and played into a virtual pad's sink, it goes where the setup
/// sends that sink's sound, here to the same pad.
#[test]
fn a_tone_is_heard_by_a_pad_that_is_fed_and_through_a_virtual_pad_s_sink() {
    const TEST: &str = "a_tone_is_heard_by_a_pad_that_is_fed_and_through_a_virtual_pad_s_sink";
    if !can_run_pipewire(TEST) {
        return;
    }
    let mut rig = Rig::new();
    let (fed, feels) = std::sync::mpsc::channel::<[i8; 64]>();
    let heard = Arc::new(AtomicBool::new(false));
    let feed = Feed::new(Ear(fed, Arc::clone(&heard)));
    let tone = |rig: &Rig, into| rig.thread.as_ref().unwrap().tone(into);

    // Fed, it needs no server: some 35 blocks, each with something heard.
    tone(&rig, Tone::Feed(feed.clone(), Arc::default()));
    rig.until("the tone to be fed", |_| heard.load(Ordering::Relaxed));
    let mut blocks = 1;
    while feels.recv_timeout(Duration::from_millis(200)).is_ok() {
        blocks += 1;
    }
    assert!((30..=36).contains(&blocks), "{blocks} blocks");
    heard.store(false, Ordering::Relaxed);

    rig.start_server();
    let _pulse = Running(rig.command("pipewire-pulse").spawn().unwrap());
    let socket = rig.dir.path().join("pulse/native");
    rig.until("the PulseAudio server", |_| {
        std::os::unix::net::UnixStream::connect(&socket).is_ok()
    });
    rig.ask(Wanted {
        voices: vec![Voice {
            speakers: vec!["wireless".to_string()],
            ..Voice::new("couch", "pad", true)
        }],
        pads: pads(),
        feeds: BTreeMap::from([("wireless".to_string(), feed)]),
        attempt: 1,
        fed_from: None,
    });
    let has_sound = Said::On {
        cards: BTreeMap::from([("wired".to_string(), true), ("wireless".to_string(), true)]),
    };
    while rig.said() != has_sound {}
    tone(&rig, Tone::Sink("ctrlassist_output.couch.pad".to_string()));
    rig.until("the tone to be carried", |_| heard.load(Ordering::Relaxed));

    // One for a sink that isn't there, or a pad with no card, is given up.
    tone(&rig, Tone::Sink("ctrlassist_output.nothing".to_string()));
    tone(&rig, Tone::Card(PathBuf::from("/dev/input/event8")));

    // A pad on USB is played it into the sink of its sound card, found by
    // the card's number: here a stand-in that says it is card 7's.
    let made = rig
        .command("pw-cli")
        .args(["create-node", "adapter"])
        .arg("{ factory.name=support.null-audio-sink node.name=card-seven media.class=Audio/Sink audio.position=[FL,FR,RL,RR] alsa.card=7 object.linger=true }")
        .status()
        .unwrap();
    assert!(made.success());
    std::fs::create_dir_all(rig.rigged.usb.join("1-1:1.0/sound/card7")).unwrap();
    let sysfs = std::fs::canonicalize(rig.dir.path()).unwrap().join("sys");
    let card = tone::card_of(Path::new("/dev/input/event8"), &sysfs);
    assert_eq!(card, Some(7));
    let sound = tone::made();
    rig.until("card 7's sink", |_| {
        tone::into_sink(&socket, None, Some(7), &sound).is_ok()
    });
    let lost = tone::into_sink(&socket, None, Some(9), &sound).unwrap_err();
    assert!(
        lost.to_string().contains("no sink is of sound card 9"),
        "{lost}"
    );
    assert!(tone::into_sink(&socket, None, None, &sound).is_err());
    tone(&rig, Tone::Card(PathBuf::from("/dev/input/event8")));
}

/// The two pads: one on USB, with a card, and one that isn't.
fn pads() -> BTreeMap<String, PathBuf> {
    BTreeMap::from([
        ("wired".to_string(), PathBuf::from("/dev/input/event8")),
        ("wireless".to_string(), PathBuf::from("/dev/input/event9")),
    ])
}

/// On, with the one pad of the two that has a card.
fn on() -> Said {
    Said::On {
        cards: BTreeMap::from([("wired".to_string(), true), ("wireless".to_string(), false)]),
    }
}

const HEARD: [&str; 2] = [
    "ctrlassist_output.couch.pad:monitor_FL > stand-in-sink:playback_FL",
    "ctrlassist_output.couch.pad:monitor_FR > stand-in-sink:playback_FR",
];

#[test]
fn a_virtual_pad_s_audio_is_made_joined_and_taken_away() {
    if !can_run_pipewire("a_virtual_pad_s_audio_is_made_joined_and_taken_away") {
        return;
    }
    let mut rig = Rig::new();
    rig.start_server();
    rig.want(1, &["wired", "wireless"], &[]);
    assert_eq!(rig.said(), on());
    rig.until_linked(&HEARD);
    assert_eq!(
        rig.made().0,
        BTreeSet::from([
            "Audio/Sink CtrlAssist couch".to_string(),
            "Audio/Source/Virtual CtrlAssist couch".to_string(),
        ])
    );
    // A switch moved: the nodes stay, so a game goes on playing. The
    // stand-in has one port: PipeWire gives its null sink no more where
    // it is classed as a card's source is.
    rig.want(1, &[], &["wired"]);
    rig.until_linked(&["stand-in-source:capture_FR > ctrlassist_input.couch.pad:input_FR"]);
    assert_eq!(rig.made().0.len(), 2);
    // And back, over and over: what is unmade leaves nothing behind.
    for _ in 0..10 {
        rig.want(1, &["wired"], &[]);
        rig.until_linked(&HEARD);
        rig.want(1, &[], &[]);
        rig.until_linked(&[]);
    }
    // What a game plays for the actuators, where a rumble would go.
    let mut felt = Voice::new("couch", "pad", true);
    felt.haptics = vec!["wired".to_string()];
    rig.ask(Wanted {
        voices: vec![felt],
        pads: pads(),
        feeds: BTreeMap::new(),
        attempt: 1,
        fed_from: None,
    });
    rig.until_linked(&[
        "ctrlassist_output.couch.pad:monitor_RL > stand-in-sink:playback_RL",
        "ctrlassist_output.couch.pad:monitor_RR > stand-in-sink:playback_RR",
    ]);
    // The setup stopped.
    rig.ask(Wanted::default());
    assert_eq!(rig.said(), Said::Idle);
    rig.until("nothing of ours", |rig| rig.made().0.is_empty());
}

/// Whoever goes, the server or the session manager alone, everything is
/// there again once both are.
#[test]
fn what_went_with_the_server_or_its_manager_is_made_again() {
    if !can_run_pipewire("what_went_with_the_server_or_its_manager_is_made_again") {
        return;
    }
    let mut rig = Rig::new();
    // Wanted before there is a server at all.
    rig.want(1, &["wired"], &[]);
    let Said::Off(why) = rig.said() else {
        panic!("there is no server yet");
    };
    assert!(why.starts_with("PipeWire can't be reached"), "{why}");
    rig.start_server();
    // The stand-ins have no part in whether a card is there.
    assert_eq!(rig.said(), on());
    rig.until_linked(&HEARD);

    rig.manager = None;
    rig.start_manager();
    rig.until("the links made by the new manager's ports", |rig| {
        rig.made().1.len() == HEARD.len()
    });

    rig.manager = None;
    rig.server = None;
    assert_eq!(rig.said(), Said::Off("PipeWire went away".to_string()));
    rig.start_server();
    while rig.said() != on() {}
    rig.until_linked(&HEARD);
}

/// A panic in the client's callbacks, which run under an event loop in C,
/// neither ends the process nor is met again until a setup with audio
/// starts or changes.
#[test]
fn a_client_that_panics_is_left_off_until_a_setup_changes() {
    if !can_run_pipewire("a_client_that_panics_is_left_off_until_a_setup_changes") {
        return;
    }
    let mut rig = Rig::new();
    rig.start_server();
    rig.rigged.panic.store(true, Ordering::Relaxed);
    rig.want(1, &["wired"], &[]);
    assert_eq!(
        rig.said(),
        Said::Off("the PipeWire client failed: told to by the test".to_string())
    );
    rig.until("nothing of ours", |rig| rig.made().0.is_empty());
    // A switch moved.
    rig.want(1, &[], &["wired"]);
    rig.want(1, &["wired"], &[]);
    // A setup started.
    rig.want(2, &["wired"], &[]);
    assert_eq!(rig.said(), on(), "and nothing said between");
    rig.until_linked(&HEARD);
}

/// The connection is closed whole each time: a daemon that runs for
/// weeks, its setups started and stopped, keeps no descriptor of them.
#[test]
fn a_setup_started_and_stopped_over_and_over_keeps_nothing_open() {
    if !can_run_pipewire("a_setup_started_and_stopped_over_and_over_keeps_nothing_open") {
        return;
    }
    let clients = |rig: &Rig| {
        rig.dump()
            .iter()
            .filter(|object| object["type"] == "PipeWire:Interface:Client")
            .filter(|client| client["info"]["props"]["application.name"] == "CtrlAssist")
            .count()
    };
    let mut rig = Rig::new();
    rig.start_server();
    for attempt in 1..=10 {
        rig.want(attempt, &["wired"], &[]);
        assert_eq!(rig.said(), on());
        assert_eq!(clients(&rig), 1);
        rig.ask(Wanted::default());
        assert_eq!(rig.said(), Said::Idle);
        rig.until("the connection closed", |rig| clients(rig) == 0);
    }
}

/// A pad unplugged takes its links with it, and PipeWire may have done so
/// before it is asked to: that it knows no such link is no lost
/// connection, which would take every virtual pad's sound from its game.
#[test]
fn a_pad_unplugged_costs_no_other_pad_its_sound() {
    if !can_run_pipewire("a_pad_unplugged_costs_no_other_pad_its_sound") {
        return;
    }
    let mut rig = Rig::new();
    rig.start_server();
    rig.want(1, &["wired"], &[]);
    assert_eq!(rig.said(), on());
    let sink = |rig: &Rig| {
        let dump = rig.dump();
        dump.iter()
            .find(|object| object["info"]["props"]["node.name"] == "ctrlassist_output.couch.pad")
            .map(|node| node["info"]["props"]["object.serial"].to_string())
    };
    rig.until_linked(&HEARD);
    let made = sink(&rig);
    assert!(made.is_some());
    rig.rigged.late.store(true, Ordering::Relaxed);
    for _ in 0..5 {
        let gone = rig
            .command("pw-cli")
            .args(["destroy", "stand-in-sink"])
            .status()
            .unwrap();
        assert!(gone.success());
        rig.until_linked(&[]);
        rig.make_stand_in("stand-in-sink", "Audio/Sink", "[FL,FR,RL,RR]");
        rig.until_linked(&HEARD);
    }
    assert_eq!(sink(&rig), made, "the same sink all along");
    assert!(rig.said.try_recv().is_err(), "and nothing to say of it");
}

/// The daemon stops whatever the thread is doing.
#[test]
fn the_thread_ends_when_it_is_dropped() {
    let mut rig = Rig::new();
    rig.thread = None;
    if !can_run_pipewire("the_thread_ends_when_it_is_dropped") {
        return;
    }
    let mut rig = Rig::new();
    rig.want(1, &["wired"], &[]);
    assert!(matches!(rig.said(), Said::Off(_)));
    rig.thread = None;

    let mut rig = Rig::new();
    rig.start_server();
    rig.want(1, &["wired"], &[]);
    assert_eq!(rig.said(), on());
    rig.thread = None;
    rig.until("nothing of ours", |rig| rig.made().0.is_empty());
}

/// Where PipeWire's own clients look for the server.
#[test]
fn the_server_is_looked_for_where_pipewire_s_own_clients_look() {
    let socket = |remote: Option<&str>, runtime: Option<&str>| {
        server_socket(remote.map(OsString::from), runtime.map(OsString::from))
    };
    let run = Some("/run/user/1000");
    let path = |path: &str| Some(PathBuf::from(path));
    assert_eq!(socket(None, run), path("/run/user/1000/pipewire-0"));
    assert_eq!(socket(Some(""), run), path("/run/user/1000/pipewire-0"));
    assert_eq!(socket(Some("other"), run), path("/run/user/1000/other"));
    assert_eq!(socket(Some("/srv/pw"), None), path("/srv/pw"));
    assert_eq!(socket(None, None), None);
    assert_eq!(socket(None, Some("")), None);
}

/// A connection made after the socket's file and before the server
/// listens on it is refused. The second socket, made after the first one
/// listens, has it tried again.
#[test]
fn either_of_the_server_s_sockets_made_says_it_may_be_back() {
    let dir = tempfile::tempdir().unwrap();
    let watch = ServerWatch::new(&dir.path().join("pipewire-0")).unwrap();
    let make = |name: &str| std::fs::write(Path::new(dir.path()).join(name), "").unwrap();
    assert!(!watch.heard());
    make("pulse");
    assert!(!watch.heard());
    make("pipewire-0");
    assert!(watch.heard());
    assert!(!watch.heard(), "once for each");
    make("pipewire-0-manager");
    assert!(watch.heard());
}
