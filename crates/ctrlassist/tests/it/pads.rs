//! Tests of pads through the SDK, against a live daemon and fake pads:
//! what the daemon knows about them, what it remembers, and the two
//! requests a client can make about one, to identify it and to forget
//! it.
//!
//! The machine's own pads are in every list too, so each test looks
//! only for the pad it made, by a model number that no other test uses.

use std::time::{Duration, Instant};

use ctrlassist::{
    DaemonClient, ErrorCode, IdentifyBy, Pad, StateEvent, StateWatcher, StateWatcherConfig,
};
use ctrlassist_test::{FakePad, RumblePad, can_make_pads, uinput_available};

use crate::client::{eventually, next_matching, socket, start_daemon};

const VENDOR: u16 = 0x1209;

/// Returns a client whose mirror holds everything the daemon has
/// published.
async fn hydrated(socket: &std::path::Path) -> DaemonClient {
    let client = DaemonClient::connect(socket).unwrap();
    eventually("the client never hydrated", async || client.is_hydrated()).await;
    client
}

fn of_model(client: &DaemonClient, product: u16) -> Option<Pad> {
    client
        .list_pads()
        .unwrap()
        .into_iter()
        .find(|pad| (pad.vendor, pad.product) == (VENDOR, product))
}

fn refusal(outcome: ctrlassist::Result<()>) -> ErrorCode {
    outcome
        .expect_err("the daemon refuses this")
        .rpc_code()
        .expect("the failure is the daemon's refusal")
}

#[tokio::test(flavor = "multi_thread")]
async fn a_pad_is_listed_while_connected_and_remembered_until_forgotten() {
    const TEST: &str = "a_pad_is_listed_while_connected_and_remembered_until_forgotten";
    if !can_make_pads(TEST) {
        return;
    }
    const PRODUCT: u16 = 0x7a01;
    let model = format!("model:{VENDOR:04x}:{PRODUCT:04x}");
    let (_dir, socket) = socket();
    let daemon = start_daemon(&socket).await;
    let client = hydrated(&socket).await;
    assert_eq!(of_model(&client, PRODUCT), None);
    assert_eq!(
        refusal(client.forget_pad(&model).await),
        ErrorCode::UnknownPad
    );

    // Once connected, the pad is listed with what the kernel reports
    // about it.
    let mut watcher = StateWatcher::new(&client, None, StateWatcherConfig::default());
    let fake = FakePad::new("SDK Listed Pad", VENDOR, PRODUCT).unwrap();
    let id = format!("{model}:SDK Listed Pad");
    let changed = StateEvent::PadChanged { pad: id.clone() };
    next_matching(&mut watcher, |e| *e == changed).await;
    // Whether the pad can rumble is learned after it is first listed,
    // and is published as a later change.
    while of_model(&client, PRODUCT).unwrap().rumble.is_none() {
        next_matching(&mut watcher, |e| *e == changed).await;
    }
    let pad = of_model(&client, PRODUCT).unwrap();
    assert_eq!(pad.id, id);
    assert_eq!(pad.name, "SDK Listed Pad");
    assert!(pad.connected && !pad.hidden && pad.setup.is_none());
    assert_eq!(pad.rumble, Some(false));

    // While connected it can't be forgotten, and it can't be identified
    // because it has no rumble.
    assert_eq!(
        refusal(client.forget_pad(&id).await),
        ErrorCode::PadConnected
    );
    assert_eq!(
        refusal(
            client
                .identify_pad(&model, Duration::from_millis(100))
                .await
        ),
        ErrorCode::PadWithoutRumble
    );

    // Once disconnected, the pad is still known but no longer
    // connected. The change that said whether it can rumble may still
    // be queued.
    drop(fake);
    while of_model(&client, PRODUCT).unwrap().connected {
        next_matching(&mut watcher, |e| *e == changed).await;
    }
    assert_eq!(
        refusal(
            client
                .identify_pad(&model, Duration::from_millis(100))
                .await
        ),
        ErrorCode::PadDisconnected
    );

    // A daemon that starts later still knows the pad, from the first
    // state it publishes.
    daemon.stop().await;
    let daemon = start_daemon(&socket).await;
    next_matching(&mut watcher, |e| {
        *e == StateEvent::Hydrated(ctrlassist::Service::Daemon)
    })
    .await;
    let remembered = of_model(&client, PRODUCT).unwrap();
    assert_eq!(remembered.id, id);
    assert!(!remembered.connected);
    assert_eq!(remembered.rumble, Some(false));

    // Once forgotten, the pad is gone from this daemon's list and from
    // the next daemon's.
    client.forget_pad(&model).await.unwrap();
    next_matching(&mut watcher, |e| *e == changed).await;
    assert_eq!(of_model(&client, PRODUCT), None);
    daemon.stop().await;
    let daemon = start_daemon(&socket).await;
    next_matching(&mut watcher, |e| {
        *e == StateEvent::Hydrated(ctrlassist::Service::Daemon)
    })
    .await;
    assert_eq!(of_model(&client, PRODUCT), None);
    daemon.stop().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_pad_connected_before_the_daemon_is_in_its_first_state() {
    const TEST: &str = "a_pad_connected_before_the_daemon_is_in_its_first_state";
    if !can_make_pads(TEST) {
        return;
    }
    const PRODUCT: u16 = 0x7a02;
    let _fake = FakePad::new("SDK Early Pad", VENDOR, PRODUCT).unwrap();
    let (_dir, socket) = socket();
    let daemon = start_daemon(&socket).await;
    // A hydrated client has the whole of the first state, so the read
    // needs no wait.
    let client = hydrated(&socket).await;
    assert!(of_model(&client, PRODUCT).unwrap().connected);
    daemon.stop().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn identify_buzzes_the_pad_for_as_long_as_asked() {
    const TEST: &str = "identify_buzzes_the_pad_for_as_long_as_asked";
    if !can_make_pads(TEST) {
        return;
    }
    const PRODUCT: u16 = 0x7a03;
    let fake = RumblePad::new("SDK Rumble Pad", VENDOR, PRODUCT).unwrap();
    let (_dir, socket) = socket();
    let daemon = start_daemon(&socket).await;
    let client = hydrated(&socket).await;
    let pad = of_model(&client, PRODUCT).unwrap();
    assert_eq!(pad.rumble, Some(true));

    // The pad is named by its key segment, as a client that read the
    // key would name it.
    let segment = ctrlassist_protocol::keys::pad_id(&pad.id);
    let asked = Instant::now();
    client
        .identify_pad(&segment, Duration::from_millis(300))
        .await
        .unwrap();
    // The reply means the pad accepted the effect. A thread belonging
    // to the fake pad then starts the motors.
    eventually("the buzz never started", async || !fake.motors().is_empty()).await;
    assert_eq!(fake.motors()[..1], [(0xa000, 0xa000)]);
    eventually("the buzz never ended", async || fake.motors().len() > 1).await;
    assert_eq!(fake.motors(), [(0xa000, 0xa000), (0, 0)]);
    let buzzed = asked.elapsed();
    assert!(
        buzzed >= Duration::from_millis(300),
        "a 300 ms buzz ended after {buzzed:?}"
    );

    // A daemon that stops also ends a buzz that is under way.
    client
        .identify_pad(&pad.id, Duration::from_secs(5))
        .await
        .unwrap();
    daemon.stop().await;
    eventually("the buzz outlived the daemon", async || {
        fake.motors().len() == 4
    })
    .await;
    assert_eq!(fake.motors()[2..], [(0xa000, 0xa000), (0, 0)]);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_buzz_that_cannot_be_asked_for_is_refused_with_why() {
    let (_dir, socket) = socket();
    let daemon = start_daemon(&socket).await;
    let client = hydrated(&socket).await;
    let nobody = "address:00:00:00:00:00:00";
    assert_eq!(
        refusal(
            client
                .identify_pad(nobody, Duration::from_millis(100))
                .await
        ),
        ErrorCode::UnknownPad
    );
    for duration in [
        Duration::ZERO,
        Duration::from_secs(6),
        Duration::from_secs(1 << 40),
    ] {
        let error = client.identify_pad(nobody, duration).await.unwrap_err();
        assert_eq!(
            error.rpc_code(),
            Some(ErrorCode::BadRequest),
            "{duration:?}"
        );
        assert!(error.to_string().contains("from 1 to 5000 ms"), "{error}");
    }
    daemon.stop().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn the_identities_are_listed_with_whether_they_can_be_made() {
    let (_dir, socket) = socket();
    let daemon = start_daemon(&socket).await;
    let client = hydrated(&socket).await;
    let identities = client.list_identities().unwrap();
    let listed: Vec<(&str, u16, u16, bool)> = identities
        .iter()
        .map(|identity| {
            (
                identity.id.as_str(),
                identity.vendor,
                identity.product,
                identity.available,
            )
        })
        .collect();
    let available = uinput_available();
    assert_eq!(
        listed,
        [
            // Made through uhid, which a machine may not have
            // available.
            (
                "dualsense",
                0x054c,
                0x0ce6,
                ctrlassist_test::uhid_available()
            ),
            ("generic", 0x1234, 0x5678, available),
            // Made through uhid and bound by the kernel's own driver
            // for the pad, which a machine may not have loaded.
            (
                "steam-controller",
                0x28de,
                0x1302,
                ctrlassist_test::uhid_available()
                    && std::path::Path::new("/sys/bus/hid/drivers/hid-steam").exists()
            ),
            ("xbox", 0x045e, 0x0b12, available)
        ]
    );
    assert_eq!(identities[3].name, "Microsoft Xbox Series S|X Controller");

    // The identities are cleared when the daemon goes, like everything
    // else it published.
    let mut watcher = StateWatcher::new(&client, None, StateWatcherConfig::default());
    daemon.stop().await;
    next_matching(&mut watcher, |e| *e == StateEvent::IdentitiesChanged).await;
    assert!(client.list_identities().unwrap().is_empty());
}

/// Checks that a daemon in normal use ignores the tests' fake pads, so
/// that a test run beside it neither fills its list of pads nor starts
/// its profiles.
#[tokio::test(flavor = "multi_thread")]
async fn a_daemon_that_was_not_asked_to_takes_no_fake_pad_for_a_pad() {
    const TEST: &str = "a_daemon_that_was_not_asked_to_takes_no_fake_pad_for_a_pad";
    if !can_make_pads(TEST) {
        return;
    }
    let _before = FakePad::new("Unseen Before", 0x1209, 0x8c01).unwrap();
    let (_dir, socket) = socket();
    let daemon = crate::client::start_daemon_taking(&socket, false).await;
    let client = hydrated(&socket).await;
    client
        .put_profile(
            "solo",
            "mode = \"multicast\"\npad = \"model:1209:8c01\"\nmanaged = true\n",
        )
        .await
        .unwrap();
    let _after = FakePad::new("Unseen After", 0x1209, 0x8c01).unwrap();
    let _rumble = RumblePad::new("Unseen Rumble", 0x1209, 0x8c02).unwrap();
    // Long enough for the pads to have been listed, if the daemon had
    // accepted them.
    tokio::time::sleep(Duration::from_millis(300)).await;
    let unseen = |pads: Vec<Pad>| pads.iter().all(|pad| !pad.name.starts_with("Unseen"));
    assert!(unseen(client.list_pads().unwrap()));
    assert!(client.list_setups().unwrap().is_empty());
    daemon.stop().await;

    // A daemon told to accept fake pads lists them under the same ids
    // they had before they were marked as fake. The marker is the
    // physical location a fake pad reports, which is no part of its id.
    let other = crate::client::socket();
    let daemon = start_daemon(&other.1).await;
    let client = hydrated(&other.1).await;
    eventually("the fake pads never were listed", async || {
        let pads = client.list_pads().unwrap();
        pads.iter()
            .any(|pad| pad.id == "model:1209:8c01:Unseen Before")
            && pads
                .iter()
                .any(|pad| pad.id == "model:1209:8c02:Unseen Rumble")
    })
    .await;
    daemon.stop().await;
}

/// Checks that a free DualSense's nodes are in the daemon's report of
/// its host, and that it is identified through its raw node,
/// where the daemon can open it. Its player LEDs blink there and its
/// lightbar is left alone, and once the requested time is up its
/// motors are at rest. Where the kernel's driver gives the pad rumble
/// it is buzzed there too, which isn't checked. The pad is published as
/// having something to identify it by. Identified by its lights alone,
/// it blinks. Identified by its speaker alone, it is refused, because
/// the test's daemon has no audio to play a tone with.
#[tokio::test(flavor = "multi_thread")]
async fn identify_blinks_a_free_dualsense_and_buzzes_it_by_its_raw_node() {
    const TEST: &str = "identify_blinks_a_free_dualsense_and_buzzes_it_by_its_raw_node";
    if !ctrlassist_test::can_make_hid_pads(TEST) {
        return;
    }
    let fake = ctrlassist_test::FakeDualSense::new(0x3b).unwrap();
    let raw = ctrlassist_test::raw_node_of(fake.event_node());
    let raw = raw.expect("a DualSense its driver has bound has a raw node");
    if !ctrlassist_test::can_open_raw(TEST, &raw, true) {
        return;
    }
    let id = "address:02:ca:7e:00:51:3b";
    let (_dir, socket) = socket();
    let daemon = start_daemon(&socket).await;
    let client = hydrated(&socket).await;
    eventually("the daemon never listed the fake", async || {
        of_id(&client, id).is_some_and(|pad| pad.connected)
    })
    .await;
    assert!(of_id(&client, id).unwrap().identify);

    // The daemon's report of its host has the fake's nodes: its event
    // node, with the kernel's driver for it, and its raw node beside.
    let host = client.fetch_host_report().await.unwrap();
    let node = host.nodes.iter().find(|node| node.pad == id);
    let node = node.unwrap_or_else(|| unreachable!("the fake has no node in {host:?}"));
    assert_eq!(node.driver.as_deref(), Some("playstation"));
    assert_eq!(node.event.node, fake.event_node().display().to_string());
    assert!(node.event.mode.is_some(), "{node:?}");
    assert!(
        node.raw
            .iter()
            .any(|found| found.node == raw.display().to_string()),
        "{node:?}"
    );

    // What a report says: which lights it sets, the player LEDs' value,
    // and the motors' level.
    let said = |sent: &Vec<u8>| (sent[2] & 0x14, sent[44], sent[3] | sent[4]);
    let since = |from: usize| -> Vec<_> { fake.outputs()[from..].iter().map(said).collect() };
    let before = fake.outputs().len();
    let asked = Instant::now();
    client
        .identify_pad(id, Duration::from_millis(400))
        .await
        .unwrap();
    // The motors run during this only where the pad's driver has
    // rumble, which some kernels build it without, so the test looks
    // for the lights.
    let shown = |players: u8| {
        let sent = since(before);
        sent.iter()
            .position(|(marks, lit, _)| (*marks, *lit) == (0x10, players))
    };
    eventually("the lights never came on", async || shown(0x1f).is_some()).await;
    eventually("the lights never went off", async || {
        shown(0).is_some_and(|off| Some(off) > shown(0x1f))
    })
    .await;
    // The pad is given back once the requested time is up: the last
    // report it is sent sets the player LEDs and has the motors at
    // rest.
    eventually("it never was given back", async || {
        asked.elapsed() >= Duration::from_millis(400)
            && since(before)
                .last()
                .is_some_and(|(marks, _, motors)| (*marks, *motors) == (0x10, 0))
    })
    .await;
    assert!(
        since(before).iter().all(|(marks, _, _)| marks & 0x04 == 0),
        "the lightbar was left alone"
    );

    let none = IdentifyBy {
        buzz: false,
        light: false,
        sound: false,
    };
    let before = fake.outputs().len();
    let light = IdentifyBy {
        light: true,
        ..none
    };
    client
        .identify_pad_by(id, Duration::from_millis(100), light)
        .await
        .unwrap();
    eventually("the lights never blinked alone", async || {
        since(before).contains(&(0x10, 0x1f, 0))
    })
    .await;
    let sound = IdentifyBy {
        sound: true,
        ..none
    };
    let refused = client
        .identify_pad_by(id, Duration::from_millis(100), sound)
        .await
        .unwrap_err();
    assert_eq!(refused.rpc_code(), Some(ErrorCode::NothingToIdentifyBy));
    daemon.stop().await;
}

fn of_id(client: &DaemonClient, id: &str) -> Option<Pad> {
    let pads = client.list_pads().unwrap();
    pads.into_iter().find(|pad| pad.id == id)
}

/// Checks that a free DualSense on Bluetooth plays its identifying
/// tone. It has no sound card, so the tone is sent in reports on its
/// raw node, with its speaker set to play them, alongside the reports
/// that blink its lights. The tone also plays when the pad is
/// identified by its speaker alone.
#[tokio::test(flavor = "multi_thread")]
async fn identify_plays_a_free_dualsense_on_bluetooth_its_tone_in_reports() {
    const TEST: &str = "identify_plays_a_free_dualsense_on_bluetooth_its_tone_in_reports";
    if !ctrlassist_test::can_make_hid_pads(TEST) {
        return;
    }
    let fake = ctrlassist_test::FakeBluetoothDualSense::new(0x3c).unwrap();
    let raw = ctrlassist_test::raw_node_of(fake.event_node());
    let raw = raw.expect("a DualSense its driver has bound has a raw node");
    if !ctrlassist_test::can_open_raw(TEST, &raw, true) {
        return;
    }
    let id = "address:02:ca:7e:00:b7:3c";
    let (_dir, socket) = socket();
    let daemon = start_daemon(&socket).await;
    let client = hydrated(&socket).await;
    eventually("the daemon never listed the fake", async || {
        of_id(&client, id).is_some_and(|pad| pad.connected)
    })
    .await;
    let pad = of_id(&client, id).unwrap();
    assert_eq!((pad.bus, pad.identify), (Some(5), true));

    // Counts the sent reports with a given number. One number carries
    // sound, and another sets the pad's lights or its audio output.
    let count = |from: usize, number: u8| {
        let sent = fake.outputs();
        sent[from..].iter().filter(|sent| sent[0] == number).count()
    };
    let before = fake.outputs().len();
    client
        .identify_pad(id, Duration::from_millis(300))
        .await
        .unwrap();
    // The tone lasts 0.35 s, with a report for each 10.7 ms.
    eventually("the tone never was played", async || {
        count(before, 0x36) >= 30
    })
    .await;
    let sent = fake.outputs()[before..].to_vec();
    let blinked = |sent: &&Vec<u8>| sent[0] == 0x31 && sent[4] & 0x10 != 0 && sent[46] == 0x1f;
    assert!(sent.iter().any(|sent| blinked(&sent)), "its player LEDs");
    let routed = |sent: &&Vec<u8>| sent[0] == 0x31 && sent[3] & 0x80 != 0 && sent[10] == 0x30;
    assert!(sent.iter().any(|sent| routed(&sent)), "its speaker");
    let heard = sent.iter().find(|sent| sent[0] == 0x36).unwrap();
    assert_eq!((heard.len(), heard[77], heard[78]), (398, 0x93, 200));

    let before = fake.outputs().len();
    let sound = IdentifyBy {
        buzz: false,
        light: false,
        sound: true,
    };
    client
        .identify_pad_by(id, Duration::from_millis(100), sound)
        .await
        .unwrap();
    eventually("the tone never was played alone", async || {
        count(before, 0x36) >= 30
    })
    .await;
    let lit = |sent: &Vec<u8>| sent[0] == 0x31 && sent[4] & 0x14 != 0;
    assert!(
        !fake.outputs()[before..].iter().any(lit),
        "no light was touched"
    );
    daemon.stop().await;
}
