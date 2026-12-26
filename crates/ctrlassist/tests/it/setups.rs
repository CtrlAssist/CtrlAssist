//! Tests of setups through the SDK, against a live daemon and fake
//! pads: a profile is run end to end, from a press on a pad to the same
//! press on the virtual pad that a game would read.

use std::fs::File;
use std::os::fd::OwnedFd;
use std::path::Path;
use std::time::Duration;

use ctrlassist::{
    DaemonClient, ErrorCode, PadSnapshot, Phase, Setup, SnapshotButton, StateEvent, StateWatcher,
    StateWatcherConfig,
};
use ctrlassist_core::gamepad;
use ctrlassist_device::Pad;
use ctrlassist_test::{FakePad, can_make_pads, phys_connected, phys_of};

use crate::client::{eventually, next_matching, socket, start_daemon};

/// The fake pads' vendor. Each test makes pads with product numbers of
/// its own, because a test's daemon sees every pad on the machine,
/// including those of the tests running beside it, and a profile that
/// names a model takes whichever pad of that model it finds.
const VENDOR: u16 = 0x1209;

/// Returns a priority profile over two models of fake pad.
pub(crate) fn priority(primary: u16, assist: u16) -> String {
    format!(
        "mode = \"priority\"\nprimary = \"model:{VENDOR:04x}:{primary:04x}\"\nassist = \"model:{VENDOR:04x}:{assist:04x}\"\n"
    )
}

/// Returns what the stand-in for the hiding service was asked about the
/// setups' pads. It leaves out requests for a raw node: any daemon with
/// a hiding service copies a DualSense that is connected to the
/// machine, and asks the service for its raw node to do so, which has
/// nothing to do with these tests.
fn asked(hider: &ctrlassist_test::FakeHider) -> Vec<ctrlassist_test::Asked> {
    let mut asked = hider.asked();
    asked.retain(|asked| !matches!(asked, ctrlassist_test::Asked::Raw(_)));
    asked
}

/// Returns a client whose mirror holds everything the daemon has
/// published.
pub(crate) async fn hydrated(socket: &Path) -> DaemonClient {
    let client = DaemonClient::connect(socket).unwrap();
    eventually("the client never hydrated", async || client.is_hydrated()).await;
    client
}

/// Waits until the daemon reports that pads are hidden as `wanted`
/// says. The daemon looks for the hiding service once it is up, and
/// reports that it is looking until then.
async fn hiding_is(client: &DaemonClient, wanted: ctrlassist::Hiding) {
    eventually(
        &format!(
            "the daemon never said pads are hidden by {}",
            wanted.as_str()
        ),
        async || client.daemon_state().unwrap().unwrap().hiding == wanted,
    )
    .await;
}

/// Waits until the setup `name` is in `phase`, and returns it.
pub(crate) async fn in_phase(client: &DaemonClient, name: &str, phase: Phase) -> Setup {
    eventually(
        &format!("{name} never was {}", phase.as_str()),
        async || {
            client
                .setup(name)
                .unwrap()
                .is_some_and(|setup| setup.phase == phase)
        },
    )
    .await;
    client.setup(name).unwrap().unwrap()
}

/// Waits until `wanted` holds for the setup `name` in this client's
/// mirror, and returns the setup. An rpc's reply and the state the
/// daemon publishes arrive separately, so a read of the mirror just
/// after a reply may still return the setup's earlier state.
async fn setup_once(client: &DaemonClient, name: &str, wanted: impl Fn(&Setup) -> bool) -> Setup {
    eventually(
        &format!("{name} never was as the daemon answered it was"),
        async || {
            client
                .setup(name)
                .unwrap()
                .is_some_and(|setup| wanted(&setup))
        },
    )
    .await;
    client.setup(name).unwrap().unwrap()
}

/// Opens the setup's first virtual pad as a game would. Its node can be
/// opened once udev has announced it.
pub(crate) async fn game(setup: &Setup) -> Pad {
    let node = setup.sinks[0].node.clone().unwrap();
    let deadline = tokio::time::Instant::now() + Duration::from_secs(20);
    loop {
        match File::open(&node) {
            Ok(file) => return Pad::from_fd(OwnedFd::from(file)).unwrap(),
            Err(error) => assert!(
                tokio::time::Instant::now() < deadline,
                "{node} never opened: {error}"
            ),
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

/// Waits until south on the virtual pad that a game reads is held or
/// not, as `wanted` says.
async fn south_is(game: &mut Pad, wanted: bool) {
    let deadline = tokio::time::Instant::now() + Duration::from_secs(20);
    loop {
        game.read(|_| {}).unwrap();
        if (game.state().get(gamepad::SOUTH) > 0.5) == wanted {
            return;
        }
        assert!(
            tokio::time::Instant::now() < deadline,
            "the virtual pad never held south as {wanted}"
        );
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_profile_runs_from_a_press_on_a_pad_to_the_virtual_pad() {
    const TEST: &str = "a_profile_runs_from_a_press_on_a_pad_to_the_virtual_pad";
    if !can_make_pads(TEST) {
        return;
    }
    let mut primary = FakePad::new("Setup Primary", VENDOR, 0x7c01).unwrap();
    let mut assist = FakePad::new("Setup Assist", VENDOR, 0x7c02).unwrap();
    let (_dir, socket) = socket();
    let daemon = start_daemon(&socket).await;
    let client = hydrated(&socket).await;
    client
        .put_profile("couch", &priority(0x7c01, 0x7c02))
        .await
        .unwrap();

    client.start_setup("couch").await.unwrap();
    // The reply means the setup is running. Its published state says
    // so, and lists its pads and virtual pads.
    let setup = in_phase(&client, "couch", Phase::Running).await;
    assert_eq!(setup.reason, None);
    let sources: Vec<(&str, Option<&str>, bool)> = setup
        .sources
        .iter()
        .map(|source| (source.name.as_str(), source.pad.as_deref(), source.present))
        .collect();
    assert_eq!(
        sources,
        [
            ("assist", Some("model:1209:7c02:Setup Assist"), true),
            ("primary", Some("model:1209:7c01:Setup Primary"), true),
        ]
    );
    assert_eq!(setup.sinks.len(), 1);
    assert_eq!(setup.sinks[0].identity, "generic");
    // Each pad's state names the setup it is in.
    let pads = client.list_pads().unwrap();
    let ours: Vec<_> = pads.iter().filter(|pad| pad.vendor == VENDOR).collect();
    assert!(
        ours.iter()
            .filter(|pad| pad.product & 0xff00 == 0x7c00)
            .all(|pad| pad.setup.as_deref() == Some("couch"))
    );

    // A press on either pad reaches the virtual pad.
    let mut game = game(&setup).await;
    primary.south(true).unwrap();
    south_is(&mut game, true).await;
    primary.south(false).unwrap();
    south_is(&mut game, false).await;
    assist.south(true).unwrap();
    south_is(&mut game, true).await;
    assist.south(false).unwrap();
    south_is(&mut game, false).await;

    // The setup can't be started twice, and another setup can't take
    // its pads.
    let twice = client.start_setup("couch").await.unwrap_err();
    assert_eq!(twice.rpc_code(), Some(ErrorCode::SetupExists));
    client
        .put_profile(
            "other",
            "mode = \"unicast\"\npad = \"model:1209:7c01:Setup Primary\"\n",
        )
        .await
        .unwrap();
    let taken = client.start_setup("other").await.unwrap_err();
    assert_eq!(taken.rpc_code(), Some(ErrorCode::PadInUse));
    assert_eq!(client.setup("other").unwrap(), None);

    // Once the setup is stopped, its virtual pad is gone and its pads
    // are free.
    let phys = phys_of(Path::new(setup.sinks[0].node.as_deref().unwrap())).unwrap();
    client.stop_setup("couch").await.unwrap();
    eventually("the setup stayed listed", async || {
        client.setup("couch").unwrap().is_none()
    })
    .await;
    eventually("the virtual pad stayed", async || !phys_connected(&phys)).await;
    eventually("the pads stayed taken", async || {
        client
            .list_pads()
            .unwrap()
            .iter()
            .all(|pad| pad.setup.is_none())
    })
    .await;
    let unknown = client.stop_setup("couch").await.unwrap_err();
    assert_eq!(unknown.rpc_code(), Some(ErrorCode::UnknownSetup));
    daemon.stop().await;
}

/// Checks that a disguise reads one pad as one virtual pad of the
/// requested identity. A press reaches the game, and so does a very
/// small stick movement: the stick has no deadzone, because there is no
/// other pad to outrank. No node of the setup selects.
#[tokio::test(flavor = "multi_thread")]
async fn a_disguise_is_one_pad_read_as_one_virtual_pad_of_another_identity() {
    const TEST: &str = "a_disguise_is_one_pad_read_as_one_virtual_pad_of_another_identity";
    if !can_make_pads(TEST) {
        return;
    }
    let mut pad = FakePad::new("Disguise Pad", VENDOR, 0x9b01).unwrap();
    let (_dir, socket) = socket();
    let daemon = start_daemon(&socket).await;
    let client = hydrated(&socket).await;
    // A disguise whose pad is still to be chosen is kept, and published
    // with `pad` among the keys still unset.
    client
        .put_profile("solo", "mode = \"disguise\"\nidentity = \"xbox\"\n")
        .await
        .unwrap();
    eventually("the profile never said its pad is to choose", async || {
        client
            .list_profiles()
            .unwrap()
            .iter()
            .any(|profile| profile.name == "solo" && profile.unset == ["pad"])
    })
    .await;
    client
        .put_profile(
            "solo",
            "mode = \"disguise\"\npad = \"model:1209:9b01\"\nidentity = \"xbox\"\n",
        )
        .await
        .unwrap();

    client.start_setup("solo").await.unwrap();
    let setup = in_phase(&client, "solo", Phase::Running).await;
    assert_eq!(setup.reason, None);
    let sources: Vec<(&str, Option<&str>, bool)> = setup
        .sources
        .iter()
        .map(|source| (source.name.as_str(), source.pad.as_deref(), source.present))
        .collect();
    assert_eq!(
        sources,
        [("pad", Some("model:1209:9b01:Disguise Pad"), true)]
    );
    let sinks: Vec<(&str, &str)> = setup
        .sinks
        .iter()
        .map(|sink| (sink.name.as_str(), sink.identity.as_str()))
        .collect();
    assert_eq!(sinks, [("virtual", "xbox")]);
    // No node selects, because there is nobody to hand over to.
    assert!(setup.nodes.is_empty(), "{:?}", setup.nodes);

    let mut game = game(&setup).await;
    pad.south(true).unwrap();
    south_is(&mut game, true).await;
    pad.south(false).unwrap();
    south_is(&mut game, false).await;
    // About a twelfth of the stick's travel, which a deadzone of a
    // tenth would have kept from the game.
    pad.left_x(2700).unwrap();
    let deadline = tokio::time::Instant::now() + Duration::from_secs(20);
    loop {
        game.read(|_| {}).unwrap();
        let x = game.state().get(gamepad::LEFT_X);
        if x > 0.04 {
            assert!(x < 0.1, "{x}");
            break;
        }
        assert!(
            tokio::time::Instant::now() < deadline,
            "the stick's small movement never reached the game: {x}"
        );
        tokio::time::sleep(Duration::from_millis(10)).await;
    }

    // There is still no node that selects. A mux that selects would
    // have been published by now.
    let refused = client.select_choice("solo", "mux", None).await.unwrap_err();
    assert!(
        refused
            .to_string()
            .contains("no node of the setup solo selects"),
        "{refused}"
    );

    client.stop_setup("solo").await.unwrap();
    eventually("the setup stayed listed", async || {
        client.setup("solo").unwrap().is_none()
    })
    .await;
    daemon.stop().await;
}

/// Checks that rumble sent to a disguise's virtual pad reaches the pad
/// behind it.
#[tokio::test(flavor = "multi_thread")]
async fn a_disguise_s_virtual_pad_buzzes_the_pad_behind_it() {
    const TEST: &str = "a_disguise_s_virtual_pad_buzzes_the_pad_behind_it";
    if !can_make_pads(TEST) {
        return;
    }
    let fake = ctrlassist_test::RumblePad::new("Disguise Rumble Pad", VENDOR, 0x9b02).unwrap();
    let (_dir, socket) = socket();
    let daemon = start_daemon(&socket).await;
    let client = hydrated(&socket).await;
    client
        .put_profile("solo", "mode = \"disguise\"\npad = \"model:1209:9b02\"\n")
        .await
        .unwrap();
    client.start_setup("solo").await.unwrap();
    let setup = in_phase(&client, "solo", Phase::Running).await;
    // The daemon opens the pad to look at it before taking it. Opening
    // uploads a rumble effect and closing erases it, and the kernel
    // stops an effect before erasing it, so the fake may record a stop
    // before the buzz. Those leading stops are skipped, so this starts
    // at the buzz.
    let felt = || -> Vec<_> {
        fake.motors()
            .into_iter()
            .skip_while(|motors| *motors == (0, 0))
            .collect()
    };
    let virtual_pad = ctrlassist_protocol::rpc::virtual_pad("solo", &setup.sinks[0].name);
    client
        .identify_pad(&virtual_pad, Duration::from_millis(200))
        .await
        .unwrap();
    eventually("the virtual pad's buzz never reached the pad", async || {
        felt().len() >= 2
    })
    .await;
    let felt = felt();
    assert_eq!(felt.last(), Some(&(0, 0)), "{felt:?}");
    daemon.stop().await;
}

/// Discards the events that `watcher` has queued, so that the next one
/// it returns was announced after this call.
fn emptied(watcher: &mut StateWatcher) {
    while watcher.try_next().is_some() {}
}

#[tokio::test(flavor = "multi_thread")]
async fn a_setup_is_held_while_a_pad_is_missing_and_takes_it_back() {
    const TEST: &str = "a_setup_is_held_while_a_pad_is_missing_and_takes_it_back";
    if !can_make_pads(TEST) {
        return;
    }
    let mut primary = FakePad::new("Held Primary", VENDOR, 0x7d01).unwrap();
    let (_dir, socket) = socket();
    let daemon = start_daemon(&socket).await;
    let client = hydrated(&socket).await;
    // Each change to the setup is announced: the watcher's queue is
    // emptied before each change is made, and must then receive the
    // setup's event.
    let mut watcher = StateWatcher::new(&client, None, StateWatcherConfig::default());
    let changed = StateEvent::SetupChanged {
        setup: "couch".to_string(),
    };
    client
        .put_profile("couch", &priority(0x7d01, 0x7d02))
        .await
        .unwrap();

    // Started without its assist, the setup is held while it waits for
    // a pad that matches, and the primary plays alone.
    emptied(&mut watcher);
    client.start_setup("couch").await.unwrap();
    let setup = in_phase(&client, "couch", Phase::Held).await;
    next_matching(&mut watcher, |e| *e == changed).await;
    assert_eq!(setup.sources[0].pad, None);
    assert!(!setup.sources[0].present && setup.sources[1].present);
    let mut game = game(&setup).await;
    primary.south(true).unwrap();
    south_is(&mut game, true).await;
    primary.south(false).unwrap();
    south_is(&mut game, false).await;

    // The assist connects, and the setup takes it and runs.
    emptied(&mut watcher);
    let mut assist = FakePad::new("Held Assist", VENDOR, 0x7d02).unwrap();
    let setup = in_phase(&client, "couch", Phase::Running).await;
    next_matching(&mut watcher, |e| *e == changed).await;
    assert_eq!(
        setup.sources[0].pad.as_deref(),
        Some("model:1209:7d02:Held Assist")
    );
    assist.south(true).unwrap();
    south_is(&mut game, true).await;

    // The assist disconnects while holding a button: the setup is held
    // again, and the button is released.
    emptied(&mut watcher);
    drop(assist);
    let setup = in_phase(&client, "couch", Phase::Held).await;
    next_matching(&mut watcher, |e| *e == changed).await;
    assert!(!setup.sources[0].present);
    assert_eq!(
        setup.sources[0].pad.as_deref(),
        Some("model:1209:7d02:Held Assist"),
        "it waits for that pad now"
    );
    south_is(&mut game, false).await;

    // The assist returns, and the same virtual pad carries on.
    emptied(&mut watcher);
    let mut assist = FakePad::new("Held Assist", VENDOR, 0x7d02).unwrap();
    let setup = in_phase(&client, "couch", Phase::Running).await;
    next_matching(&mut watcher, |e| *e == changed).await;
    assert!(setup.sources.iter().all(|source| source.present));
    assist.south(true).unwrap();
    south_is(&mut game, true).await;

    // When a daemon stops, its setups and their virtual pads go too.
    let phys = phys_of(Path::new(setup.sinks[0].node.as_deref().unwrap())).unwrap();
    daemon.stop().await;
    eventually("the virtual pad outlived the daemon", async || {
        !phys_connected(&phys)
    })
    .await;
    eventually("the setup outlived the daemon", async || {
        client.list_setups().unwrap().is_empty()
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_setup_that_cannot_start_says_why_and_leaves_nothing() {
    let (_dir, socket) = socket();
    let daemon = start_daemon(&socket).await;
    let client = hydrated(&socket).await;
    let unknown = client.start_setup("nothing").await.unwrap_err();
    assert_eq!(unknown.rpc_code(), Some(ErrorCode::UnknownProfile));

    // The same pad named twice, in two forms, is already refused when
    // the profile is put.
    let refused = client
        .put_profile(
            "twice",
            "mode = \"priority\"\nprimary = \"0a:1b:2c:3d:4e:14\"\nassist = \"address:0a:1b:2c:3d:4e:14\"\n",
        )
        .await
        .unwrap_err();
    assert_eq!(refused.rpc_code(), Some(ErrorCode::InvalidProfile));
    assert!(
        refused.to_string().contains("each needs its own"),
        "{refused}"
    );

    // With a pad still to be chosen, the profile can be kept but can't
    // be run.
    client
        .put_profile(
            "half",
            "mode = \"priority\"\nprimary = \"model:1209:8e01\"\n",
        )
        .await
        .unwrap();
    let refused = client.start_setup("half").await.unwrap_err();
    assert_eq!(refused.rpc_code(), Some(ErrorCode::InvalidProfile));
    assert!(refused.to_string().starts_with("mode: "), "{refused}");
    // The daemon answers requests in order, so by the time it answers
    // this one, everything the start did is finished.
    let after = client.update_setup("half", false).await.unwrap_err();
    assert_eq!(after.rpc_code(), Some(ErrorCode::UnknownSetup));
    assert!(client.list_setups().unwrap().is_empty());
    daemon.stop().await;
}

/// Opens a pad's node beside the daemon, as some other program would.
fn bystander(pad: &FakePad) -> Pad {
    let file: OwnedFd = File::open(pad.event_node()).unwrap().into();
    Pad::from_fd(file).unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn without_the_hiding_service_a_setup_s_pads_are_grabbed() {
    const TEST: &str = "without_the_hiding_service_a_setup_s_pads_are_grabbed";
    if !can_make_pads(TEST) {
        return;
    }
    let mut primary = FakePad::new("Grab Primary", VENDOR, 0x7f01).unwrap();
    let _assist = FakePad::new("Grab Assist", VENDOR, 0x7f02).unwrap();
    let (_dir, socket) = socket();
    // A Steam config file of this test's own. Its blacklist already
    // holds one model that the user added, and one that a daemon that
    // died left there.
    let steam = socket.with_file_name("config.vdf");
    let listing = |list: &str| {
        format!("\"InstallConfigStore\"\n{{\n\t\"controller_blacklist\"\t\t\"{list}\"\n}}\n")
    };
    std::fs::write(&steam, listing("28de/1142,1209/dead")).unwrap();
    let state = socket.with_file_name("state");
    std::fs::create_dir_all(&state).unwrap();
    let left = format!(
        "schema = 1\n[added]\n\"{}\" = [\"1209/dead\"]\n",
        steam.display()
    );
    std::fs::write(state.join("steam-blacklist.toml"), left).unwrap();
    let daemon = start_daemon(&socket).await;
    assert_eq!(
        std::fs::read_to_string(&steam).unwrap(),
        listing("28de/1142")
    );
    let client = hydrated(&socket).await;
    hiding_is(&client, ctrlassist::Hiding::Grab).await;
    client
        .put_profile("couch", &priority(0x7f01, 0x7f02))
        .await
        .unwrap();
    let mut other = bystander(&primary);

    client.start_setup("couch").await.unwrap();
    let setup = in_phase(&client, "couch", Phase::Running).await;
    // Grabbed isn't hidden, so the pads aren't published as hidden.
    assert!(client.list_pads().unwrap().iter().all(|pad| !pad.hidden));
    // Steam reads some pads in a way that a grab doesn't silence, so
    // the setup's models are added to its blacklist, beside what was
    // already there.
    assert_eq!(
        std::fs::read_to_string(&steam).unwrap(),
        listing("28de/1142,1209/7f01,1209/7f02")
    );
    let mut game = game(&setup).await;
    primary.south(true).unwrap();
    south_is(&mut game, true).await;
    // The press reached the game through the virtual pad, and a program
    // reading the pad itself didn't receive it.
    other.read(|_| {}).unwrap();
    assert!(other.state().get(gamepad::SOUTH) < 0.5);
    primary.south(false).unwrap();
    south_is(&mut game, false).await;

    // Once the setup is stopped, every program can read the pad again,
    // including Steam.
    client.stop_setup("couch").await.unwrap();
    primary.south(true).unwrap();
    south_is(&mut other, true).await;
    assert_eq!(
        std::fs::read_to_string(&steam).unwrap(),
        listing("28de/1142")
    );
    // A daemon that stops with a setup running leaves Steam's file as
    // it was.
    client.start_setup("couch").await.unwrap();
    in_phase(&client, "couch", Phase::Running).await;
    assert_ne!(
        std::fs::read_to_string(&steam).unwrap(),
        listing("28de/1142")
    );
    daemon.stop().await;
    assert_eq!(
        std::fs::read_to_string(&steam).unwrap(),
        listing("28de/1142")
    );
}

/// Checks that Steam's blacklist follows the pads a running setup has
/// only grabbed, and not just those it started with. A pad that
/// connects later is added. When an update replaces a pad, the old one
/// is removed and the new one added. Once the hiding service is there
/// and has hidden the pads, each is removed.
#[tokio::test(flavor = "multi_thread")]
async fn steam_s_blacklist_follows_the_pads_a_running_setup_holds_grabbed() {
    const TEST: &str = "steam_s_blacklist_follows_the_pads_a_running_setup_holds_grabbed";
    if !can_make_pads(TEST) {
        return;
    }
    let _primary = FakePad::new("Listed Primary", VENDOR, 0x7f21).unwrap();
    let _third = FakePad::new("Listed Third", VENDOR, 0x7f23).unwrap();
    let (_dir, socket) = socket();
    let steam = socket.with_file_name("config.vdf");
    let listing = |list: &str| {
        format!("\"InstallConfigStore\"\n{{\n\t\"controller_blacklist\"\t\t\"{list}\"\n}}\n")
    };
    let listed = || std::fs::read_to_string(&steam).unwrap();
    std::fs::write(&steam, listing("")).unwrap();
    let daemon = start_daemon(&socket).await;
    let client = hydrated(&socket).await;
    hiding_is(&client, ctrlassist::Hiding::Grab).await;
    client
        .put_profile("couch", &priority(0x7f21, 0x7f22))
        .await
        .unwrap();

    // Started without its assist: the pad the setup has is added to the
    // blacklist.
    client.start_setup("couch").await.unwrap();
    in_phase(&client, "couch", Phase::Held).await;
    assert_eq!(listed(), listing("1209/7f21"));

    // The assist connects and is grabbed, so it is added too.
    let assist = FakePad::new("Listed Assist", VENDOR, 0x7f22).unwrap();
    in_phase(&client, "couch", Phase::Running).await;
    eventually(
        "Steam was never told of a pad that came later",
        async || listed() == listing("1209/7f21,1209/7f22"),
    )
    .await;

    // While the assist is away the setup waits for it, and Steam's file
    // is left as it is. Anything the daemon was going to write would
    // have been written by the time the setup is published as held.
    drop(assist);
    in_phase(&client, "couch", Phase::Held).await;
    assert_eq!(listed(), listing("1209/7f21,1209/7f22"));

    // Another pad becomes the assist while the setup runs. By the time
    // the put is answered, its setup has taken the change, the new pad
    // is in the blacklist and the old one isn't.
    let kept = client
        .put_profile("couch", &priority(0x7f21, 0x7f23))
        .await
        .unwrap();
    assert!(
        !kept
            .taken
            .expect("the setup running it took the change")
            .disruptive
    );
    assert_eq!(listed(), listing("1209/7f21,1209/7f23"));

    // The hiding service starts. Each pad that was grabbed because the
    // service was missing is now hidden, and is removed from the
    // blacklist.
    let _hider = ctrlassist_test::FakeHider::listen(&socket.with_file_name("hider.sock")).unwrap();
    eventually("a pad hidden since stayed in Steam's list", async || {
        listed() == listing("")
    })
    .await;
    assert!(
        client
            .list_pads()
            .unwrap()
            .iter()
            .all(|pad| { pad.setup.is_none() || pad.hidden })
    );
    daemon.stop().await;
    assert_eq!(listed(), listing(""));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_hiding_service_that_starts_after_the_daemon_is_found_when_it_is_needed() {
    const TEST: &str = "a_hiding_service_that_starts_after_the_daemon_is_found_when_it_is_needed";
    if !can_make_pads(TEST) {
        return;
    }
    let _primary = FakePad::new("Late Primary", VENDOR, 0x8b01).unwrap();
    let _assist = FakePad::new("Late Assist", VENDOR, 0x8b02).unwrap();
    let (_dir, socket) = socket();
    let daemon = start_daemon(&socket).await;
    let client = hydrated(&socket).await;
    let hiding = |client: &DaemonClient| client.daemon_state().unwrap().unwrap().hiding;
    hiding_is(&client, ctrlassist::Hiding::Grab).await;

    // The service starts only now. The next setup's pads are hidden
    // through it, and the daemon reports that pads are hidden that way.
    let hider = ctrlassist_test::FakeHider::listen(&socket.with_file_name("hider.sock")).unwrap();
    client
        .put_profile("couch", &priority(0x8b01, 0x8b02))
        .await
        .unwrap();
    client.start_setup("couch").await.unwrap();
    in_phase(&client, "couch", Phase::Running).await;
    assert_eq!(asked(&hider).len(), 2, "{:?}", hider.asked());
    eventually("the daemon never said it found the service", async || {
        hiding(&client) == ctrlassist::Hiding::Service
    })
    .await;
    // The daemon also reports the service's version, which the service
    // gives when it is found.
    assert_eq!(
        client.daemon_state().unwrap().unwrap().hider_version,
        Some(env!("CARGO_PKG_VERSION").to_string())
    );
    client.stop_setup("couch").await.unwrap();

    // The service is restarted, and nothing the daemon had from it
    // remains. Each pad is hidden on a connection made for it, so the
    // next setup to start hides its pads through the service that is
    // running now.
    drop(hider);
    let hider = ctrlassist_test::FakeHider::listen(&socket.with_file_name("hider.sock")).unwrap();
    client.start_setup("couch").await.unwrap();
    in_phase(&client, "couch", Phase::Running).await;
    client.stop_setup("couch").await.unwrap();
    let before = asked(&hider).len();
    client.start_setup("couch").await.unwrap();
    in_phase(&client, "couch", Phase::Running).await;
    let hides = asked(&hider)[before..]
        .iter()
        .filter(|asked| matches!(asked, ctrlassist_test::Asked::Hide(_)))
        .count();
    assert_eq!(hides, 2, "{:?}", hider.asked());
    client.stop_setup("couch").await.unwrap();
    daemon.stop().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn with_the_hiding_service_a_setup_s_pads_are_hidden_reopened_and_restored() {
    use ctrlassist_test::Asked;
    const TEST: &str = "with_the_hiding_service_a_setup_s_pads_are_hidden_reopened_and_restored";
    if !can_make_pads(TEST) {
        return;
    }
    let mut primary = FakePad::new("Hide Primary", VENDOR, 0x8001).unwrap();
    let assist = FakePad::new("Hide Assist", VENDOR, 0x8002).unwrap();
    let (_dir, socket) = socket();
    let hider = ctrlassist_test::FakeHider::listen(&socket.with_file_name("hider.sock")).unwrap();
    let daemon = start_daemon(&socket).await;
    let client = hydrated(&socket).await;
    hiding_is(&client, ctrlassist::Hiding::Service).await;
    client
        .put_profile("couch", &priority(0x8001, 0x8002))
        .await
        .unwrap();
    let primary_id = "model:1209:8001:Hide Primary".to_string();
    let assist_id = "model:1209:8002:Hide Assist".to_string();

    // On the start, each pad was handed to the service, in the order of
    // the sources, and is published as hidden.
    client.start_setup("couch").await.unwrap();
    let setup = in_phase(&client, "couch", Phase::Running).await;
    assert_eq!(
        asked(&hider),
        [
            Asked::Hide(assist_id.clone()),
            Asked::Hide(primary_id.clone())
        ]
    );
    eventually("the pads never said they were hidden", async || {
        client
            .list_pads()
            .unwrap()
            .iter()
            .filter(|pad| pad.setup.as_deref() == Some("couch"))
            .all(|pad| pad.hidden)
    })
    .await;
    // The setup reads the pads through the descriptors the service
    // handed back.
    let mut game = game(&setup).await;
    primary.south(true).unwrap();
    south_is(&mut game, true).await;
    primary.south(false).unwrap();
    south_is(&mut game, false).await;

    // A hidden pad that leaves and returns is opened again through the
    // service, and isn't hidden a second time.
    drop(assist);
    in_phase(&client, "couch", Phase::Held).await;
    let mut assist = FakePad::new("Hide Assist", VENDOR, 0x8002).unwrap();
    in_phase(&client, "couch", Phase::Running).await;
    // That is almost always the case. However, the daemon can hear from
    // the input thread that the pad went, and find a pad on its node
    // again, before udev has announced that the pad is back. The
    // service then says the pad is absent. The daemon hides it again
    // and gives up the earlier hide by closing the connection it was
    // made on, which the service notices a moment later. Either way,
    // the pad ends up hidden once.
    let as_it_should = |all: &[Asked]| {
        let reopened = all.last() == Some(&Asked::Reopen(assist_id.clone()));
        let afresh = all.ends_with(&[
            Asked::Reopen(assist_id.clone()),
            Asked::Hide(assist_id.clone()),
            Asked::Closed,
        ]);
        reopened || afresh
    };
    eventually("the service was never asked as it should be", async || {
        as_it_should(&asked(&hider))
    })
    .await;
    assist.south(true).unwrap();
    south_is(&mut game, true).await;

    // Once the setup is stopped, each pad is restored and no longer
    // published as hidden. The stop is answered once the setup's
    // virtual pads are gone, without waiting for the hiding service to
    // show the pads again. Each is published as hidden until the
    // service has confirmed that.
    client.stop_setup("couch").await.unwrap();
    eventually("the pads still said they were hidden", async || {
        client.list_pads().unwrap().iter().all(|pad| !pad.hidden)
    })
    .await;
    let mut restored: Vec<Asked> = hider
        .asked()
        .into_iter()
        .filter(|asked| matches!(asked, Asked::Restore(_)))
        .collect();
    restored.sort_by_key(|asked| format!("{asked:?}"));
    // The assist is restored twice if it was hidden again above.
    restored.dedup();
    assert_eq!(
        restored,
        [Asked::Restore(primary_id), Asked::Restore(assist_id)]
    );

    // A daemon that stops closes its connection to the service, which
    // is what makes the real service restore anything still hidden. The
    // stand-in records the close.
    client.start_setup("couch").await.unwrap();
    in_phase(&client, "couch", Phase::Running).await;
    daemon.stop().await;
    eventually("the connection never closed", async || {
        asked(&hider).last() == Some(&Asked::Closed)
    })
    .await;
}

/// Checks that a profile can ask for less than hiding even when the
/// hiding service is there. It can ask for a grab only, or for nothing,
/// so that a game reads the pad beside the virtual one. In neither case
/// is the service asked to hide a pad, or Steam's blacklist changed,
/// and changing from the grab to nothing restarts the setup.
#[tokio::test(flavor = "multi_thread")]
async fn a_profile_that_asks_for_less_than_hiding_is_left_with_what_it_asks() {
    use ctrlassist_test::Asked;
    const TEST: &str = "a_profile_that_asks_for_less_than_hiding_is_left_with_what_it_asks";
    if !can_make_pads(TEST) {
        return;
    }
    let mut primary = FakePad::new("Less Primary", VENDOR, 0x7f11).unwrap();
    let _assist = FakePad::new("Less Assist", VENDOR, 0x7f12).unwrap();
    let (_dir, socket) = socket();
    let hider = ctrlassist_test::FakeHider::listen(&socket.with_file_name("hider.sock")).unwrap();
    let steam = socket.with_file_name("config.vdf");
    let untouched = "\"InstallConfigStore\"\n{\n\t\"controller_blacklist\"\t\t\"28de/1142\"\n}\n";
    std::fs::write(&steam, untouched).unwrap();
    let daemon = start_daemon(&socket).await;
    let client = hydrated(&socket).await;
    let hid = |hider: &ctrlassist_test::FakeHider| {
        asked(hider)
            .iter()
            .any(|asked| matches!(asked, Asked::Hide(_)))
    };

    // With a grab only, no other program receives the pad's input, and
    // the service that could have hidden the pad isn't asked to.
    let grabbed = format!("{}hide = \"grab\"\n", priority(0x7f11, 0x7f12));
    client.put_profile("couch", &grabbed).await.unwrap();
    let mut other = bystander(&primary);
    client.start_setup("couch").await.unwrap();
    let setup = in_phase(&client, "couch", Phase::Running).await;
    assert!(!hid(&hider), "{:?}", asked(&hider));
    assert!(client.list_pads().unwrap().iter().all(|pad| !pad.hidden));
    let mut seen = game(&setup).await;
    primary.south(true).unwrap();
    south_is(&mut seen, true).await;
    other.read(|_| {}).unwrap();
    assert!(other.state().get(gamepad::SOUTH) < 0.5);
    primary.south(false).unwrap();
    south_is(&mut seen, false).await;

    // With neither, which takes a restart of the setup, a press is read
    // both through the virtual pad and on the pad itself.
    let visible = format!("{}hide = \"none\"\n", priority(0x7f11, 0x7f12));
    let kept = client.put_profile("couch", &visible).await.unwrap();
    assert!(
        kept.taken
            .expect("the setup running it took the change")
            .disruptive
    );
    let setup = in_phase(&client, "couch", Phase::Running).await;
    let mut seen = game(&setup).await;
    primary.south(true).unwrap();
    south_is(&mut seen, true).await;
    south_is(&mut other, true).await;
    assert!(!hid(&hider), "{:?}", asked(&hider));

    // Steam's blacklist was left as it was both times. It is only for a
    // pad that was meant to be hidden and couldn't be.
    assert_eq!(std::fs::read_to_string(&steam).unwrap(), untouched);
    client.stop_setup("couch").await.unwrap();
    daemon.stop().await;
}

/// Returns the choices of the one node of `setup` that selects, and the
/// number of the selected one.
fn selecting(setup: &Setup) -> (Vec<&str>, usize) {
    assert_eq!(setup.nodes.len(), 1, "{:?}", setup.nodes);
    let node = &setup.nodes[0];
    (
        node.choices.iter().map(String::as_str).collect(),
        node.selected,
    )
}

#[tokio::test(flavor = "multi_thread")]
async fn a_toggle_hands_over_when_asked_and_says_who_has_it() {
    const TEST: &str = "a_toggle_hands_over_when_asked_and_says_who_has_it";
    if !can_make_pads(TEST) {
        return;
    }
    let mut primary = FakePad::new("Toggle Primary", VENDOR, 0x8101).unwrap();
    let mut assist = FakePad::new("Toggle Assist", VENDOR, 0x8102).unwrap();
    let (_dir, socket) = socket();
    let daemon = start_daemon(&socket).await;
    let client = hydrated(&socket).await;
    let toggle = priority(0x8101, 0x8102).replace("priority", "toggle");
    client.put_profile("turns", &toggle).await.unwrap();
    client.start_setup("turns").await.unwrap();
    let selected = async |wanted: usize| {
        eventually(&format!("choice {wanted} never was selected"), async || {
            client.setup("turns").unwrap().is_some_and(|setup| {
                setup
                    .nodes
                    .first()
                    .is_some_and(|node| node.selected == wanted)
            })
        })
        .await;
    };

    // It starts with the primary, and publishes the choices there are.
    selected(0).await;
    let setup = in_phase(&client, "turns", Phase::Running).await;
    assert_eq!(setup.nodes[0].name, "mux");
    assert_eq!(selecting(&setup), (vec!["primary", "assist"], 0));
    let mut game = game(&setup).await;
    assist.south(true).unwrap();
    primary.left_x(i16::MAX).unwrap();
    let primary_has_it = async |game: &mut Pad, has: bool| {
        let deadline = tokio::time::Instant::now() + Duration::from_secs(20);
        loop {
            game.read(|_| {}).unwrap();
            let south = game.state().get(gamepad::SOUTH) > 0.5;
            let stick = game.state().get(gamepad::LEFT_X) > 0.5;
            if (stick, south) == (has, !has) {
                return;
            }
            assert!(
                tokio::time::Instant::now() < deadline,
                "the virtual pad never followed the {}",
                if has { "primary" } else { "assist" }
            );
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    };
    primary_has_it(&mut game, true).await;

    // The assist is selected by name: the button it holds arrives, and
    // the primary's stick is released.
    client
        .select_choice("turns", "mux", Some("assist"))
        .await
        .unwrap();
    selected(1).await;
    primary_has_it(&mut game, false).await;
    // Selecting it again changes nothing. Selecting without naming a
    // choice moves to the next one, and wraps around.
    client
        .select_choice("turns", "mux", Some("assist"))
        .await
        .unwrap();
    client.select_choice("turns", "mux", None).await.unwrap();
    selected(0).await;
    primary_has_it(&mut game, true).await;
    // A choice can also be selected by its number.
    client
        .select_choice("turns", "mux", Some("1"))
        .await
        .unwrap();
    selected(1).await;

    // A choice that doesn't exist is refused, and the refusal says what
    // can be selected.
    let refused = client
        .select_choice("turns", "mux", Some("nobody"))
        .await
        .unwrap_err();
    assert_eq!(refused.rpc_code(), Some(ErrorCode::BadRequest));
    assert!(refused.to_string().contains("primary, assist"), "{refused}");
    let refused = client
        .select_choice("turns", "mux", Some("2"))
        .await
        .unwrap_err();
    assert_eq!(refused.rpc_code(), Some(ErrorCode::BadRequest));
    let refused = client
        .select_choice("turns", "other", None)
        .await
        .unwrap_err();
    assert!(refused.to_string().contains("those are mux"), "{refused}");
    let refused = client
        .select_choice("nothing", "mux", None)
        .await
        .unwrap_err();
    assert_eq!(refused.rpc_code(), Some(ErrorCode::UnknownSetup));

    // A setup that blends its pads has nothing to select.
    client.stop_setup("turns").await.unwrap();
    client
        .put_profile("both", &priority(0x8101, 0x8102))
        .await
        .unwrap();
    client.start_setup("both").await.unwrap();
    let setup = in_phase(&client, "both", Phase::Running).await;
    assert!(setup.nodes.is_empty());
    let refused = client.select_choice("both", "mux", None).await.unwrap_err();
    assert!(
        refused
            .to_string()
            .contains("no node of the setup both selects"),
        "{refused}"
    );
    daemon.stop().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_profile_that_asks_to_starts_by_itself_once_its_pads_are_there() {
    const TEST: &str = "a_profile_that_asks_to_starts_by_itself_once_its_pads_are_there";
    if !can_make_pads(TEST) {
        return;
    }
    let _primary = FakePad::new("Auto Primary", VENDOR, 0x8201).unwrap();
    let (_dir, socket) = socket();
    let daemon = start_daemon(&socket).await;
    let client = hydrated(&socket).await;
    let profile = format!("{}managed = true\n", priority(0x8201, 0x8202));
    // The daemon answers requests in order, and before it takes the
    // next request it starts whatever a put or a new pad allows it to.
    // Its answer here therefore says whether it started anything.
    let absent = async |client: &DaemonClient| {
        let asked = client.update_setup("couch", false).await.unwrap_err();
        assert_eq!(asked.rpc_code(), Some(ErrorCode::UnknownSetup));
        eventually(
            "a setup the daemon doesn't have stayed listed",
            async || client.setup("couch").unwrap().is_none(),
        )
        .await;
    };

    // Put with a pad missing, the profile waits. Started by hand it
    // would be held, but it starts by itself only when it can run.
    client.put_profile("couch", &profile).await.unwrap();
    absent(&client).await;
    // A pad the profile doesn't name changes nothing.
    let _bystander = FakePad::new("Auto Bystander", VENDOR, 0x8203).unwrap();
    eventually("the bystander never was listed", async || {
        let pads = client.list_pads().unwrap();
        pads.iter().any(|pad| pad.name == "Auto Bystander")
    })
    .await;
    absent(&client).await;

    // When the last of its pads connects, it starts and runs.
    let assist = FakePad::new("Auto Assist", VENDOR, 0x8202).unwrap();
    in_phase(&client, "couch", Phase::Running).await;

    // Once stopped by hand it stays stopped, whatever other pads
    // connect.
    client.stop_setup("couch").await.unwrap();
    let _another = FakePad::new("Auto Another", VENDOR, 0x8204).unwrap();
    absent(&client).await;

    // When one of its own pads is plugged in again, it starts again.
    drop(assist);
    eventually("the assist never left", async || {
        client
            .list_pads()
            .unwrap()
            .iter()
            .any(|pad| pad.product == 0x8202 && !pad.connected)
    })
    .await;
    let _assist = FakePad::new("Auto Assist", VENDOR, 0x8202).unwrap();
    in_phase(&client, "couch", Phase::Running).await;

    // A daemon that starts with the pads already there starts it at
    // once.
    daemon.stop().await;
    eventually("the setup outlived the daemon", async || {
        client.setup("couch").unwrap().is_none()
    })
    .await;
    let daemon = start_daemon(&socket).await;
    in_phase(&client, "couch", Phase::Running).await;

    // Putting the profile again while it runs doesn't start it twice.
    // Put without `managed` and then stopped, it no longer starts by
    // itself.
    client.put_profile("couch", &profile).await.unwrap();
    client.stop_setup("couch").await.unwrap();
    client
        .put_profile("couch", &priority(0x8201, 0x8202))
        .await
        .unwrap();
    absent(&client).await;
    // Put with `managed` while its pads are there, it starts right
    // away.
    client.put_profile("couch", &profile).await.unwrap();
    in_phase(&client, "couch", Phase::Running).await;
    daemon.stop().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn an_update_is_taken_as_the_setup_runs_or_restarts_it_and_says_which() {
    const TEST: &str = "an_update_is_taken_as_the_setup_runs_or_restarts_it_and_says_which";
    if !can_make_pads(TEST) {
        return;
    }
    let mut primary = FakePad::new("Update Primary", VENDOR, 0x8401).unwrap();
    let _assist = FakePad::new("Update Assist", VENDOR, 0x8402).unwrap();
    let (_dir, socket) = socket();
    let daemon = start_daemon(&socket).await;
    let client = hydrated(&socket).await;
    let blended = priority(0x8401, 0x8402);
    client.put_profile("couch", &blended).await.unwrap();
    let unknown = client.update_setup("couch", true).await.unwrap_err();
    assert_eq!(unknown.rpc_code(), Some(ErrorCode::UnknownSetup));
    client.start_setup("couch").await.unwrap();
    let before = in_phase(&client, "couch", Phase::Running).await;
    let mut game_before = game(&before).await;
    let phys = phys_of(Path::new(before.sinks[0].node.as_deref().unwrap())).unwrap();
    assert!(before.nodes.is_empty());
    primary.south(true).unwrap();
    south_is(&mut game_before, true).await;

    assert!(!before.stale);
    // Putting a profile has the setup that runs it take the change up
    // before the put is answered. The same pads into the same virtual
    // pad needs no restart: the game keeps the same virtual pad, which
    // still holds what the primary holds, and the setup now has a node
    // that selects.
    let toggle = blended.replace("priority", "toggle");
    let kept = client.put_profile("couch", &toggle).await.unwrap();
    assert_eq!(kept.untaken, None);
    assert!(
        !kept
            .taken
            .expect("the setup running it took the change")
            .disruptive
    );
    eventually(
        "the setup never said what its new node selects",
        async || {
            client
                .setup("couch")
                .unwrap()
                .is_some_and(|setup| setup.nodes.len() == 1)
        },
    )
    .await;
    let taken = client.setup("couch").unwrap().unwrap();
    assert_eq!(taken.sinks[0].node, before.sinks[0].node);
    assert!(!taken.stale, "it runs the kept profile again");
    assert!(phys_connected(&phys));
    south_is(&mut game_before, true).await;
    // The new graph is the one in use: once the assist is selected, the
    // primary's press no longer reaches the game, on the same virtual
    // pad.
    client
        .select_choice("couch", "mux", Some("assist"))
        .await
        .unwrap();
    south_is(&mut game_before, false).await;
    // A further change keeps whoever was selected.
    let kept = client
        .put_profile("couch", &format!("{toggle}managed = true\n"))
        .await
        .unwrap();
    assert!(
        !kept
            .taken
            .expect("the setup running it took the change")
            .disruptive
    );
    eventually("the toggle didn't stay with the assist", async || {
        client
            .setup("couch")
            .unwrap()
            .is_some_and(|setup| setup.nodes.len() == 1 && setup.nodes[0].selected == 1)
    })
    .await;
    south_is(&mut game_before, false).await;

    // Another identity needs another virtual pad, so the setup is
    // started again on the profile as it is kept now. The old virtual
    // pad is gone by the time of the put's reply, and the new setup has
    // a node that selects.
    assert!(phys_connected(&phys));
    let kept = client
        .put_profile("couch", &format!("{toggle}identity = \"xbox\"\n"))
        .await
        .unwrap();
    assert!(
        kept.taken
            .expect("the setup running it took the change")
            .disruptive
    );
    assert!(
        !phys_connected(&phys),
        "the old virtual pad outlived the update"
    );
    let after = in_phase(&client, "couch", Phase::Running).await;
    eventually("the new setup never said what it selects", async || {
        client
            .setup("couch")
            .unwrap()
            .is_some_and(|setup| setup.nodes.len() == 1)
    })
    .await;
    assert!(after.sources.iter().all(|source| source.present));
    assert_eq!(after.sinks[0].identity, "xbox");
    // The game's old virtual pad is gone for good.
    let deadline = tokio::time::Instant::now() + Duration::from_secs(20);
    while game_before.read(|_| {}).is_ok() {
        assert!(
            tokio::time::Instant::now() < deadline,
            "the game still read the old virtual pad"
        );
        tokio::time::sleep(Duration::from_millis(10)).await;
    }

    // If the profile is now invalid, or gone, the running setup is left
    // as it was.
    let node = after.sinks[0].node.clone();
    client.delete_profile("couch").await.unwrap();
    let gone = client.update_setup("couch", true).await.unwrap_err();
    assert_eq!(gone.rpc_code(), Some(ErrorCode::UnknownProfile));
    // Its profile is gone, so the setup is stale once the daemon has
    // published that.
    let stale = setup_once(&client, "couch", |setup| setup.stale).await;
    assert_eq!(stale.sinks[0].node, node);
    daemon.stop().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn another_pad_is_taken_as_the_setup_runs_and_the_one_given_up_is_shown_again() {
    use ctrlassist_test::Asked;
    const TEST: &str = "another_pad_is_taken_as_the_setup_runs_and_the_one_given_up_is_shown_again";
    if !can_make_pads(TEST) {
        return;
    }
    let mut primary = FakePad::new("Change Primary", VENDOR, 0x8901).unwrap();
    let mut assist = FakePad::new("Change Assist", VENDOR, 0x8902).unwrap();
    let mut third = FakePad::new("Change Third", VENDOR, 0x8903).unwrap();
    let id = |product: u16, name: &str| format!("model:1209:{product:04x}:{name}");
    let (_dir, socket) = socket();
    let hider = ctrlassist_test::FakeHider::listen(&socket.with_file_name("hider.sock")).unwrap();
    let daemon = start_daemon(&socket).await;
    let client = hydrated(&socket).await;
    client
        .put_profile("couch", &priority(0x8901, 0x8902))
        .await
        .unwrap();
    client.start_setup("couch").await.unwrap();
    let before = in_phase(&client, "couch", Phase::Running).await;
    let mut game = game(&before).await;
    let user = |pad: &str| {
        let pads = client.list_pads().unwrap();
        let pad = pads.iter().find(|known| known.id == pad).unwrap();
        (pad.setup.clone(), pad.hidden)
    };

    // The third pad becomes the assist without a restart, on the
    // virtual pad the game already has. The third pad is hidden, the
    // primary is left as it is, and the old assist is shown again only
    // once nothing of the daemon's reads it.
    let kept = client
        .put_profile("couch", &priority(0x8901, 0x8903))
        .await
        .unwrap();
    assert!(
        !kept
            .taken
            .expect("the setup running it took the change")
            .disruptive
    );
    let (third_id, primary_id) = (id(0x8903, "Change Third"), id(0x8901, "Change Primary"));
    let after = setup_once(&client, "couch", |setup| {
        setup.sources[0].pad.as_deref() == Some(third_id.as_str())
    })
    .await;
    assert_eq!(after.phase, Phase::Running);
    assert_eq!(after.sinks[0].node, before.sinks[0].node);
    let pads: Vec<Option<&str>> = after
        .sources
        .iter()
        .map(|source| source.pad.as_deref())
        .collect();
    assert_eq!(pads, [Some(third_id.as_str()), Some(primary_id.as_str())]);
    // The update is answered once the old assist has been released.
    // That pad is still published as hidden until the service has shown
    // it again.
    eventually("the pads never said whose they are", async || {
        user(&third_id) == (Some("couch".to_string()), true)
            && user(&id(0x8902, "Change Assist")) == (None, false)
    })
    .await;
    assert_eq!(
        asked(&hider)[2..],
        [
            Asked::Hide(id(0x8903, "Change Third")),
            Asked::Restore(id(0x8902, "Change Assist"))
        ]
    );

    // The pad that was given up no longer reaches the game, and the
    // other two do.
    assist.south(true).unwrap();
    third.south(true).unwrap();
    south_is(&mut game, true).await;
    third.south(false).unwrap();
    south_is(&mut game, false).await;
    primary.south(true).unwrap();
    south_is(&mut game, true).await;
    primary.south(false).unwrap();
    south_is(&mut game, false).await;

    // The two pads swap roles, and no pad is opened or shown again for
    // that.
    let before = asked(&hider).len();
    let kept = client
        .put_profile("couch", &priority(0x8903, 0x8901))
        .await
        .unwrap();
    assert!(
        !kept
            .taken
            .expect("the setup running it took the change")
            .disruptive
    );
    assert_eq!(asked(&hider).len(), before);
    let swapped = setup_once(&client, "couch", |setup| {
        let primary = setup.sources.iter().find(|source| source.name == "primary");
        primary.is_some_and(|source| source.pad.as_deref() == Some(third_id.as_str()))
    })
    .await;
    assert!(swapped.sources.iter().all(|source| source.present));

    // A pad that another setup has can't be taken, and the setup stays
    // as it is.
    client
        .put_profile("solo", "mode = \"multicast\"\npad = \"model:1209:8902\"\n")
        .await
        .unwrap();
    client.start_setup("solo").await.unwrap();
    in_phase(&client, "solo", Phase::Running).await;
    let exact = format!(
        "mode = \"priority\"\nprimary = \"{}\"\nassist = \"{third_id}\"\n",
        id(0x8902, "Change Assist")
    );
    // The profile is kept all the same, and the put says why its setup
    // runs what it had.
    let kept = client.put_profile("couch", &exact).await.unwrap();
    assert_eq!(kept.taken, None);
    let in_use = kept.untaken.expect("the setup didn't take the change");
    assert_eq!(in_use.code, ErrorCode::PadInUse);
    assert!(!kept.owed);
    // And the setup says why it runs another text than is kept, in the
    // words the put was told.
    // Until the change was given up it said only that it hadn't taken
    // it yet, which the client may have heard first.
    let behind = setup_once(&client, "couch", |setup| {
        setup.behind.as_deref() == Some(in_use.message.as_str())
    })
    .await;
    assert!(behind.stale);
    assert_eq!(
        client.setup("couch").unwrap().unwrap().sources,
        swapped.sources
    );
    daemon.stop().await;
}

/// Returns the names in sysfs of the input devices that belong to the
/// same pad as a raw node. The kernel's Steam Controller driver removes
/// them while the raw node is open, and makes them again under new
/// names when it closes. The raw node belongs to a second HID device
/// that the driver makes beside the pad's own, and both report the same
/// physical location.
fn input_devices_beside(raw: &str) -> Vec<String> {
    let name = Path::new(raw).file_name().unwrap();
    let client = Path::new("/sys/class/hidraw").join(name).join("device");
    let client = std::fs::canonicalize(client).unwrap();
    let phys_of = |device: &Path| {
        let uevent = std::fs::read_to_string(device.join("uevent")).unwrap_or_default();
        let phys = uevent.lines().find(|line| line.starts_with("HID_PHYS="));
        phys.map(str::to_string)
    };
    let phys = phys_of(&client).expect("a HID device says where it is");
    let mut found = Vec::new();
    for device in std::fs::read_dir(client.parent().unwrap())
        .unwrap()
        .filter_map(Result::ok)
    {
        if phys_of(&device.path()).as_ref() != Some(&phys) {
            continue;
        }
        let Ok(inputs) = std::fs::read_dir(device.path().join("input")) else {
            continue;
        };
        found.extend(
            inputs
                .filter_map(Result::ok)
                .map(|input| input.file_name().into_string().unwrap()),
        );
    }
    found.sort();
    found
}

/// Checks that identifying a virtual pad of each identity this machine
/// can make buzzes the pad behind it, and that a virtual Steam
/// Controller's gamepad isn't taken away from games by it. The daemon
/// buzzes through the input thread and doesn't open the virtual pad's
/// own node: opening it would make a Steam Controller's driver take
/// the gamepad away, and a DualSense's node has no rumble where the
/// kernel's driver was built without it.
#[tokio::test(flavor = "multi_thread")]
async fn a_virtual_pad_of_any_identity_is_identified_by_the_pad_behind_it() {
    const TEST: &str = "a_virtual_pad_of_any_identity_is_identified_by_the_pad_behind_it";
    if !can_make_pads(TEST) {
        return;
    }
    let fake = ctrlassist_test::RumblePad::new("Identity Rumble Pad", VENDOR, 0x8521).unwrap();
    let (_dir, socket) = socket();
    let daemon = start_daemon(&socket).await;
    let client = hydrated(&socket).await;
    for identity in ["generic", "xbox", "dualsense", "steam-controller"] {
        let made = match identity {
            "dualsense" => ctrlassist_test::can_make_hid_pads(TEST),
            "steam-controller" => ctrlassist_test::can_make_steam_pads(TEST),
            _ => true,
        };
        if !made {
            continue;
        }
        let toml = format!(
            "mode = \"multicast\"\npad = \"model:1209:8521\"\noutputs = 1\nidentity = \"{identity}\"\n"
        );
        client.put_profile("solo", &toml).await.unwrap();
        client.start_setup("solo").await.unwrap();
        let setup = in_phase(&client, "solo", Phase::Running).await;
        let node = setup.sinks[0].node.clone().unwrap();
        let raw = node.starts_with("/dev/hidraw");
        assert_eq!(raw, identity == "steam-controller", "{node}");
        let beside = raw.then(|| input_devices_beside(&node));
        assert!(
            beside.as_ref().is_none_or(|beside| beside.len() == 2),
            "the gamepad and its motion: {beside:?}"
        );

        let before = fake.motors().len();
        let virtual_pad = ctrlassist_protocol::rpc::virtual_pad("solo", &setup.sinks[0].name);
        client
            .identify_pad(&virtual_pad, Duration::from_millis(200))
            .await
            .unwrap_or_else(|error| unreachable!("{identity}: {error}"));
        eventually("the virtual pad's buzz never reached the pad", async || {
            let felt = &fake.motors()[before..];
            felt.contains(&(0xa000, 0xa000)) && felt.last() == Some(&(0, 0))
        })
        .await;
        // Identifying it didn't take its gamepad away from games.
        assert_eq!(raw.then(|| input_devices_beside(&node)), beside);
        client.stop_setup("solo").await.unwrap();
        eventually("the setup never stopped", async || {
            client.setup("solo").unwrap().is_none()
        })
        .await;
    }
    daemon.stop().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_pad_in_a_setup_is_buzzed_through_the_setup() {
    const TEST: &str = "a_pad_in_a_setup_is_buzzed_through_the_setup";
    if !can_make_pads(TEST) {
        return;
    }
    let fake = ctrlassist_test::RumblePad::new("Setup Rumble Pad", VENDOR, 0x8501).unwrap();
    let (_dir, socket) = socket();
    // With the real hiding service, the daemon's only way to reach the
    // pad would be the descriptor its setup holds. The stand-in hides
    // nothing.
    let _hider = ctrlassist_test::FakeHider::listen(&socket.with_file_name("hider.sock")).unwrap();
    let daemon = start_daemon(&socket).await;
    let client = hydrated(&socket).await;
    client
        .put_profile(
            "solo",
            "mode = \"multicast\"\npad = \"model:1209:8501\"\noutputs = 2\n",
        )
        .await
        .unwrap();
    client.start_setup("solo").await.unwrap();
    let setup = in_phase(&client, "solo", Phase::Running).await;
    assert_eq!(setup.sinks.len(), 2);

    let asked = std::time::Instant::now();
    client
        .identify_pad("model:1209:8501", Duration::from_millis(200))
        .await
        .unwrap();
    // The daemon opens the pad to look at it before taking it. Opening
    // uploads a rumble effect and closing erases it, and the kernel
    // stops an effect before erasing it, so the fake may record a stop
    // before the buzz. Those leading stops are skipped, so this starts
    // at the buzz.
    let felt = || -> Vec<_> {
        fake.motors()
            .into_iter()
            .skip_while(|motors| *motors == (0, 0))
            .collect()
    };
    eventually("the buzz never ended", async || felt().len() >= 2).await;
    assert_eq!(felt(), [(0xa000, 0xa000), (0, 0)]);
    assert!(asked.elapsed() >= Duration::from_millis(200));

    // Identifying a virtual pad of the setup buzzes the pad behind it,
    // which is where the setup sends a game's rumble.
    let virtual_pad = ctrlassist_protocol::rpc::virtual_pad("solo", &setup.sinks[0].name);
    client
        .identify_pad(&virtual_pad, Duration::from_millis(200))
        .await
        .unwrap();
    eventually("the virtual pad's buzz never reached the pad", async || {
        felt().len() >= 4
    })
    .await;
    let felt = felt();
    assert_ne!(felt[2], (0, 0), "{felt:?}");
    assert_eq!(felt.last(), Some(&(0, 0)), "{felt:?}");
    // A virtual pad that no setup has is refused.
    let none = client
        .identify_pad("virtual:solo/nothing", Duration::from_millis(200))
        .await
        .unwrap_err();
    assert_eq!(none.rpc_code(), Some(ErrorCode::UnknownPad));
    daemon.stop().await;
}

/// Checks that a setup takes only the pad it is waiting for. The kernel
/// gives a freed node to the next pad that connects, so the node a pad
/// was last seen on can belong to another pad before the daemon has
/// heard that the first one left.
#[tokio::test(flavor = "multi_thread")]
async fn a_setup_never_takes_another_pad_that_got_its_pad_s_node() {
    const TEST: &str = "a_setup_never_takes_another_pad_that_got_its_pad_s_node";
    if !can_make_pads(TEST) {
        return;
    }
    let _primary = FakePad::new("Node Primary", VENDOR, 0x8601).unwrap();
    let (_dir, socket) = socket();
    let daemon = start_daemon(&socket).await;
    let client = hydrated(&socket).await;
    client
        .put_profile("couch", &priority(0x8601, 0x8602))
        .await
        .unwrap();
    client.start_setup("couch").await.unwrap();
    in_phase(&client, "couch", Phase::Held).await;

    // In each round the assist connects and leaves, and a pad of
    // another model connects at once, which the kernel may give the
    // node number the assist had.
    for round in 0..12 {
        let assist = FakePad::new("Node Assist", VENDOR, 0x8602).unwrap();
        in_phase(&client, "couch", Phase::Running).await;
        drop(assist);
        let _stranger = FakePad::new(&format!("Node Stranger {round}"), VENDOR, 0x8603).unwrap();
        let setup = in_phase(&client, "couch", Phase::Held).await;
        assert_eq!(
            setup.sources[0].pad.as_deref(),
            Some("model:1209:8602:Node Assist")
        );
        // Long enough for a wrong pad to have been taken, if one were
        // going to be.
        tokio::time::sleep(Duration::from_millis(50)).await;
        let setup = client.setup("couch").unwrap().unwrap();
        assert!(!setup.sources[0].present, "round {round}: {setup:?}");
        let stranger = client
            .list_pads()
            .unwrap()
            .into_iter()
            .find(|pad| pad.product == 0x8603 && pad.connected);
        assert!(
            stranger.is_none_or(|pad| pad.setup.is_none()),
            "round {round}: a stranger was taken into the setup"
        );
    }
    daemon.stop().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_connected_dualsense_is_copied_and_virtual_ones_are_made_from_it() {
    use ctrlassist_test::Asked;
    const TEST: &str = "a_connected_dualsense_is_copied_and_virtual_ones_are_made_from_it";
    if !ctrlassist_test::can_make_hid_pads(TEST) {
        return;
    }
    let real = ctrlassist_test::FakeDualSense::new(0x01).unwrap();
    // The stand-in service hands over a raw node only if this user can
    // open it, which depends on the machine's own rules.
    let raw = ctrlassist_test::raw_node_of(real.event_node());
    let raw = raw.expect("a DualSense its driver has bound has a raw node");
    if !ctrlassist_test::can_open_raw(TEST, &raw, true) {
        return;
    }
    let id = "address:02:ca:7e:00:51:01";
    let (_dir, socket) = socket();
    let hider = ctrlassist_test::FakeHider::listen(&socket.with_file_name("hider.sock")).unwrap();
    let daemon = start_daemon(&socket).await;
    let client = hydrated(&socket).await;
    let offered = |client: &DaemonClient| {
        let identities = client.list_identities().unwrap();
        let dualsense = identities
            .iter()
            .find(|identity| identity.id == "dualsense");
        dualsense.is_some_and(|identity| identity.available)
    };

    // A virtual pad can have the DualSense identity from the start. The
    // pad was connected when the daemon started, so it is copied, and
    // virtual ones are made from its data instead of the shipped data.
    assert!(offered(&client));
    let kept = socket
        .with_file_name("state")
        .join("identities/dualsense.toml");
    eventually("the DualSense never was copied", async || kept.exists()).await;
    let copied = std::fs::read_to_string(&kept).unwrap();
    // One pad is copied: this one, or a real one if the machine has one
    // connected. If a real one can't be copied, for example because
    // something has it hidden, the service is asked about it first and
    // then about this one.
    let asked = hider.asked();
    assert!(
        !asked.is_empty() && asked.iter().all(|asked| matches!(asked, Asked::Raw(_))),
        "{asked:?}"
    );

    // One pad is played as two virtual DualSenses.
    client
        .put_profile(
            "twin",
            "mode = \"multicast\"\npad = \"02:ca:7e:00:51:01\"\nidentity = \"dualsense\"\n",
        )
        .await
        .unwrap();
    client.start_setup("twin").await.unwrap();
    let setup = in_phase(&client, "twin", Phase::Running).await;
    assert_eq!(setup.sinks.len(), 2);
    assert!(setup.sinks.iter().all(|sink| sink.identity == "dualsense"));
    assert_ne!(setup.sinks[0].node, setup.sinks[1].node);
    // Each is bound by the kernel's driver and has an address of its
    // own, and the daemon doesn't list either as a pad.
    let mut games = Vec::new();
    for sink in &setup.sinks {
        let file = File::open(sink.node.as_deref().unwrap()).unwrap();
        let pad = Pad::from_fd(OwnedFd::from(file)).unwrap();
        let ids = pad.identifiers().clone();
        assert_eq!((ids.vendor, ids.product), (0x054c, 0x0ce6));
        assert!(pad.is_own_output(), "{ids:?}");
        games.push((pad, ids.address));
    }
    assert_ne!(games[0].1, games[1].1);
    let known = client.list_pads().unwrap();
    assert!(known.iter().any(|pad| pad.id == id), "{known:?}");
    assert!(
        known
            .iter()
            .all(|pad| !pad.id.starts_with("address:02:ca:55:")),
        "{known:?}"
    );

    // Both games see what the pad does.
    real.south(true);
    for (game, _) in &mut games {
        south_is(game, true).await;
    }
    real.south(false);
    for (game, _) in &mut games {
        south_is(game, false).await;
    }

    // A pad whose raw node the daemon reads is mirrored with its
    // sensors and its touchpad, and so is a virtual pad with that pad's
    // identity. A DualSense has one touchpad, and no stick or grip that
    // senses a touch.
    let sensed = |snapshot: &PadSnapshot| {
        snapshot.motion.is_some()
            && snapshot.touchpad.is_some()
            && snapshot.second_touchpad.is_none()
            && snapshot.touched.is_empty()
    };
    let of_pad = client.mirror_pad(id);
    mirrored(&of_pad, "the pad's mirror never had its sensors", sensed).await;
    let made = format!("virtual:twin/{}", setup.sinks[0].name);
    let of_virtual = client.mirror_pad(&made);
    mirrored(
        &of_virtual,
        "the virtual pad's mirror never had its sensors",
        sensed,
    )
    .await;
    drop((of_pad, of_virtual));
    client.stop_setup("twin").await.unwrap();
    daemon.stop().await;
    drop(hider);
    drop(real);

    // The copied data is kept for the next daemon, which has no
    // DualSense to ask the service about.
    let daemon = start_daemon(&socket).await;
    let client = hydrated(&socket).await;
    assert!(offered(&client));
    assert_eq!(std::fs::read_to_string(&kept).unwrap(), copied);
    // If no DualSense was ever copied, a virtual one is made from the
    // shipped data.
    let _pad = FakePad::new("Shipped Pad", VENDOR, 0x8a01).unwrap();
    let (_other_dir, other) = crate::client::socket();
    let empty = start_daemon(&other).await;
    let fresh = hydrated(&other).await;
    assert!(offered(&fresh));
    fresh
        .put_profile(
            "solo",
            "mode = \"multicast\"\npad = \"model:1209:8a01\"\noutputs = 1\nidentity = \"dualsense\"\n",
        )
        .await
        .unwrap();
    fresh.start_setup("solo").await.unwrap();
    let solo = in_phase(&fresh, "solo", Phase::Running).await;
    let file = File::open(solo.sinks[0].node.as_deref().unwrap()).unwrap();
    let pad = Pad::from_fd(OwnedFd::from(file)).unwrap();
    assert_eq!(pad.identifiers().product, 0x0ce6);
    assert!(!other.with_file_name("state").join("identities").exists());
    fresh.stop_setup("solo").await.unwrap();
    empty.stop().await;
    daemon.stop().await;
}

/// Checks that what a game sends a virtual DualSense beyond rumble
/// reaches a real DualSense behind it, together with the rumble that
/// pad should have at that moment.
#[tokio::test(flavor = "multi_thread")]
async fn a_game_s_lights_reach_a_dualsense_behind_a_virtual_one() {
    use std::io::Write as _;
    const TEST: &str = "a_game_s_lights_reach_a_dualsense_behind_a_virtual_one";
    if !ctrlassist_test::can_make_hid_pads(TEST) {
        return;
    }
    let real = ctrlassist_test::FakeDualSense::new(0x02).unwrap();
    let raw = ctrlassist_test::raw_node_of(real.event_node());
    let raw = raw.expect("a DualSense its driver has bound has a raw node");
    if !ctrlassist_test::can_open_raw(TEST, &raw, true) {
        return;
    }
    let (_dir, socket) = socket();
    let hider = ctrlassist_test::FakeHider::listen(&socket.with_file_name("hider.sock")).unwrap();
    let daemon = start_daemon(&socket).await;
    let client = hydrated(&socket).await;
    client
        .put_profile(
            "solo",
            "mode = \"multicast\"\npad = \"02:ca:7e:00:51:02\"\noutputs = 1\nidentity = \"dualsense\"\n",
        )
        .await
        .unwrap();
    client.start_setup("solo").await.unwrap();
    let setup = in_phase(&client, "solo", Phase::Running).await;
    let id = "address:02:ca:7e:00:51:02".to_string();
    assert!(
        hider.asked().contains(&ctrlassist_test::Asked::RawOf(id)),
        "{:?}",
        hider.asked()
    );

    // A game rumbles and sets the lightbar through the virtual pad's
    // raw node, as SDL does.
    let node = setup.sinks[0].node.as_deref().unwrap();
    let virtual_raw = ctrlassist_test::raw_node_of(Path::new(node)).unwrap();
    let mut game = std::fs::OpenOptions::new()
        .write(true)
        .open(virtual_raw)
        .unwrap();
    let mut report = [0u8; 48];
    report[0] = 0x02;
    // First a rumble, marked with the older flags. It reaches the pad
    // marked the way that pad's firmware expects, which is the newer
    // way.
    (report[1], report[3], report[4]) = (0x03, 0x40, 0x80);
    game.write_all(&report).unwrap();
    let rumbling =
        |sent: &[u8]| sent[39] & 0x04 != 0 && sent[1] & 0x01 == 0 && sent[3..5] == [0x40, 0x80];
    eventually("the real pad never got the rumble", async || {
        real.outputs().last().is_some_and(|sent| rumbling(sent))
    })
    .await;
    // Then the lightbar's color, with the flag that says to apply it
    // and with the rumble unchanged. The pad gets the color and keeps
    // rumbling.
    report[2] = 0x04;
    (report[45], report[46], report[47]) = (0xff, 0x80, 0x10);
    game.write_all(&report).unwrap();
    eventually("the real pad never got the lightbar", async || {
        real.outputs().last().is_some_and(|sent| {
            sent[2] & 0x04 != 0 && sent[45..48] == [0xff, 0x80, 0x10] && rumbling(sent)
        })
    })
    .await;
    // The rumble ends when the game ends it, with a report whose flags
    // mark no rumble.
    report[1] = 0;
    game.write_all(&report).unwrap();
    eventually("the real pad's rumble never ended", async || {
        real.outputs()
            .last()
            .is_some_and(|sent| sent[39] & 0x04 == 0 && sent[1] & 0x01 == 0 && sent[3..5] == [0, 0])
    })
    .await;
    client.stop_setup("solo").await.unwrap();
    daemon.stop().await;
}

/// Checks that the daemon has closed a DualSense's raw node before it
/// asks the hiding service to show the pad again, and that the last
/// report the pad got turns off a game's trigger effects. The order
/// matters because a re-bind cuts off a write that hasn't been made
/// yet, and would leave the triggers as they were.
#[tokio::test(flavor = "multi_thread")]
async fn a_dualsense_is_left_at_rest_before_it_is_shown_again() {
    use std::io::Write as _;
    use std::sync::{Arc, Mutex};
    const TEST: &str = "a_dualsense_is_left_at_rest_before_it_is_shown_again";
    if !ctrlassist_test::can_make_hid_pads(TEST) {
        return;
    }
    let real = ctrlassist_test::FakeDualSense::new(0x03).unwrap();
    let raw = ctrlassist_test::raw_node_of(real.event_node());
    let raw = raw.expect("a DualSense its driver has bound has a raw node");
    if !ctrlassist_test::can_open_raw(TEST, &raw, true) {
        return;
    }
    let (_dir, socket) = socket();
    let hider = ctrlassist_test::FakeHider::listen(&socket.with_file_name("hider.sock")).unwrap();
    // Records, at each restore request, whether anything in this
    // process still had the pad's raw node open. The daemon runs in
    // this process, and its writer closes the node once it has written
    // its last report.
    let open_at_restore = Arc::new(Mutex::new(Vec::new()));
    let noted = Arc::clone(&open_at_restore);
    hider.before_restore(move || {
        let open = std::fs::read_dir("/proc/self/fd")
            .into_iter()
            .flatten()
            .flatten()
            .any(|fd| std::fs::read_link(fd.path()).is_ok_and(|node| node == raw));
        noted.lock().unwrap().push(open);
    });
    let daemon = start_daemon(&socket).await;
    let client = hydrated(&socket).await;
    client
        .put_profile(
            "solo",
            "mode = \"multicast\"\npad = \"02:ca:7e:00:51:03\"\noutputs = 1\nidentity = \"dualsense\"\n",
        )
        .await
        .unwrap();
    client.start_setup("solo").await.unwrap();
    let setup = in_phase(&client, "solo", Phase::Running).await;

    // A game stiffens the right trigger through the virtual pad's raw
    // node, as SDL does, with a resistance from the start of its
    // travel.
    let node = setup.sinks[0].node.as_deref().unwrap();
    let virtual_raw = ctrlassist_test::raw_node_of(Path::new(node)).unwrap();
    let mut game = std::fs::OpenOptions::new()
        .write(true)
        .open(virtual_raw)
        .unwrap();
    let mut report = [0u8; 48];
    (report[0], report[1]) = (0x02, 0x04);
    (report[11], report[12], report[13]) = (0x01, 0x00, 0xff);
    game.write_all(&report).unwrap();
    eventually("the real pad's trigger was never stiffened", async || {
        real.outputs()
            .last()
            .is_some_and(|sent| sent[1] & 0x04 != 0 && sent[11] == 0x01)
    })
    .await;

    client.stop_setup("solo").await.unwrap();
    let id = "address:02:ca:7e:00:51:03".to_string();
    eventually("the pad was never shown again", async || {
        hider
            .asked()
            .contains(&ctrlassist_test::Asked::Restore(id.clone()))
    })
    .await;
    assert_eq!(
        *open_at_restore.lock().unwrap(),
        [false],
        "the writer was through before the pad was shown again"
    );
    // The last report the pad got turned off both triggers' effects.
    eventually("the real pad was never left at rest", async || {
        real.outputs()
            .last()
            .is_some_and(|sent| sent[1] & 0x0c == 0x0c && sent[11] == 0x05 && sent[22] == 0x05)
    })
    .await;
    daemon.stop().await;
}

/// Checks that a reload updates a running setup to its profile as it is
/// on disk: while the setup runs if its virtual pads stay the same, and
/// by a restart if one must be made again.
#[tokio::test(flavor = "multi_thread")]
async fn a_reload_brings_a_running_setup_up_to_its_profile() {
    const TEST: &str = "a_reload_brings_a_running_setup_up_to_its_profile";
    if !can_make_pads(TEST) {
        return;
    }
    let _primary = FakePad::new("Reload Primary", VENDOR, 0x8d01).unwrap();
    let _assist = FakePad::new("Reload Assist", VENDOR, 0x8d02).unwrap();
    let (_dir, socket) = socket();
    let daemon = start_daemon(&socket).await;
    let client = hydrated(&socket).await;
    let blended = priority(0x8d01, 0x8d02);
    client.put_profile("couch", &blended).await.unwrap();
    client.start_setup("couch").await.unwrap();
    let before = in_phase(&client, "couch", Phase::Running).await;
    // Wait until udev has announced the virtual pad, because only then
    // can its physical location be read.
    let _game = game(&before).await;
    let phys = phys_of(Path::new(before.sinks[0].node.as_deref().unwrap())).unwrap();
    assert!(before.nodes.is_empty());
    let file = socket.with_file_name("config").join("profiles/couch.toml");

    // The virtual pad stays the same, so the setup takes the profile
    // while it runs.
    let toggle = blended.replace("priority", "toggle");
    std::fs::write(&file, &toggle).unwrap();
    let reloaded = client.reload().await.unwrap();
    assert_eq!(reloaded.changed, ["couch"]);
    assert_eq!(reloaded.updating, ["couch"]);
    eventually("the setup never took the reloaded profile", async || {
        client
            .setup("couch")
            .unwrap()
            .is_some_and(|setup| setup.nodes.len() == 1)
    })
    .await;
    assert_eq!(
        client.setup("couch").unwrap().unwrap().sinks[0].node,
        before.sinks[0].node
    );
    assert!(phys_connected(&phys));

    // Another identity restarts the setup.
    std::fs::write(&file, format!("{toggle}identity = \"xbox\"\n")).unwrap();
    assert_eq!(client.reload().await.unwrap().updating, ["couch"]);
    eventually(
        "the setup never restarted on the reloaded profile",
        async || {
            client.setup("couch").unwrap().is_some_and(|setup| {
                setup.phase == Phase::Running
                    && setup
                        .sinks
                        .first()
                        .is_some_and(|sink| sink.identity == "xbox")
            })
        },
    )
    .await;
    assert!(
        !phys_connected(&phys),
        "the old virtual pad outlived the reload"
    );

    // If the profile is now invalid, the running setup is left as it
    // was.
    std::fs::write(&file, "mode = \"priority\"\npad = \"model:1209:8d01\"\n").unwrap();
    let reloaded = client.reload().await.unwrap();
    assert_eq!(reloaded.wrong.len(), 1);
    // The last thing the reload does to the setup is to publish it as
    // stale, because the kept text differs from the one it runs. What
    // the setup runs is published with that.
    let still = setup_once(&client, "couch", |setup| setup.stale).await;
    assert_eq!(still.phase, Phase::Running);
    assert_eq!(still.sinks[0].identity, "xbox");
    daemon.stop().await;
}

/// Waits until `wanted` holds for the mirror's latest snapshot.
async fn mirrored(
    mirror: &ctrlassist::PadMirror,
    what: &str,
    wanted: impl Fn(&PadSnapshot) -> bool,
) {
    eventually(what, async || {
        mirror.latest().is_some_and(|newest| wanted(&newest))
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_running_setup_s_pads_and_virtual_pad_are_mirrored_while_watched() {
    const TEST: &str = "a_running_setup_s_pads_and_virtual_pad_are_mirrored_while_watched";
    if !can_make_pads(TEST) {
        return;
    }
    let mut primary = FakePad::new("Mirror Primary", VENDOR, 0x9501).unwrap();
    let mut assist = FakePad::new("Mirror Assist", VENDOR, 0x9502).unwrap();
    let (_dir, socket) = socket();
    let daemon = start_daemon(&socket).await;
    let client = hydrated(&socket).await;
    client
        .put_profile("couch", &priority(0x9501, 0x9502))
        .await
        .unwrap();

    // A pad's mirror holds nothing before a setup uses the pad.
    let of_primary = client.mirror_pad("model:1209:9501:Mirror Primary");
    primary.south(true).unwrap();
    client.start_setup("couch").await.unwrap();
    in_phase(&client, "couch", Phase::Running).await;

    // Once the setup is running, the mirror shows what the pad holds,
    // even though nothing on the pad has changed since the start. A pad
    // without sensors or a touchpad has no values for them.
    let south = |snapshot: &PadSnapshot| snapshot.is_held(SnapshotButton::South);
    mirrored(&of_primary, "the pad's mirror never held south", south).await;
    let newest = of_primary.latest().unwrap();
    assert_eq!(
        (newest.motion, newest.touchpad, newest.second_touchpad),
        (None, None, None)
    );

    // The virtual pad's mirror shows what a game is given, from either
    // pad.
    let of_virtual = client.mirror_pad("virtual:couch/virtual");
    mirrored(&of_virtual, "the virtual pad never held south", south).await;
    assist.left_x(i16::MAX).unwrap();
    mirrored(
        &of_virtual,
        "the virtual pad's stick never moved",
        |snapshot| snapshot.left[0] > 0.9,
    )
    .await;
    assert!(of_primary.latest().unwrap().left[0].abs() < 0.1);
    primary.south(false).unwrap();
    mirrored(
        &of_primary,
        "the pad's mirror never let south go",
        |snapshot| !south(snapshot),
    )
    .await;

    // A second watcher of the same pad receives its state too, and
    // dropping one watcher doesn't affect the other.
    let mut second = client.mirror_pad("model:1209:9501:Mirror Primary");
    tokio::time::timeout(Duration::from_secs(20), second.wait_changed())
        .await
        .expect("a second watcher is given the pad's state");
    drop(of_primary);
    primary.south(true).unwrap();
    mirrored(&second, "the second watcher never saw south", south).await;

    // Once the setup is stopped, no more snapshots arrive, and the
    // mirror keeps the last one.
    client.stop_setup("couch").await.unwrap();
    eventually("the setup stayed listed", async || {
        client.setup("couch").unwrap().is_none()
    })
    .await;
    primary.south(false).unwrap();
    assert!(south(&second.latest().unwrap()));
    drop(daemon);
}

/// Checks that a virtual DualSense reports the lowest of the batteries
/// behind it. Two fake DualSenses each report a battery to their
/// driver, and the test reads the virtual pad's battery as the kernel
/// does, which is what a game is given.
#[tokio::test(flavor = "multi_thread")]
async fn a_virtual_dualsense_says_the_lowest_battery_behind_it() {
    use ctrlassist_device::{Battery, BatteryState, battery_of, connected};
    const TEST: &str = "a_virtual_dualsense_says_the_lowest_battery_behind_it";
    if !ctrlassist_test::can_make_hid_pads(TEST) {
        return;
    }
    let low = ctrlassist_test::FakeDualSense::new(0x3e).unwrap();
    let high = ctrlassist_test::FakeDualSense::new(0x3f).unwrap();
    let place = |node: &Path| {
        connected()
            .unwrap()
            .into_iter()
            .find(|found| found.node == node)
            .map(|found| found.syspath)
    };
    // Wait until each fake's driver has read its battery, before the
    // setup looks at it.
    let says = |pad: &ctrlassist_test::FakeDualSense, battery: Battery| {
        pad.set_battery(Some(battery));
        let syspath = place(pad.event_node()).expect("the fake is connected");
        async move {
            eventually("the fake's driver never read its battery", async || {
                battery_of(&syspath) == Some(battery)
            })
            .await;
        }
    };
    let discharging = Battery {
        percent: 35,
        state: BatteryState::Discharging,
    };
    says(&low, discharging).await;
    says(
        &high,
        Battery {
            percent: 85,
            state: BatteryState::Charging,
        },
    )
    .await;

    let (_dir, socket) = socket();
    let daemon = start_daemon(&socket).await;
    let client = hydrated(&socket).await;
    client
        .put_profile(
            "couch",
            "mode = \"priority\"\nprimary = \"02:ca:7e:00:51:3e\"\nassist = \"02:ca:7e:00:51:3f\"\n\
             identity = \"dualsense\"\nhide = \"none\"\n",
        )
        .await
        .unwrap();
    client.start_setup("couch").await.unwrap();
    let setup = in_phase(&client, "couch", Phase::Running).await;
    let node = setup.sinks[0]
        .node
        .clone()
        .expect("the virtual pad has a node");
    let virtual_pad = place(Path::new(&node)).expect("the virtual pad is connected");
    for _ in 0..100 {
        if battery_of(&virtual_pad) == Some(discharging) {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert_eq!(
        battery_of(&virtual_pad),
        Some(discharging),
        "the virtual pad never said the lower battery; the pads: {:?}; the fakes: {:?} {:?}",
        client
            .list_pads()
            .unwrap()
            .iter()
            .filter(|pad| pad.connected)
            .map(|pad| (pad.id.clone(), pad.setup.clone(), pad.battery))
            .collect::<Vec<_>>(),
        place(low.event_node()).and_then(|at| battery_of(&at)),
        place(high.event_node()).and_then(|at| battery_of(&at)),
    );
    // Both are published too: the virtual pad's battery and each pad's
    // own.
    let said = in_phase(&client, "couch", Phase::Running).await.sinks[0].battery;
    assert_eq!(
        said,
        Some(ctrlassist::Battery {
            percent: 35,
            state: ctrlassist::BatteryState::Discharging,
        })
    );
    let listed = client.list_pads().unwrap();
    let battery = |address: &str| {
        listed
            .iter()
            .find(|pad| pad.id == format!("address:{address}"))
            .and_then(|pad| pad.battery)
            .map(|battery| battery.percent)
    };
    assert_eq!(battery("02:ca:7e:00:51:3e"), Some(35));
    assert_eq!(battery("02:ca:7e:00:51:3f"), Some(85));

    client.stop_setup("couch").await.unwrap();
    daemon.stop().await;
}
