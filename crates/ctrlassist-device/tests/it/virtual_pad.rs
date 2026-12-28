//! Virtual pads, read back through the pad reader and driven by a
//! stand-in for a game.

use std::fs::File;
use std::os::fd::OwnedFd;
use std::path::{Path, PathBuf};

use ctrlassist_core::{Effect, FeedbackError, Level, PadState, gamepad};
use ctrlassist_device::{Identity, Pad, Request, VirtualPad, Writes};
use evdev::{Device, FFEffectData, FFEffectKind, FFReplay, FFTrigger};
use rustix::event::{PollFd, PollFlags, poll};

use crate::{can_make_pads, read_until};

/// A virtual pad and a reader on its event node, which udev has finished
/// with by the time the pad is made.
fn pair(identity: Identity) -> (VirtualPad, Pad) {
    let sink = VirtualPad::create(identity).unwrap();
    let node = sink.event_node().to_path_buf();
    let fd: OwnedFd = File::open(node).unwrap().into();
    (sink, Pad::from_fd(fd).unwrap())
}

pub(crate) fn rumble(strong: u16, weak: u16, length: u16, delay: u16) -> FFEffectData {
    FFEffectData {
        direction: 0,
        trigger: FFTrigger::default(),
        replay: FFReplay { length, delay },
        kind: FFEffectKind::Rumble {
            strong_magnitude: strong,
            weak_magnitude: weak,
        },
    }
}

/// Serves the virtual pad until `game` has finished, answering each
/// request with `answer`, and returns the requests in order.
fn serve_while<T: Send + 'static>(
    sink: &mut VirtualPad,
    game: impl FnOnce() -> T + Send + 'static,
    mut answer: impl FnMut(Request) -> Result<(), FeedbackError>,
) -> (Vec<Request>, T) {
    let game = std::thread::spawn(game);
    let mut requests = Vec::new();
    while !game.is_finished() {
        let mut fds = [PollFd::new(&*sink, PollFlags::IN)];
        // The game's exit isn't a readable event, so look up now and then.
        let wait = rustix::event::Timespec {
            tv_sec: 0,
            tv_nsec: 20_000_000,
        };
        let _ = poll(&mut fds, Some(&wait));
        sink.serve(|request| {
            requests.push(request);
            answer(request)
        })
        .unwrap();
    }
    let outcome = game.join().unwrap();
    sink.serve(|request| {
        requests.push(request);
        answer(request)
    })
    .unwrap();
    (requests, outcome)
}

/// Serves the virtual pad, noting each request in `requests`, until
/// `enough` says the requests so far are what was waited for, or gives
/// up after a bounded number of waits so that a failing test ends.
fn serve_until(
    sink: &mut VirtualPad,
    requests: &mut Vec<Request>,
    enough: impl Fn(&[Request]) -> bool,
) {
    for _ in 0..400 {
        if enough(requests) {
            return;
        }
        let mut fds = [PollFd::new(&*sink, PollFlags::IN)];
        let wait = rustix::event::Timespec {
            tv_sec: 0,
            tv_nsec: 10_000_000,
        };
        let _ = poll(&mut fds, Some(&wait));
        sink.serve(|request| {
            requests.push(request);
            Ok(())
        })
        .unwrap();
    }
}

/// What the kernel has at `node`, as `opened` and sysfs say it, and what
/// is beside it under the same parent: for a failure's message.
fn what_is_at(node: &Path, opened: &Device) -> String {
    let event = node.file_name().unwrap_or_default().to_string_lossy();
    let input = PathBuf::from(format!("/sys/class/input/{event}/device"));
    let read_at = |input: &Path, file: &str| {
        std::fs::read_to_string(input.join(file))
            .map_or_else(|error| error.to_string(), |text| text.trim().to_string())
    };
    let read = |file: &str| read_at(&input, file);
    let driver = std::fs::read_link(input.join("device/driver")).map_or_else(
        |error| error.to_string(),
        |link| {
            link.file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned()
        },
    );
    // Where the node's input device really is, which says which of a
    // driver's input devices it is and under which parent.
    let place = std::fs::canonicalize(&input).map_or_else(
        |error| error.to_string(),
        |place| place.display().to_string(),
    );
    // Every input device under the same parent, with the nodes it has.
    let beside = std::fs::read_dir(input.join("device/input")).map_or_else(
        |error| error.to_string(),
        |inputs| {
            let mut beside: Vec<String> = inputs
                .filter_map(Result::ok)
                .map(|entry| {
                    let at = entry.path();
                    let mut nodes: Vec<String> = std::fs::read_dir(&at)
                        .into_iter()
                        .flatten()
                        .filter_map(Result::ok)
                        .map(|node| node.file_name().to_string_lossy().into_owned())
                        .filter(|name| name.starts_with("event") || name.starts_with("js"))
                        .collect();
                    nodes.sort();
                    format!(
                        "{} {:?} ev {} ff {} nodes {nodes:?}",
                        entry.file_name().to_string_lossy(),
                        read_at(&at, "name"),
                        read_at(&at, "capabilities/ev"),
                        read_at(&at, "capabilities/ff"),
                    )
                })
                .collect();
            beside.sort();
            beside.join("; ")
        },
    );
    format!(
        "opened as {:?} with force feedback {:?}; sysfs has it at {place}, name {:?}, uniq {:?}, ev bits {:?}, ff bits {:?}, driver {driver:?}; under the same parent: {beside}; {}",
        opened.name(),
        opened.supported_ff(),
        read("name"),
        read("uniq"),
        read("capabilities/ev"),
        read("capabilities/ff"),
        ctrlassist_test::playstation_driver_build().evidence,
    )
}

pub(crate) fn game_opens(node: &Path) -> Device {
    // A game writes to the node to play effects.
    Device::open(node).unwrap()
}

#[test]
fn what_is_written_reads_back_the_same_on_every_gamepad_control() {
    if !can_make_pads("what_is_written_reads_back_the_same_on_every_gamepad_control") {
        return;
    }
    for identity in [Identity::Generic, Identity::Xbox] {
        let (mut sink, mut reader) = pair(identity);
        // In two writes: the kernel ends a report frame itself once it
        // holds about as many changes as the pad has axes, so one frame
        // can't carry every control at once.
        let buttons = PadState::NEUTRAL
            .with(gamepad::SOUTH, 1.0)
            .with(gamepad::EAST, 1.0)
            .with(gamepad::NORTH, 1.0)
            .with(gamepad::WEST, 1.0)
            .with(gamepad::LEFT_BUMPER, 1.0)
            .with(gamepad::RIGHT_BUMPER, 1.0)
            .with(gamepad::SELECT, 1.0)
            .with(gamepad::START, 1.0)
            .with(gamepad::MODE, 1.0)
            .with(gamepad::LEFT_THUMB, 1.0)
            .with(gamepad::RIGHT_THUMB, 1.0);
        sink.write(&buttons).unwrap();
        let frames = read_until(&mut reader, |frames| !frames.is_empty());
        assert_eq!(frames, [buttons], "{identity:?}: one write is one frame");

        let everything = buttons
            .with(gamepad::DPAD_UP, 1.0)
            .with(gamepad::DPAD_RIGHT, 1.0)
            .with(gamepad::LEFT_X, 1.0)
            .with(gamepad::LEFT_Y, -1.0)
            .with(gamepad::RIGHT_X, -1.0)
            .with(gamepad::RIGHT_Y, 1.0)
            .with(gamepad::LEFT_TRIGGER, 1.0)
            .with(gamepad::RIGHT_TRIGGER, 1.0);
        sink.write(&everything).unwrap();
        let frames = read_until(&mut reader, |frames| !frames.is_empty());
        assert_eq!(frames, [everything], "{identity:?}");

        // Back to rest, in the same two steps: every control returns to
        // exactly zero.
        sink.write(&buttons).unwrap();
        sink.write(&PadState::NEUTRAL).unwrap();
        let frames = read_until(&mut reader, |frames| frames.len() >= 2);
        assert_eq!(frames, [buttons, PadState::NEUTRAL], "{identity:?}");

        // Writing what it already holds sends nothing, so the next real
        // change is the next frame.
        sink.write(&PadState::NEUTRAL).unwrap();
        sink.write(&PadState::NEUTRAL.with(gamepad::SOUTH, 1.0))
            .unwrap();
        let frames = read_until(&mut reader, |frames| !frames.is_empty());
        assert_eq!(
            frames,
            [PadState::NEUTRAL.with(gamepad::SOUTH, 1.0)],
            "{identity:?}"
        );

        // The two upper face buttons apart: written together, one read
        // as the other would go unseen.
        sink.write(&PadState::NEUTRAL).unwrap();
        let frames = read_until(&mut reader, |frames| !frames.is_empty());
        assert_eq!(frames, [PadState::NEUTRAL], "{identity:?}");
        for control in [gamepad::NORTH, gamepad::WEST] {
            let alone = PadState::NEUTRAL.with(control, 1.0);
            sink.write(&alone).unwrap();
            let frames = read_until(&mut reader, |frames| !frames.is_empty());
            assert_eq!(frames, [alone], "{identity:?}");
            sink.write(&PadState::NEUTRAL).unwrap();
            let frames = read_until(&mut reader, |frames| !frames.is_empty());
            assert_eq!(frames, [PadState::NEUTRAL], "{identity:?}");
        }
    }
}

/// The key codes held on a pad's node, as the kernel says them to any
/// program that asks: what a game reads, with no table of this
/// workspace's in between.
fn held_keys(game: &Device) -> Vec<u16> {
    game.get_key_state()
        .unwrap()
        .iter()
        .map(evdev::KeyCode::code)
        .collect()
}

/// A game reads a virtual pad made through uinput as it reads an Xbox
/// pad: the code the kernel calls `BTN_X` for the west button, and
/// `BTN_Y` for the north one.
#[test]
fn a_uinput_virtual_pad_s_upper_face_buttons_are_written_by_label() {
    if !can_make_pads("a_uinput_virtual_pad_s_upper_face_buttons_are_written_by_label") {
        return;
    }
    for identity in [Identity::Generic, Identity::Xbox] {
        let (mut sink, mut reader) = pair(identity);
        let game = game_opens(sink.event_node());
        for (control, code) in [(gamepad::WEST, 0x133), (gamepad::NORTH, 0x134)] {
            let alone = PadState::NEUTRAL.with(control, 1.0);
            sink.write(&alone).unwrap();
            assert_eq!(held_keys(&game), [code], "{identity:?}, {control:?}");
            // And read back as the one button, the other at rest.
            let frames = read_until(&mut reader, |frames| !frames.is_empty());
            assert_eq!(frames, [alone], "{identity:?}, {control:?}");
            sink.write(&PadState::NEUTRAL).unwrap();
            assert_eq!(held_keys(&game), [0u16; 0], "{identity:?}, {control:?}");
            let frames = read_until(&mut reader, |frames| !frames.is_empty());
            assert_eq!(frames, [PadState::NEUTRAL], "{identity:?}, {control:?}");
        }
    }
}

/// A virtual DualSense's report is turned into key codes by the kernel's
/// PlayStation driver, by position: `BTN_NORTH` for the north button and
/// `BTN_WEST` for the west one, which is how the pad is read back.
#[test]
fn a_virtual_dualsense_s_upper_face_buttons_are_reported_by_position() {
    const TEST: &str = "a_virtual_dualsense_s_upper_face_buttons_are_reported_by_position";
    if !ctrlassist_test::can_make_hid_pads(TEST) {
        return;
    }
    let data = ctrlassist_test::synthetic_dualsense(true);
    let address = ctrlassist_device::own_address(0x7e_5703);
    let mut sink = VirtualPad::dualsense(&data, address, false).unwrap();
    let game = game_opens(sink.event_node());
    let fd: OwnedFd = File::open(sink.event_node()).unwrap().into();
    let mut reader = Pad::from_fd(fd).unwrap();
    for (control, other, code) in [
        (gamepad::NORTH, gamepad::WEST, 0x133),
        (gamepad::WEST, gamepad::NORTH, 0x134),
    ] {
        sink.write(&PadState::NEUTRAL.with(control, 1.0)).unwrap();
        let frames = read_until(&mut reader, |frames| {
            frames.last().is_some_and(|state| state.get(control) > 0.0)
        });
        let read = frames.last().unwrap();
        assert!(read.get(control) > 0.0, "{control:?} in {frames:?}");
        assert!(read.get(other) <= 0.0, "{other:?} in {read:?}");
        assert_eq!(held_keys(&game), [code], "{control:?}");
        sink.write(&PadState::NEUTRAL).unwrap();
        let frames = read_until(&mut reader, |frames| {
            frames.last().is_some_and(|state| state.get(control) <= 0.0)
        });
        assert!(
            frames.last().is_some_and(|state| state.get(control) <= 0.0),
            "{control:?} let go: {frames:?}"
        );
    }
}

#[test]
fn a_virtual_pad_is_marked_as_our_own_output_and_other_pads_are_not() {
    if !can_make_pads("a_virtual_pad_is_marked_as_our_own_output_and_other_pads_are_not") {
        return;
    }
    let (_first, reader) = pair(Identity::Generic);
    assert!(reader.is_own_output());
    let (_second, other) = pair(Identity::Xbox);
    assert!(other.is_own_output());
    // Each carries the process and a count of its own.
    let port = |pad: &Pad| pad.identifiers().port.clone().unwrap();
    assert!(port(&reader).starts_with(&format!("ctrlassist/virtual/{}/", std::process::id())));
    assert_ne!(port(&reader), port(&other));

    let fake = ctrlassist_test::FakePad::new("Not Ours", 0x1209, 0x5eed).unwrap();
    let fd: OwnedFd = File::open(fake.event_node()).unwrap().into();
    assert!(!Pad::from_fd(fd).unwrap().is_own_output());
}

/// A virtual pad is returned once udev has finished with its node, so
/// the node opens at once, with nothing waited for in between. Made a few
/// times over, since a pad handed out too early is refused only when udev
/// is slower than whoever opens it.
#[test]
fn a_virtual_pad_s_node_opens_the_moment_the_pad_is_made() {
    if !can_make_pads("a_virtual_pad_s_node_opens_the_moment_the_pad_is_made") {
        return;
    }
    for _ in 0..5 {
        let sink = VirtualPad::create(Identity::Xbox).unwrap();
        let fd: OwnedFd = File::open(sink.event_node()).unwrap().into();
        assert!(Pad::from_fd(fd).unwrap().is_own_output());
    }
}

#[test]
fn each_identity_reports_its_own_name_and_numbers() {
    if !can_make_pads("each_identity_reports_its_own_name_and_numbers") {
        return;
    }
    let (sink, reader) = pair(Identity::Xbox);
    assert_eq!(sink.identity(), Identity::Xbox);
    let ids = reader.identifiers();
    assert_eq!(ids.name, Identity::Xbox.name());
    assert_eq!((ids.vendor, ids.product), Identity::Xbox.model());
    assert_eq!((ids.bus, ids.vendor, ids.product), (3, 0x045e, 0x0b12));

    let (_sink, reader) = pair(Identity::Generic);
    let ids = reader.identifiers();
    assert_eq!(ids.name, "CtrlAssist Virtual Pad");
    assert_eq!((ids.vendor, ids.product), (0x1234, 0x5678));
}

#[test]
fn a_game_s_rumble_requests_arrive_in_order_with_what_it_asked() {
    if !can_make_pads("a_game_s_rumble_requests_arrive_in_order_with_what_it_asked") {
        return;
    }
    let mut sink = VirtualPad::create(Identity::Generic).unwrap();
    let node = sink.event_node().to_path_buf();

    let game = move || {
        let mut pad = game_opens(&node);
        let mut effect = pad
            .upload_ff_effect(rumble(0x8000, 0x4000, 250, 10))
            .unwrap();
        let id = effect.id();
        pad.set_ff_gain(0x7fff).unwrap();
        effect.play(3).unwrap();
        effect.stop().unwrap();
        // Dropping the effect erases it.
        drop(effect);
        id
    };
    let (requests, id) = serve_while(&mut sink, game, |_| Ok(()));
    let id = i16::try_from(id).unwrap();
    let effect = Effect {
        strong: 0x8000,
        weak: 0x4000,
        length_ms: 250,
        delay_ms: 10,
    };
    assert_eq!(
        requests,
        [
            Request::Upload { id, effect },
            Request::Gain(0x7fff),
            Request::Play { id, count: 3 },
            Request::Play { id, count: 0 },
            // The kernel stops an effect itself before erasing it.
            Request::Play { id, count: 0 },
            Request::Erase { id },
        ]
    );
}

#[test]
fn an_upload_that_is_refused_fails_in_the_game_and_does_not_hang_it() {
    if !can_make_pads("an_upload_that_is_refused_fails_in_the_game_and_does_not_hang_it") {
        return;
    }
    let mut sink = VirtualPad::create(Identity::Generic).unwrap();
    let node = sink.event_node().to_path_buf();

    let game = move || {
        let mut pad = game_opens(&node);
        pad.upload_ff_effect(rumble(1, 1, 0, 0))
            .map(|_| ())
            .map_err(|error| error.raw_os_error())
    };
    let (requests, outcome) = serve_while(&mut sink, game, |_| Err(FeedbackError::Full));
    assert_eq!(requests.len(), 1);
    // Out of space, as a real pad with no free effect answers.
    assert_eq!(outcome, Err(Some(28)));
}

/// A pad opened for writing as well, as the hiding service opens them,
/// once udev has given the seat its node: a pad just made isn't this
/// user's to open until then.
pub(crate) fn writable(node: &Path) -> Pad {
    assert!(
        ctrlassist_test::may_open_once_udev_is_done(node, true),
        "{} isn't this user's to open",
        node.display()
    );
    let fd: OwnedFd = File::options()
        .read(true)
        .write(true)
        .open(node)
        .unwrap()
        .into();
    Pad::from_fd(fd).unwrap()
}

#[test]
fn a_rumble_level_is_one_endless_effect_updated_in_place_and_stopped_at_zero() {
    if !can_make_pads("a_rumble_level_is_one_endless_effect_updated_in_place_and_stopped_at_zero") {
        return;
    }
    // A virtual pad stands in for a real pad with motors: it reports what
    // it is asked, as a real pad's driver would be.
    let mut motors = VirtualPad::create(Identity::Generic).unwrap();
    let node = motors.event_node().to_path_buf();

    // Opening the pad uploads its effect, which the stand-in answers.
    let opening = move || writable(&node);
    let (mut requests, mut pad) = serve_while(&mut motors, opening, |_| Ok(()));
    assert!(pad.can_rumble());
    // A thread of the pad's own sends it each level, and a newer level
    // takes the place of one not yet sent: each is waited for here, so
    // that each is sent.
    let first = Level {
        strong: 0x8000,
        weak: 0,
    };
    let second = Level {
        strong: 0x2000,
        weak: 0xffff,
    };
    pad.rumble(first).unwrap();
    // The same level again asks the pad for nothing.
    pad.rumble(first).unwrap();
    serve_until(&mut motors, &mut requests, |requests| requests.len() >= 3);
    pad.rumble(second).unwrap();
    serve_until(&mut motors, &mut requests, |requests| requests.len() >= 5);
    pad.rumble(Level::default()).unwrap();
    serve_until(&mut motors, &mut requests, |requests| requests.len() >= 6);
    // Dropped, the pad has its effect erased by that thread, which the
    // dropping doesn't wait for.
    drop(pad);
    serve_until(&mut motors, &mut requests, |requests| {
        requests.last() == Some(&Request::Erase { id: 0 })
    });
    let endless = |strong, weak| Effect {
        strong,
        weak,
        length_ms: 0,
        delay_ms: 0,
    };
    assert_eq!(
        requests,
        [
            // Uploaded at rest as the pad is opened, so that the thread
            // that rumbles it only ever updates it.
            Request::Upload {
                id: 0,
                effect: endless(0, 0)
            },
            Request::Upload {
                id: 0,
                effect: endless(0x8000, 0)
            },
            Request::Play { id: 0, count: 1 },
            // The second level takes the first's place: one slot, and no
            // gap between them.
            Request::Upload {
                id: 0,
                effect: endless(0x2000, 0xffff)
            },
            Request::Play { id: 0, count: 1 },
            // Zero stops it, and it stays until the pad is dropped.
            Request::Play { id: 0, count: 0 },
            Request::Play { id: 0, count: 0 },
            Request::Erase { id: 0 },
        ]
    );
}

#[test]
fn a_pad_without_motors_ignores_rumble() {
    if !can_make_pads("a_pad_without_motors_ignores_rumble") {
        return;
    }
    let fake = ctrlassist_test::FakePad::new("No Motors", 0x1209, 0x5eed).unwrap();
    let mut pad = writable(fake.event_node());
    assert!(!pad.can_rumble());
    pad.rumble(Level { strong: 1, weak: 1 }).unwrap();
}

/// A virtual DualSense is returned once udev has announced the driver's
/// binding of it, which udev does after every node the driver made as it
/// bound: its raw node, which a game reads, opens at once like its event
/// node. Made a few times over, as a pad handed out too early is
/// refused only when udev is the slower.
#[test]
fn a_virtual_dualsense_s_nodes_open_the_moment_the_pad_is_made() {
    const TEST: &str = "a_virtual_dualsense_s_nodes_open_the_moment_the_pad_is_made";
    if !ctrlassist_test::can_make_hid_pads(TEST) {
        return;
    }
    let data = ctrlassist_test::synthetic_dualsense(true);
    for number in 0..3 {
        let address = ctrlassist_device::own_address(0x7e_5c00 + number);
        let sink = VirtualPad::dualsense(&data, address, false).unwrap();
        let fd: OwnedFd = File::open(sink.event_node()).unwrap().into();
        assert!(Pad::from_fd(fd).unwrap().is_own_output());
        let raw = ctrlassist_test::raw_node_of(sink.event_node()).unwrap();
        if !ctrlassist_test::can_open_raw(TEST, &raw, false) {
            return;
        }
    }
}

/// The identities made through uhid aren't made through uinput: each is
/// refused there before anything is opened, saying what it is made from.
/// Needs no device.
#[test]
fn a_pad_made_through_uhid_is_refused_through_uinput() {
    for (identity, from) in [
        (Identity::DualSense, "copied data"),
        (Identity::SteamController, "a serial of its own"),
    ] {
        let Err(refused) = VirtualPad::create(identity) else {
            panic!("{identity:?} was made through uinput");
        };
        assert_eq!(refused.kind(), std::io::ErrorKind::InvalidInput);
        assert!(
            refused.to_string().contains(from),
            "{identity:?}: {refused}"
        );
    }
}

/// A virtual DualSense is bound by the kernel's PlayStation driver as a
/// real one is: what is written reads back through the driver's own pad,
/// and a game's rumble comes back as levels, whichever way the driver
/// marks it for the pad's firmware. The rumble is left out where the
/// kernel's driver was built without it, which the kernel says and not
/// the pad.
#[test]
fn a_virtual_dualsense_is_a_dualsense_to_the_kernel_s_driver() {
    const TEST: &str = "a_virtual_dualsense_is_a_dualsense_to_the_kernel_s_driver";
    if !ctrlassist_test::can_make_hid_pads(TEST) {
        return;
    }
    let rumbles = ctrlassist_test::can_rumble_dualsense(TEST);
    // Made from a copied pad's data and nothing else.
    assert!(VirtualPad::create(Identity::DualSense).is_err());
    for (newer, last) in [(false, 0x01u32), (true, 0x02)] {
        let data = ctrlassist_test::synthetic_dualsense(newer);
        let address = ctrlassist_device::own_address(0x7e_5700 + last);
        let mut sink = VirtualPad::dualsense(&data, address, false).unwrap();
        assert_eq!(sink.identity(), Identity::DualSense);
        let node = sink.event_node().to_path_buf();
        let fd: OwnedFd = File::open(&node).unwrap().into();
        let mut reader = Pad::from_fd(fd).unwrap();
        let identifiers = reader.identifiers().clone();
        assert_eq!(
            (identifiers.vendor, identifiers.product),
            Identity::DualSense.model()
        );
        assert_eq!(
            identifiers.address.as_deref(),
            Some(format!("02:ca:55:7e:57:{last:02x}").as_str()),
            "the driver names the pad by the address it was told"
        );
        assert!(reader.is_own_output(), "{identifiers:?}");

        let held = PadState::NEUTRAL
            .with(gamepad::SOUTH, 1.0)
            .with(gamepad::NORTH, 1.0)
            .with(gamepad::LEFT_BUMPER, 1.0)
            .with(gamepad::START, 1.0)
            .with(gamepad::MODE, 1.0)
            .with(gamepad::RIGHT_THUMB, 1.0)
            .with(gamepad::DPAD_UP, 1.0)
            .with(gamepad::DPAD_RIGHT, 1.0)
            .with(gamepad::LEFT_X, 1.0)
            .with(gamepad::RIGHT_Y, -1.0)
            .with(gamepad::RIGHT_TRIGGER, 1.0);
        sink.write(&held).unwrap();
        let arrived = |frames: &[PadState]| {
            frames.last().is_some_and(|state| {
                state.get(gamepad::SOUTH) > 0.0 && state.get(gamepad::RIGHT_TRIGGER) > 0.99
            })
        };
        let frames = read_until(&mut reader, arrived);
        let read = *frames.last().unwrap();
        for control in [
            gamepad::SOUTH,
            gamepad::NORTH,
            gamepad::LEFT_BUMPER,
            gamepad::START,
            gamepad::MODE,
            gamepad::RIGHT_THUMB,
            gamepad::DPAD_UP,
            gamepad::DPAD_RIGHT,
            gamepad::LEFT_X,
            gamepad::RIGHT_TRIGGER,
        ] {
            assert!(read.get(control) > 0.99, "{control:?} in {read:?}");
        }
        assert!(read.get(gamepad::RIGHT_Y) < -0.99, "{read:?}");
        for control in [
            gamepad::EAST,
            gamepad::WEST,
            gamepad::DPAD_DOWN,
            gamepad::SELECT,
        ] {
            assert!(read.get(control) <= 0.0, "{control:?} in {read:?}");
        }
        assert!(
            read.get(gamepad::LEFT_Y).abs() < 0.01,
            "a stick at rest: {read:?}"
        );
        // The same state again is nothing new to send.
        sink.write(&held).unwrap();
        // A second pad with its address is refused by the driver, which
        // is an error and not a wait without end.
        let twice = VirtualPad::dualsense(&data, address, false).unwrap_err();
        assert_eq!(twice.kind(), std::io::ErrorKind::AlreadyExists, "{twice}");

        if !rumbles {
            continue;
        }
        // A game rumbles the pad through the driver, and stops.
        let game = move || {
            let mut pad = game_opens(&node);
            let uploaded = pad.upload_ff_effect(rumble(0x8000, 0x4000, 0, 0));
            // Refused with ENOSYS, which the kernel answers for a node that
            // takes no force feedback, as where the driver was built
            // without it and nothing here said so. What the node was and
            // how the driver was built are said.
            let mut effect = uploaded.unwrap_or_else(|error| {
                panic!(
                    "the upload was refused ({error}) at {}, newer firmware: {newer}: {}",
                    node.display(),
                    what_is_at(&node, &pad)
                )
            });
            effect.play(1).unwrap();
            std::thread::sleep(std::time::Duration::from_millis(200));
            effect.stop().unwrap();
            std::thread::sleep(std::time::Duration::from_millis(200));
        };
        let (mut requests, ()) = serve_while(&mut sink, game, |_| Ok(()));
        // Whatever else has the pad open, as a running Steam does, may
        // ask for its feature reports meanwhile.
        requests.retain(|request| !matches!(request, Request::Feature { .. }));
        let on = Level {
            strong: 0x8080,
            weak: 0x4040,
        };
        assert_eq!(
            requests,
            [Request::Level(on), Request::Level(Level::default())],
            "newer firmware: {newer}"
        );
    }
}

/// The player LEDs the kernel's driver shows on the DualSense at `event`,
/// one bit each, the first lowest, as its LED devices say.
fn players_shown(event: &Path) -> u8 {
    let name = event.file_name().unwrap_or_default();
    let leds = Path::new("/sys/class/input")
        .join(name)
        .join("device/device/leds");
    let mut players = 0u8;
    for entry in std::fs::read_dir(leds).unwrap().flatten() {
        let led = entry.file_name().to_string_lossy().into_owned();
        let Some(player) = led.rsplit_once(":white:player-").map(|(_, n)| n) else {
            continue;
        };
        let player: u8 = player.parse().unwrap();
        let brightness = std::fs::read_to_string(entry.path().join("brightness")).unwrap();
        if brightness.trim() != "0" {
            players |= 1 << (player - 1);
        }
    }
    players
}

/// Whether the kernel's driver gave the pad at `event` a headset jack, an
/// input device of its own beside the pad's, as one that routes the pad's
/// audio by the jack does.
fn has_a_headset_jack(event: &Path) -> bool {
    let name = event.file_name().unwrap_or_default();
    let inputs = Path::new("/sys/class/input")
        .join(name)
        .join("device/device/input");
    std::fs::read_dir(inputs)
        .into_iter()
        .flatten()
        .flatten()
        .any(|input| {
            std::fs::read_to_string(input.path().join("name"))
                .is_ok_and(|name| name.trim_end().ends_with("Headset Jack"))
        })
}

/// A virtual DualSense is handed out once its driver has answered its
/// first report, where the driver answers one: a driver that routes the
/// pad's audio by its headset jack sends the route in answer, marking no
/// rumble, which ends any. Answered later, as a setup first wrote to the
/// pad, the answer could come after a game's rumble and end it. So a
/// game's rumble sent the moment the pad is made lasts through the pad's
/// reports as a setup starts on it, to the game's next report.
#[test]
fn a_game_s_rumble_from_the_moment_a_virtual_dualsense_is_made_is_ended_by_nothing_of_its_driver_s()
{
    use std::io::Write as _;
    const TEST: &str = "a_game_s_rumble_from_the_moment_a_virtual_dualsense_is_made_is_ended_by_nothing_of_its_driver_s";
    if !ctrlassist_test::can_make_hid_pads(TEST) {
        return;
    }
    let data = ctrlassist_test::synthetic_dualsense(true);
    let address = ctrlassist_device::own_address(0x7e_5704);
    let mut sink = VirtualPad::dualsense(&data, address, false).unwrap();
    let raw = ctrlassist_test::raw_node_of(sink.event_node()).unwrap();
    if !ctrlassist_test::can_open_raw(TEST, &raw, true) {
        return;
    }
    if has_a_headset_jack(sink.event_node()) {
        // The last report the pad was sent is the answer, which sets the
        // audio control.
        let answered = sink.last_output().is_some_and(|sent| sent[1] & 0x80 != 0);
        assert!(
            answered,
            "the pad was handed out before its driver answered its first report: {:02x?}",
            sink.last_output()
        );
    }

    // A game rumbles the pad through its raw node, as SDL does.
    let mut game = std::fs::OpenOptions::new().write(true).open(&raw).unwrap();
    let mut report = [0u8; 48];
    report[0] = 0x02;
    (report[1], report[3], report[4]) = (0x03, 0x40, 0x80);
    game.write_all(&report).unwrap();
    let on = Request::Level(Level {
        strong: 0x8080,
        weak: 0x4040,
    });
    let mut requests = Vec::new();
    serve_until(&mut sink, &mut requests, |requests| requests.contains(&on));

    // A setup starts on the pad: its state, and the report it sends when
    // it has sent none for a while.
    sink.write(&PadState::NEUTRAL).unwrap();
    let now = rustix::time::clock_gettime(rustix::time::ClockId::Monotonic);
    let now_ms =
        u64::try_from(now.tv_sec).unwrap() * 1000 + u64::try_from(now.tv_nsec).unwrap() / 1_000_000;
    sink.beat(now_ms).unwrap();

    // The game sets the lightbar, still rumbling.
    report[2] = 0x04;
    (report[45], report[46], report[47]) = (0xff, 0x80, 0x10);
    game.write_all(&report).unwrap();
    for _ in 0..400 {
        if sink
            .last_output()
            .is_some_and(|sent| sent[2] & 0x04 != 0 && sent[45..48] == [0xff, 0x80, 0x10])
        {
            break;
        }
        let mut fds = [PollFd::new(&sink, PollFlags::IN)];
        let wait = rustix::event::Timespec {
            tv_sec: 0,
            tv_nsec: 10_000_000,
        };
        let _ = poll(&mut fds, Some(&wait));
        sink.serve(|request| {
            requests.push(request);
            Ok(())
        })
        .unwrap();
    }
    // Whatever else has the pad open, as a running Steam does, may ask
    // for its feature reports meanwhile.
    requests.retain(|request| !matches!(request, Request::Feature { .. }));
    assert_eq!(requests, [on], "{:02x?}", sink.last_output());
}

/// A virtual DualSense on Bluetooth is bound by the kernel's driver as a
/// pad there, and shows what GE-Proton pairs a pad by: bus 5, Sony's
/// numbers, and its address in `HID_UNIQ`. A game's output report as
/// GE-Proton writes it, Bluetooth `0x31` with a tag, rumbles it; and an
/// audio report `0x32` is handed out as what its actuators play.
#[test]
fn a_virtual_dualsense_on_bluetooth_is_rumbled_and_given_a_game_s_haptics_as_one_there() {
    use std::io::Write as _;
    const TEST: &str =
        "a_virtual_dualsense_on_bluetooth_is_rumbled_and_given_a_game_s_haptics_as_one_there";
    if !ctrlassist_test::can_make_hid_pads(TEST) {
        return;
    }
    let data = ctrlassist_test::synthetic_dualsense(true);
    let address = ctrlassist_device::own_address(0x7e_5705);
    let mut sink = VirtualPad::dualsense(&data, address, true).unwrap();
    let raw = ctrlassist_test::raw_node_of(sink.event_node()).unwrap();
    let uevent = std::fs::read_to_string(
        Path::new("/sys/class/hidraw")
            .join(raw.file_name().unwrap())
            .join("device/uevent"),
    )
    .unwrap();
    assert!(
        uevent.contains("HID_ID=0005:0000054C:00000CE6\n"),
        "{uevent}"
    );
    let [a, b, c, d, e, f] = address;
    let uniq = format!("HID_UNIQ={a:02x}:{b:02x}:{c:02x}:{d:02x}:{e:02x}:{f:02x}\n");
    assert!(uevent.contains(&uniq), "{uevent}");
    if !ctrlassist_test::can_open_raw(TEST, &raw, true) {
        return;
    }

    // A game's rumble, as GE-Proton sends it over Bluetooth: the USB
    // report's settings after a sequence byte and a tag, and a checksum.
    let mut game = std::fs::OpenOptions::new().write(true).open(&raw).unwrap();
    let mut report = [0u8; 78];
    (report[0], report[1], report[2]) = (0x31, 0x10, 0x10);
    (report[3], report[5], report[6]) = (0x03, 0x40, 0x80);
    let checksum = ctrlassist_test::playstation_crc32(0xa2, &report[..74]);
    report[74..].copy_from_slice(&checksum.to_le_bytes());
    game.write_all(&report).unwrap();
    let on = Request::Level(Level {
        strong: 0x8080,
        weak: 0x4040,
    });
    let mut requests = Vec::new();
    serve_until(&mut sink, &mut requests, |requests| requests.contains(&on));

    // A game's haptics, as GE-Proton sends them: 32 frames of the
    // actuators' samples in an audio report.
    let samples: [u8; 64] = std::array::from_fn(|at| if at % 2 == 0 { 0x40 } else { 0xc0 });
    let mut audio = vec![0x32, 0x00, 0x92, 64];
    audio.extend_from_slice(&samples);
    audio.resize(142 - 4, 0);
    let checksum = ctrlassist_test::playstation_crc32(0xa2, &audio);
    audio.extend_from_slice(&checksum.to_le_bytes());
    game.write_all(&audio).unwrap();
    let mut felt = None;
    for _ in 0..400 {
        let mut fds = [PollFd::new(&sink, PollFlags::IN)];
        let wait = rustix::event::Timespec {
            tv_sec: 0,
            tv_nsec: 10_000_000,
        };
        let _ = poll(&mut fds, Some(&wait));
        sink.serve(|request| {
            requests.push(request);
            Ok(())
        })
        .unwrap();
        felt = sink.take_felt();
        if felt.is_some() {
            break;
        }
    }
    assert_eq!(felt, Some(samples.map(|sample| sample as i8)));
}

/// A DualSense given its raw node is sent whole output reports: what is
/// passed to it arrives with the rumble it is at, and its rumble alone
/// arrives marked the way its firmware takes it.
#[test]
fn a_dualsense_with_its_raw_node_is_sent_whole_output_reports() {
    const TEST: &str = "a_dualsense_with_its_raw_node_is_sent_whole_output_reports";
    if !ctrlassist_test::can_make_hid_pads(TEST) {
        return;
    }
    let real = ctrlassist_test::FakeDualSense::new(0x31).unwrap();
    let raw = ctrlassist_test::raw_node_of(real.event_node()).unwrap();
    if !ctrlassist_test::can_open_raw(TEST, &raw, true) {
        return;
    }
    let event: OwnedFd = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(real.event_node())
        .unwrap()
        .into();
    let mut pad = Pad::from_fd(event).unwrap();
    assert!(!pad.takes_output());
    // Something that is no raw node leaves the pad as it was.
    let not_raw: OwnedFd = File::open("/dev/null").unwrap().into();
    assert!(pad.set_raw(not_raw).is_err());
    assert!(!pad.takes_output());
    let raw: OwnedFd = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(raw)
        .unwrap()
        .into();
    pad.set_raw(raw).unwrap();
    assert!(pad.takes_output());

    let arrived = |wanted: &dyn Fn(&[u8]) -> bool| {
        for _ in 0..400 {
            if real.outputs().iter().any(|sent| wanted(sent)) {
                return true;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        false
    };
    let level = Level {
        strong: 0x8000,
        weak: 0x4000,
    };
    pad.rumble(level).unwrap();
    // The stand-in's firmware takes the newer rumble.
    assert!(arrived(&|sent| sent[1] == 0x02
        && sent[39] == 0x04
        && sent[3..5] == [0x40, 0x80]));
    let mut lights = [0u8; 48];
    lights[0] = 0x02;
    (lights[2], lights[45]) = (0x04, 0xee);
    pad.pass(&lights).unwrap();
    assert!(
        arrived(&|sent| sent[45] == 0xee && sent[39] == 0x04 && sent[3..5] == [0x40, 0x80]),
        "the lights arrive with the rumble kept: {:?}",
        real.outputs()
    );
    pad.rumble(Level::default()).unwrap();
    assert!(arrived(&|sent| sent[1] == 0
        && sent[39] == 0
        && sent[45] == 0));
}

/// A DualSense on Bluetooth is sent whole output reports too, as the
/// report it takes there: another number, a sequence number, a tag, the
/// same settings, and a checksum. The kernel's driver writes the pad
/// such reports of its own as it binds, which say what one looks like.
#[test]
fn a_dualsense_on_bluetooth_is_sent_whole_output_reports() {
    const TEST: &str = "a_dualsense_on_bluetooth_is_sent_whole_output_reports";
    if !ctrlassist_test::can_make_hid_pads(TEST) {
        return;
    }
    let real = ctrlassist_test::FakeBluetoothDualSense::new(0x41).unwrap();
    let node = real.event_node().to_path_buf();
    let raw = ctrlassist_test::raw_node_of(&node).unwrap();
    if !ctrlassist_test::can_open_raw(TEST, &raw, true) {
        return;
    }
    let whole = |sent: &[u8]| {
        sent.len() == 78
            && sent[0] == 0x31
            && sent[2] == 0x10
            && sent[74..] == ctrlassist_test::playstation_crc32(0xa2, &sent[..74]).to_le_bytes()
    };
    // The driver's own, from binding the pad: the shape to match. It
    // writes one as it binds the pad, after the pad's node is there, and
    // its worker then writes the lightbar's color and the player LEDs,
    // in one report or two, as late as the machine lets it: the player
    // LEDs are the last thing it sets. Those that came first can't be
    // taken for all of them, or a late one is taken for ours.
    let players = |sent: &Vec<u8>| sent.get(4).is_some_and(|flags| flags & 0x10 != 0);
    let mut theirs = real.outputs();
    for _ in 0..400 {
        if theirs.iter().any(players) {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
        theirs = real.outputs();
    }
    assert!(
        theirs.iter().any(players),
        "the driver set the pad's player LEDs as it bound it: {theirs:?}"
    );
    assert!(theirs.iter().all(|sent| whole(sent)), "{theirs:?}");

    let event: OwnedFd = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(&node)
        .unwrap()
        .into();
    let mut pad = Pad::from_fd(event).unwrap();
    assert!(pad.could_take_output() && !pad.takes_output());
    let raw: OwnedFd = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(raw)
        .unwrap()
        .into();
    pad.set_raw(raw).unwrap();
    assert!(pad.takes_output());

    let ours = || real.outputs().split_off(theirs.len());
    let arrived = |wanted: &dyn Fn(&[u8]) -> bool| {
        for _ in 0..400 {
            if ours().iter().any(|sent| wanted(sent)) {
                return true;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        false
    };
    // The settings sit two bytes further on than over USB.
    pad.rumble(Level {
        strong: 0x8000,
        weak: 0x4000,
    })
    .unwrap();
    // The stand-in's firmware takes the newer rumble.
    assert!(
        arrived(&|sent| whole(sent)
            && sent[3] == 0x02
            && sent[41] == 0x04
            && sent[5..7] == [0x40, 0x80]),
        "{:?}",
        ours()
    );
    let mut lights = [0u8; 48];
    lights[0] = 0x02;
    (lights[2], lights[45], lights[46], lights[47]) = (0x04, 0xee, 0xdd, 0xcc);
    pad.pass(&lights).unwrap();
    assert!(
        arrived(&|sent| whole(sent)
            && sent[47..50] == [0xee, 0xdd, 0xcc]
            && sent[41] == 0x04
            && sent[5..7] == [0x40, 0x80]),
        "the lights arrive with the rumble kept: {:?}",
        ours()
    );
    pad.rumble(Level::default()).unwrap();
    assert!(arrived(&|sent| whole(sent)
        && sent[3] == 0
        && sent[41] == 0));
    // What its actuators are to play goes there too, as it was written.
    let feed = pad.take_sound().unwrap();
    feed.play(&[7; 64], None);
    let felt = |sent: &[u8]| {
        let seal = ctrlassist_test::playstation_crc32(0xa2, &sent[..sent.len() - 4]);
        sent.len() == 142
            && sent[0] == 0x32
            && sent[10..74] == [7; 64]
            && sent[138..] == seal.to_le_bytes()
    };
    assert!(arrived(&felt), "{:?}", ours());
    pad.rumble(Level {
        strong: 0x8000,
        weak: 0,
    })
    .unwrap();
    assert!(arrived(&|sent| whole(sent) && sent[1] >> 4 == 3));
    // Each report is numbered one on from the last, round from 15.
    let numbers: Vec<u8> = ours()
        .iter()
        .filter(|sent| whole(sent))
        .map(|sent| sent[1] >> 4)
        .collect();
    assert_eq!(numbers, [0, 1, 2, 3], "{:?}", ours());
}

/// A DualSense its setup lets go of is left as no game had it: its
/// motors stopped, its trigger effects off, and the lights its kernel
/// driver keeps, the driver's blue and the player LEDs it gave the pad.
///
/// This doesn't show that the handle is done only once that last report
/// is written: the fake pad hears a write on a thread of its own, some
/// time after the kernel took it, so the report is looked for until it
/// comes, and this would pass with a handle done early. The writer's
/// unit test, `a_pad_let_go_is_rested_once_its_last_report_is_written`,
/// is what shows the order, holding the write until it says.
#[test]
fn a_dualsense_let_go_is_left_as_its_driver_keeps_it() {
    const TEST: &str = "a_dualsense_let_go_is_left_as_its_driver_keeps_it";
    if !ctrlassist_test::can_make_hid_pads(TEST) {
        return;
    }
    let real = ctrlassist_test::FakeDualSense::new(0x33).unwrap();
    let raw = ctrlassist_test::raw_node_of(real.event_node()).unwrap();
    if !ctrlassist_test::can_open_raw(TEST, &raw, true) {
        return;
    }
    let arrived = |wanted: &dyn Fn(&[u8]) -> bool| {
        for _ in 0..400 {
            if real.outputs().iter().any(|sent| wanted(sent)) {
                return true;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        false
    };
    // The driver's own, as it bound the pad: the player LEDs it gave it,
    // as its LED devices show them. Its report of them was sent as the
    // pad was made, before anything here could look.
    let players = players_shown(real.event_node());
    assert_ne!(players, 0, "the driver gave the pad no player LEDs");

    let mut pad = writable(real.event_node());
    let raw: OwnedFd = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(raw)
        .unwrap()
        .into();
    pad.set_raw(raw).unwrap();
    pad.rumble(Level {
        strong: 0x8000,
        weak: 0x4000,
    })
    .unwrap();
    let mut game = [0u8; 48];
    game[0] = 0x02;
    (game[1], game[11], game[12]) = (0x04, 0x01, 0x80);
    (game[2], game[44], game[45]) = (0x14, !players & 0x1f, 0xee);
    pad.pass(&game).unwrap();
    assert!(arrived(&|sent| sent[11] == 0x01 && sent[45] == 0xee));
    // Let go, the pad's writer says when it has written the last report,
    // which whoever re-binds the pad's driver waits for; the report is
    // then looked for, as above.
    let rested = pad.let_go();
    assert_eq!(rested.writes(), Writes::Reports);
    rested.wait();
    assert!(rested.is_done());
    let rest = |sent: &[u8]| sent[1] == 0x0c && sent[11] == 0x05 && sent[22] == 0x05;
    assert!(arrived(&rest), "{:?}", real.outputs());
    let outputs = real.outputs();
    let last = outputs.last().unwrap();
    assert!(rest(last), "the rest is the last report: {outputs:?}");
    assert_eq!((last[3], last[4], last[39] & 0x04), (0, 0, 0), "no rumble");
    assert_eq!((last[2], last[44]), (0x14, players));
    assert_eq!(last[45..48], [0, 0, 128]);
}

/// A virtual Steam Controller says the battery it is given in a battery
/// report, which the kernel's driver reads as a real pad's: its power
/// supply says the level and the state. Skipped where the kernel has no
/// driver for the pad or Steam is running.
#[test]
fn a_virtual_steam_controller_says_its_battery_to_the_kernel_s_driver() {
    const TEST: &str = "a_virtual_steam_controller_says_its_battery_to_the_kernel_s_driver";
    if !ctrlassist_test::can_make_steam_pads(TEST) {
        return;
    }
    let serial = "FAVIRTBATT001";
    let mut sink =
        VirtualPad::steam_controller(serial, ctrlassist_device::STEAM_CONTROLLER_FIRMWARE).unwrap();
    let supply = Path::new("/sys/class/power_supply").join(format!("steam-{serial}"));
    let says = |name: &str| {
        std::fs::read_to_string(supply.join(name))
            .map(|said| said.trim().to_string())
            .unwrap_or_default()
    };
    for (percent, state, status) in [
        (
            77,
            ctrlassist_device::BatteryState::Discharging,
            "Discharging",
        ),
        (42, ctrlassist_device::BatteryState::Charging, "Charging"),
        (100, ctrlassist_device::BatteryState::Full, "Full"),
    ] {
        sink.set_battery(Some(ctrlassist_device::Battery { percent, state }))
            .unwrap();
        let read = (0..500).any(|_| {
            if says("capacity") == percent.to_string() && says("status") == status {
                return true;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
            false
        });
        assert!(
            read,
            "wanted {percent} {status}; the driver says {:?} {:?}",
            says("capacity"),
            says("status")
        );
    }
    // None is nothing said: the driver keeps what it last read.
    sink.set_battery(None).unwrap();
}

/// A virtual Steam Controller is bound by the kernel's own driver for
/// the pad as a real one is: its node is the raw node of the client
/// device the driver makes, what is written is read there as the pad's
/// state report, and a reader's rumble comes back as a level. Skipped
/// where the kernel has no driver for the pad, Steam is running, or the
/// raw node isn't this user's to open.
#[test]
fn a_virtual_steam_controller_is_one_to_the_kernel_s_driver() {
    use std::io::{Read as _, Write as _};

    const TEST: &str = "a_virtual_steam_controller_is_one_to_the_kernel_s_driver";
    if !ctrlassist_test::can_make_steam_pads(TEST) {
        return;
    }
    // Made with a serial of its own and nothing else.
    assert!(VirtualPad::create(Identity::SteamController).is_err());
    let mut sink = VirtualPad::steam_controller(
        "FAVIRTTEST001",
        ctrlassist_device::STEAM_CONTROLLER_FIRMWARE,
    )
    .unwrap();
    assert_eq!(sink.identity(), Identity::SteamController);
    assert_eq!(Identity::SteamController.model(), (0x28de, 0x1302));
    let node = sink.event_node().to_path_buf();
    assert!(
        node.to_string_lossy().starts_with("/dev/hidraw"),
        "{node:?}"
    );
    if !ctrlassist_test::can_open_raw(TEST, &node, true) {
        return;
    }
    let mut raw = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(&node)
        .unwrap();

    let held = PadState::NEUTRAL
        .with(gamepad::SOUTH, 1.0)
        .with(gamepad::PADDLE_1, 1.0)
        .with(gamepad::LEFT_X, 1.0)
        .with(gamepad::RIGHT_TRIGGER, 1.0);
    sink.write(&held).unwrap();
    let mut report = [0u8; 64];
    let read = raw.read(&mut report).unwrap();
    assert_eq!((read, report[0]), (54, 0x42), "{report:?}");
    let buttons = u32::from_le_bytes([report[2], report[3], report[4], report[5]]);
    // A, and the upper right back button.
    assert_eq!(buttons, 0x1 | 0x80, "{buttons:#x}");
    assert_eq!(
        i16::from_le_bytes([report[8], report[9]]),
        32767,
        "the right trigger"
    );
    assert_eq!(
        i16::from_le_bytes([report[10], report[11]]),
        32767,
        "the left stick's x"
    );

    // A reader's rumble, as SDL writes it.
    raw.write_all(&[0x80, 0, 0, 0, 0x00, 0x80, 0, 0x00, 0x40, 0])
        .unwrap();
    let mut level = None;
    while level.is_none() {
        let mut fds = [PollFd::new(&sink, PollFlags::IN)];
        poll(&mut fds, None).unwrap();
        sink.serve(|request| {
            if let Request::Level(asked) = request {
                level = Some(asked);
            }
            Ok(())
        })
        .unwrap();
    }
    assert_eq!(
        level,
        Some(Level {
            strong: 0x8000,
            weak: 0x4000
        })
    );
}

/// A virtual Steam Controller's report has the two upper face buttons as
/// a real one's does, by where they sit: the bit of X, its left button,
/// for the west one, and the bit of Y for the north. The bits are written
/// as numbers here. Skipped as the test above is.
#[test]
fn a_virtual_steam_controller_s_upper_face_buttons_are_its_x_and_y() {
    use std::io::Read as _;

    const TEST: &str = "a_virtual_steam_controller_s_upper_face_buttons_are_its_x_and_y";
    if !ctrlassist_test::can_make_steam_pads(TEST) {
        return;
    }
    let mut sink = VirtualPad::steam_controller(
        "FAVIRTTEST002",
        ctrlassist_device::STEAM_CONTROLLER_FIRMWARE,
    )
    .unwrap();
    let node = sink.event_node().to_path_buf();
    if !ctrlassist_test::can_open_raw(TEST, &node, false) {
        return;
    }
    let mut raw = File::open(&node).unwrap();
    let mut buttons = || {
        let mut report = [0u8; 64];
        let read = raw.read(&mut report).unwrap();
        assert_eq!((read, report[0]), (54, 0x42), "{report:?}");
        u32::from_le_bytes([report[2], report[3], report[4], report[5]])
    };
    for (control, bit) in [(gamepad::WEST, 0x4), (gamepad::NORTH, 0x8)] {
        sink.write(&PadState::NEUTRAL.with(control, 1.0)).unwrap();
        assert_eq!(buttons(), bit, "{control:?}");
        sink.write(&PadState::NEUTRAL).unwrap();
        assert_eq!(buttons(), 0, "{control:?} let go");
    }
}
