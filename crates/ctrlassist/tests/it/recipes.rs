//! Tests of the user guide's recipes, using the same files its page
//! shows. Each recipe is run against a live daemon and fake pads, from
//! presses on the pads to what a game reads on each virtual pad.

use std::fs::File;
use std::os::fd::OwnedFd;
use std::time::Duration;

use ctrlassist::{DaemonClient, Phase, Setup};
use ctrlassist_core::{Control, gamepad};
use ctrlassist_device::Pad;
use ctrlassist_test::{FakePad, RumblePad, can_make_pads};

use crate::client::{eventually, socket, start_daemon};
use crate::setups::{hydrated, in_phase};

const TWO_HANDS: &str = include_str!("../../../../docs/book/src/guide/recipes/two-hands.toml");
const ADAPTIVE: &str = include_str!("../../../../docs/book/src/guide/recipes/adaptive.toml");
const CO_OP_SWAP: &str = include_str!("../../../../docs/book/src/guide/recipes/co-op-swap.toml");
const TAG_TEAM: &str = include_str!("../../../../docs/book/src/guide/recipes/tag-team.toml");
const BOTH_PLAYERS: &str =
    include_str!("../../../../docs/book/src/guide/recipes/both-players.toml");
const IN_TURN: &str = include_str!("../../../../docs/book/src/guide/recipes/in-turn.toml");
const DISGUISE: &str = include_str!("../../../../docs/book/src/guide/recipes/disguise.toml");

/// The made-up pads that the recipes name, in the order they appear in
/// each recipe.
const FIRST: &str = "0a:1b:2c:3d:4e:14";
const SECOND: &str = "a4:5e:60:c1:22:07";
const THIRD: &str = "1a:2b:3c:4d:5e:da";
const ADAPTIVE_PAD: &str = "model:045e:0b0a";

/// The fake pads' vendor. Each test makes pads with product numbers of
/// its own, as the tests of setups do.
const VENDOR: u16 = 0x1209;

/// Event types and codes, as the kernel numbers them.
const KEY: u16 = 0x01;
const ABS: u16 = 0x03;
const BTN_EAST: u16 = 0x131;
const BTN_TL: u16 = 0x136;
const BTN_MODE: u16 = 0x13c;
const ABS_RX: u16 = 0x03;

/// Returns the recipe as the guide shows it, with each made-up pad it
/// names replaced by a fake pad's model and nothing else changed.
fn recipe(text: &str, pads: &[(&str, u16)]) -> String {
    let mut text = text.to_string();
    for (named, product) in pads {
        assert!(text.contains(named), "the recipe names no pad {named}");
        text = text.replace(named, &format!("model:{VENDOR:04x}:{product:04x}"));
    }
    text
}

/// Starts the recipe under `name`, and returns the setup once it is
/// running.
async fn started(client: &DaemonClient, name: &str, profile: &str) -> Setup {
    client.put_profile(name, profile).await.unwrap();
    client.start_setup(name).await.unwrap();
    in_phase(client, name, Phase::Running).await
}

/// The controls the recipes' tests press.
const WATCHED: [Control; 7] = [
    gamepad::SOUTH,
    gamepad::EAST,
    gamepad::WEST,
    gamepad::LEFT_BUMPER,
    gamepad::MODE,
    gamepad::LEFT_X,
    gamepad::RIGHT_X,
];

/// A virtual pad as a game reads it. It remembers what was pressed, so
/// a press that came and went between two checks is still known.
struct Game {
    pad: Pad,
    /// The watched controls that were held at the last read.
    held: Vec<Control>,
    /// The watched controls that were pressed since [`Self::forget`].
    pressed: Vec<Control>,
}

impl Game {
    /// Reads every waiting event, frame by frame.
    fn read(&mut self) {
        let (held, pressed) = (&mut self.held, &mut self.pressed);
        self.pad
            .read(|state| {
                for control in WATCHED {
                    let down = state.get(control) > 0.5;
                    let was = held.contains(&control);
                    if down && !was {
                        held.push(control);
                        pressed.push(control);
                    } else if !down && was {
                        held.retain(|held| *held != control);
                    }
                }
            })
            .unwrap();
    }

    /// Forgets what was pressed so far.
    fn forget(&mut self) {
        self.pressed.clear();
    }
}

/// Opens every virtual pad of the setup as a game would, in the order
/// of their names.
async fn games(setup: &Setup) -> Vec<Game> {
    let mut games = Vec::new();
    for sink in &setup.sinks {
        let node = sink.node.clone().unwrap();
        let deadline = tokio::time::Instant::now() + Duration::from_secs(20);
        let pad = loop {
            match File::open(&node) {
                Ok(file) => break Pad::from_fd(OwnedFd::from(file)).unwrap(),
                Err(error) => assert!(
                    tokio::time::Instant::now() < deadline,
                    "{node} never opened: {error}"
                ),
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        };
        games.push(Game {
            pad,
            held: Vec::new(),
            pressed: Vec::new(),
        });
    }
    games
}

/// Returns whether a game's pad holds a button, or has an axis pushed.
fn has(game: &Game, control: Control) -> bool {
    game.held.contains(&control)
}

/// Waits until `wanted` holds for all the virtual pads at once.
async fn read_as(games: &mut [Game], what: &str, wanted: impl Fn(&[Game]) -> bool) {
    let deadline = tokio::time::Instant::now() + Duration::from_secs(20);
    loop {
        for game in games.iter_mut() {
            game.read();
        }
        if wanted(games) {
            return;
        }
        assert!(tokio::time::Instant::now() < deadline, "never: {what}");
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

/// Checks that none of `never`, each a game and a control, was pressed
/// on that game since its presses were last forgotten, and then forgets
/// them.
///
/// This uses no time limit to decide that a press isn't coming. Call it
/// once the expected result of a press has been read, so that the input
/// thread's step for that press is over. It then has every pad press X,
/// which is West on a fake pad and is a button that no recipe gives a
/// meaning. The input thread handles that in a later step, so West
/// reaches each game after anything the earlier step sent it. A game
/// that has West and has seen no press of the control therefore never
/// got one.
///
/// `fenced` are the games that follow some pad at the moment. A game at
/// rest, such as a unicast's other output, can't be checked until it is
/// handed the pad.
async fn never_pressed(
    games: &mut [Game],
    pads: &mut [&mut FakePad],
    fenced: &[usize],
    never: &[(usize, Control)],
) {
    for pad in pads.iter_mut() {
        pad.x(true).unwrap();
    }
    read_as(
        games,
        "the fence on every game that follows a pad",
        |games| fenced.iter().all(|at| has(&games[*at], gamepad::WEST)),
    )
    .await;
    for (at, control) in never {
        assert!(
            !games[*at].pressed.contains(control),
            "game {at} was sent {control:?}"
        );
    }
    for pad in pads.iter_mut() {
        pad.x(false).unwrap();
    }
    read_as(games, "the fence let go", |games| {
        fenced.iter().all(|at| !has(&games[*at], gamepad::WEST))
    })
    .await;
    for game in games.iter_mut() {
        game.forget();
    }
}

/// Presses and releases a pad's Mode button.
fn mode(pad: &mut FakePad) {
    pad.frame(&[(KEY, BTN_MODE, 1)]).unwrap();
    pad.frame(&[(KEY, BTN_MODE, 0)]).unwrap();
}

/// Waits until the setup's node `node` has the choice numbered `wanted`
/// selected.
async fn selected(client: &DaemonClient, name: &str, node: &str, wanted: usize) {
    eventually(
        &format!("{node} never had choice {wanted} selected"),
        async || {
            client.setup(name).unwrap().is_some_and(|setup| {
                setup
                    .nodes
                    .iter()
                    .any(|found| found.name == node && found.selected == wanted)
            })
        },
    )
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_pad_in_each_hand_plays_as_one() {
    const TEST: &str = "a_pad_in_each_hand_plays_as_one";
    if !can_make_pads(TEST) {
        return;
    }
    let mut left = FakePad::new("Recipe Left Hand", VENDOR, 0x9001).unwrap();
    let mut right = FakePad::new("Recipe Right Hand", VENDOR, 0x9002).unwrap();
    let (_dir, socket) = socket();
    let daemon = start_daemon(&socket).await;
    let client = hydrated(&socket).await;
    let profile = recipe(TWO_HANDS, &[(FIRST, 0x9001), (SECOND, 0x9002)]);
    let setup = started(&client, "hands", &profile).await;
    assert_eq!(setup.sinks.len(), 1);
    let mut games = games(&setup).await;

    // The left hand's stick and bumper, and the right hand's stick and
    // face button, are all held at once on one virtual pad.
    left.left_x(i16::MAX).unwrap();
    left.frame(&[(KEY, BTN_TL, 1)]).unwrap();
    right.frame(&[(ABS, ABS_RX, i32::from(i16::MAX))]).unwrap();
    right.south(true).unwrap();
    read_as(&mut games, "both hands' controls on the one pad", |games| {
        let game = &games[0];
        has(game, gamepad::LEFT_X)
            && has(game, gamepad::LEFT_BUMPER)
            && has(game, gamepad::RIGHT_X)
            && has(game, gamepad::SOUTH)
    })
    .await;
    // When one hand lets go, everything the other holds stays held.
    right.south(false).unwrap();
    right.frame(&[(ABS, ABS_RX, 0)]).unwrap();
    read_as(&mut games, "the left hand's still held", |games| {
        let game = &games[0];
        has(game, gamepad::LEFT_X)
            && has(game, gamepad::LEFT_BUMPER)
            && !has(game, gamepad::RIGHT_X)
            && !has(game, gamepad::SOUTH)
    })
    .await;
    daemon.stop().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_helper_s_gamepad_plays_beside_a_player_s_adaptive_pad() {
    const TEST: &str = "a_helper_s_gamepad_plays_beside_a_player_s_adaptive_pad";
    if !can_make_pads(TEST) {
        return;
    }
    let gamepad = RumblePad::new("Recipe Gamepad", VENDOR, 0x9101).unwrap();
    // This fake has motors, although a real one is thought to have
    // none, to show that a game's rumble is sent to both pads.
    let adaptive = RumblePad::new("Recipe Adaptive Pad", VENDOR, 0x9102).unwrap();
    let (_dir, socket) = socket();
    let daemon = start_daemon(&socket).await;
    let client = hydrated(&socket).await;
    let profile = recipe(ADAPTIVE, &[(FIRST, 0x9101), (ADAPTIVE_PAD, 0x9102)]);
    let setup = started(&client, "together", &profile).await;
    assert_eq!(setup.sinks[0].identity, "xbox");
    // The player's adaptive pad is the primary, and the helper's
    // gamepad is the assist.
    let pad_of = |part: &str| {
        setup
            .sources
            .iter()
            .find(|source| source.name == part)
            .and_then(|source| source.pad.clone())
            .unwrap()
    };
    assert!(pad_of("primary").ends_with("Recipe Adaptive Pad"));
    assert!(pad_of("assist").ends_with("Recipe Gamepad"));

    // Identifying the virtual pad buzzes the pads behind it, and both
    // get the rumble from start to stop.
    let felt = |pad: &RumblePad| {
        pad.motors().iter().any(|motors| *motors != (0, 0)) && pad.motors().last() == Some(&(0, 0))
    };
    let virtual_pad = ctrlassist_protocol::rpc::virtual_pad("together", &setup.sinks[0].name);
    client
        .identify_pad(&virtual_pad, Duration::from_millis(200))
        .await
        .unwrap();
    eventually("the helper's gamepad never felt the rumble", async || {
        felt(&gamepad)
    })
    .await;
    eventually("the player's pad was never sent the rumble", async || {
        felt(&adaptive)
    })
    .await;
    daemon.stop().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn two_players_swap_virtual_pads_at_one_press_from_either() {
    const TEST: &str = "two_players_swap_virtual_pads_at_one_press_from_either";
    if !can_make_pads(TEST) {
        return;
    }
    const NAME: &str = "co-op-swap";
    let mut one = FakePad::new("Recipe Player One", VENDOR, 0x9201).unwrap();
    let mut two = FakePad::new("Recipe Player Two", VENDOR, 0x9202).unwrap();
    let (_dir, socket) = socket();
    let daemon = start_daemon(&socket).await;
    let client = hydrated(&socket).await;
    let profile = recipe(CO_OP_SWAP, &[(FIRST, 0x9201), (SECOND, 0x9202)]);
    started(&client, NAME, &profile).await;
    // Wait until both toggles are published with their first choice
    // selected. The daemon publishes them once the input thread has
    // reported it.
    selected(&client, NAME, "first", 0).await;
    selected(&client, NAME, "second", 0).await;
    let setup = client.setup(NAME).unwrap().unwrap();
    let sinks: Vec<&str> = setup.sinks.iter().map(|sink| sink.name.as_str()).collect();
    assert_eq!(sinks, ["player-one", "player-two"]);
    let nodes: Vec<(&str, Vec<&str>)> = setup
        .nodes
        .iter()
        .map(|node| {
            (
                node.name.as_str(),
                node.choices.iter().map(String::as_str).collect(),
            )
        })
        .collect();
    assert_eq!(
        nodes,
        [
            ("first", vec!["one", "two"]),
            ("second", vec!["two", "one"])
        ]
    );
    let mut games = games(&setup).await;
    // The switch's button reaches no virtual pad, whichever player
    // presses it.
    let no_mode = [(0, gamepad::MODE), (1, gamepad::MODE)];
    let own = [(0, gamepad::EAST), (1, gamepad::SOUTH)];
    let swapped = [(0, gamepad::SOUTH), (1, gamepad::EAST)];
    let on_their_own = |games: &[Game]| {
        has(&games[0], gamepad::SOUTH)
            && !has(&games[0], gamepad::EAST)
            && has(&games[1], gamepad::EAST)
            && !has(&games[1], gamepad::SOUTH)
    };
    let on_each_other_s = |games: &[Game]| {
        has(&games[0], gamepad::EAST)
            && !has(&games[0], gamepad::SOUTH)
            && has(&games[1], gamepad::SOUTH)
            && !has(&games[1], gamepad::EAST)
    };

    // Each player begins on a virtual pad of their own. Player one
    // holds south, and player two holds east.
    one.south(true).unwrap();
    two.frame(&[(KEY, BTN_EAST, 1)]).unwrap();
    read_as(&mut games, "each player on their own", on_their_own).await;
    never_pressed(&mut games, &mut [&mut one, &mut two], &[0, 1], &own).await;

    // Player two's Mode button swaps them: one press changes both
    // virtual pads.
    mode(&mut two);
    selected(&client, NAME, "first", 1).await;
    selected(&client, NAME, "second", 1).await;
    read_as(&mut games, "the players swapped", on_each_other_s).await;
    never_pressed(&mut games, &mut [&mut one, &mut two], &[0, 1], &swapped).await;
    never_pressed(&mut games, &mut [&mut one, &mut two], &[0, 1], &no_mode).await;

    // Player one's Mode button swaps them back.
    mode(&mut one);
    selected(&client, NAME, "first", 0).await;
    selected(&client, NAME, "second", 0).await;
    read_as(&mut games, "each player back on their own", on_their_own).await;
    never_pressed(&mut games, &mut [&mut one, &mut two], &[0, 1], &own).await;
    never_pressed(&mut games, &mut [&mut one, &mut two], &[0, 1], &no_mode).await;

    // A client can also swap them, by naming either toggle.
    client.select_choice(NAME, "second", None).await.unwrap();
    selected(&client, NAME, "first", 1).await;
    selected(&client, NAME, "second", 1).await;
    read_as(
        &mut games,
        "the players swapped by a client",
        on_each_other_s,
    )
    .await;

    // Player two's pad disconnects. The virtual pad they were on goes
    // to rest and isn't given to player one, and no selection changes.
    drop(two);
    in_phase(&client, NAME, Phase::Held).await;
    read_as(&mut games, "player two's virtual pad at rest", |games| {
        !has(&games[0], gamepad::EAST)
            && !has(&games[0], gamepad::SOUTH)
            && has(&games[1], gamepad::SOUTH)
    })
    .await;
    selected(&client, NAME, "first", 1).await;
    selected(&client, NAME, "second", 1).await;
    never_pressed(&mut games, &mut [&mut one], &[1], &[(1, gamepad::EAST)]).await;

    // When the pad returns, it is back where it was.
    let mut two = FakePad::new("Recipe Player Two", VENDOR, 0x9202).unwrap();
    in_phase(&client, NAME, Phase::Running).await;
    two.frame(&[(KEY, BTN_EAST, 1)]).unwrap();
    read_as(
        &mut games,
        "player two back where they were",
        on_each_other_s,
    )
    .await;
    selected(&client, NAME, "first", 1).await;
    selected(&client, NAME, "second", 1).await;
    never_pressed(&mut games, &mut [&mut one, &mut two], &[0, 1], &swapped).await;
    never_pressed(&mut games, &mut [&mut one, &mut two], &[0, 1], &no_mode).await;
    daemon.stop().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn one_helper_is_with_one_of_two_players_at_a_time() {
    const TEST: &str = "one_helper_is_with_one_of_two_players_at_a_time";
    if !can_make_pads(TEST) {
        return;
    }
    let mut one = FakePad::new("Recipe Tag One", VENDOR, 0x9301).unwrap();
    let mut two = FakePad::new("Recipe Tag Two", VENDOR, 0x9302).unwrap();
    let mut helper = FakePad::new("Recipe Tag Helper", VENDOR, 0x9303).unwrap();
    let (_dir, socket) = socket();
    let daemon = start_daemon(&socket).await;
    let client = hydrated(&socket).await;
    let profile = recipe(
        TAG_TEAM,
        &[(FIRST, 0x9301), (SECOND, 0x9302), (THIRD, 0x9303)],
    );
    started(&client, "team", &profile).await;
    selected(&client, "team", "share", 0).await;
    let setup = client.setup("team").unwrap().unwrap();
    // The helper's share is the only node that selects, because the
    // players' muxes blend their inputs.
    let nodes: Vec<&str> = setup.nodes.iter().map(|node| node.name.as_str()).collect();
    assert_eq!(nodes, ["share"]);
    let mut games = games(&setup).await;

    // Each player moves their own game, and the helper's press goes to
    // player one's.
    one.left_x(i16::MAX).unwrap();
    two.frame(&[(ABS, ABS_RX, i32::from(i16::MAX))]).unwrap();
    helper.south(true).unwrap();
    read_as(&mut games, "the helper with player one", |games| {
        has(&games[0], gamepad::LEFT_X)
            && has(&games[0], gamepad::SOUTH)
            && has(&games[1], gamepad::RIGHT_X)
            && !has(&games[1], gamepad::SOUTH)
            && !has(&games[1], gamepad::LEFT_X)
            && !has(&games[0], gamepad::RIGHT_X)
    })
    .await;
    never_pressed(
        &mut games,
        &mut [&mut one, &mut two, &mut helper],
        &[0, 1],
        &[
            (1, gamepad::SOUTH),
            (1, gamepad::LEFT_X),
            (0, gamepad::RIGHT_X),
        ],
    )
    .await;

    // The helper's Mode button moves them to player two, along with
    // whatever they are holding.
    mode(&mut helper);
    selected(&client, "team", "share", 1).await;
    read_as(&mut games, "the helper with player two", |games| {
        has(&games[0], gamepad::LEFT_X)
            && !has(&games[0], gamepad::SOUTH)
            && has(&games[1], gamepad::RIGHT_X)
            && has(&games[1], gamepad::SOUTH)
    })
    .await;
    never_pressed(
        &mut games,
        &mut [&mut one, &mut two, &mut helper],
        &[0, 1],
        &[(0, gamepad::RIGHT_X), (1, gamepad::LEFT_X)],
    )
    .await;

    // A client can also send them back.
    client.select_choice("team", "share", None).await.unwrap();
    selected(&client, "team", "share", 0).await;
    read_as(&mut games, "the helper back with player one", |games| {
        has(&games[0], gamepad::SOUTH) && !has(&games[1], gamepad::SOUTH)
    })
    .await;
    never_pressed(
        &mut games,
        &mut [&mut one, &mut two, &mut helper],
        &[0, 1],
        &[(1, gamepad::SOUTH)],
    )
    .await;
    daemon.stop().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn one_pad_is_read_as_another_kind_with_its_mode_button() {
    const TEST: &str = "one_pad_is_read_as_another_kind_with_its_mode_button";
    if !can_make_pads(TEST) {
        return;
    }
    let mut pad = FakePad::new("Recipe Disguise", VENDOR, 0x9601).unwrap();
    let (_dir, socket) = socket();
    let daemon = start_daemon(&socket).await;
    let client = hydrated(&socket).await;
    let profile = recipe(DISGUISE, &[(FIRST, 0x9601)]);
    let setup = started(&client, "disguise", &profile).await;
    assert_eq!(setup.sinks.len(), 1);
    assert_eq!(setup.sinks[0].identity, "xbox");
    let mut games = games(&setup).await;
    // Every button reaches the game, including the Mode button, which a
    // switch would otherwise use.
    pad.south(true).unwrap();
    pad.frame(&[(KEY, BTN_MODE, 1)]).unwrap();
    read_as(&mut games, "the press and the Mode button", |games| {
        has(&games[0], gamepad::SOUTH) && has(&games[0], gamepad::MODE)
    })
    .await;
    pad.south(false).unwrap();
    pad.frame(&[(KEY, BTN_MODE, 0)]).unwrap();
    read_as(&mut games, "both let go", |games| {
        !has(&games[0], gamepad::SOUTH) && !has(&games[0], gamepad::MODE)
    })
    .await;
    daemon.stop().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn one_pad_is_both_players_at_once_or_in_turn() {
    const TEST: &str = "one_pad_is_both_players_at_once_or_in_turn";
    if !can_make_pads(TEST) {
        return;
    }
    let mut pad = FakePad::new("Recipe Both Players", VENDOR, 0x9401).unwrap();
    let (_dir, socket) = socket();
    let daemon = start_daemon(&socket).await;
    let client = hydrated(&socket).await;

    // At once: a press reaches both players' games.
    let profile = recipe(BOTH_PLAYERS, &[(FIRST, 0x9401)]);
    let setup = started(&client, "both", &profile).await;
    assert_eq!(setup.sinks.len(), 2);
    let mut both = games(&setup).await;
    pad.south(true).unwrap();
    read_as(&mut both, "the press in both games", |games| {
        games.iter().all(|game| has(game, gamepad::SOUTH))
    })
    .await;
    pad.south(false).unwrap();
    drop(both);
    client.stop_setup("both").await.unwrap();
    eventually("the setup stayed listed", async || {
        client.setup("both").unwrap().is_none()
    })
    .await;

    // In turn: a press goes to the first player's game until the Mode
    // button hands the pad to the second.
    let profile = recipe(IN_TURN, &[(FIRST, 0x9401)]);
    let setup = started(&client, "turns", &profile).await;
    assert_eq!(setup.sinks.len(), 2);
    let mut turns = games(&setup).await;
    pad.south(true).unwrap();
    read_as(&mut turns, "the press in the first game", |games| {
        has(&games[0], gamepad::SOUTH)
    })
    .await;
    pad.south(false).unwrap();
    read_as(&mut turns, "the press let go in the first game", |games| {
        !has(&games[0], gamepad::SOUTH)
    })
    .await;
    // The second game is at rest, so nothing can be sent to check it
    // until it is handed the pad. Once it is, it must never have had
    // the press.
    mode(&mut pad);
    selected(&client, "turns", "demux", 1).await;
    never_pressed(&mut turns, &mut [&mut pad], &[1], &[(1, gamepad::SOUTH)]).await;
    // The same the other way: a press that goes to the second game
    // only.
    pad.south(true).unwrap();
    read_as(&mut turns, "the press in the second game", |games| {
        has(&games[1], gamepad::SOUTH)
    })
    .await;
    pad.south(false).unwrap();
    read_as(&mut turns, "the press let go in the second game", |games| {
        !has(&games[1], gamepad::SOUTH)
    })
    .await;
    mode(&mut pad);
    selected(&client, "turns", "demux", 0).await;
    never_pressed(&mut turns, &mut [&mut pad], &[0], &[(0, gamepad::SOUTH)]).await;
    daemon.stop().await;
}
