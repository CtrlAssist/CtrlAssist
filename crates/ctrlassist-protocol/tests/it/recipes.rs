//! Tests of the user guide's recipes, using the same files its page
//! shows: each is a valid profile, and builds the graph that the recipe
//! describes.

use ctrlassist_core::{
    DemuxConfig, DemuxMode, Graph, Input, Layout, Mode, MuxConfig, MuxFeedback, NamedSwitch,
    NodeId, NodeSpec, Rule, SourceId, gamepad,
};
use ctrlassist_protocol::profile::{Identity, PadRef, Plan, Profile};

const TWO_HANDS: &str = include_str!("../../../../docs/book/src/guide/recipes/two-hands.toml");
const ADAPTIVE: &str = include_str!("../../../../docs/book/src/guide/recipes/adaptive.toml");
const CO_OP_SWAP: &str = include_str!("../../../../docs/book/src/guide/recipes/co-op-swap.toml");
const TAG_TEAM: &str = include_str!("../../../../docs/book/src/guide/recipes/tag-team.toml");
const BOTH_PLAYERS: &str =
    include_str!("../../../../docs/book/src/guide/recipes/both-players.toml");
const IN_TURN: &str = include_str!("../../../../docs/book/src/guide/recipes/in-turn.toml");
const DISGUISE: &str = include_str!("../../../../docs/book/src/guide/recipes/disguise.toml");

/// Returns a recipe's plan, after checking that the core can build a
/// graph from it.
fn plan(text: &str) -> Plan {
    let plan = Profile::from_toml(text).unwrap().plan().unwrap();
    Graph::build(plan.graph.clone()).unwrap();
    plan
}

fn names(plan: &Plan) -> (Vec<&str>, Vec<&str>, Vec<&str>) {
    (
        plan.sources
            .iter()
            .map(|source| source.name.as_str())
            .collect(),
        plan.nodes.iter().map(String::as_str).collect(),
        plan.sinks.iter().map(|sink| sink.name.as_str()).collect(),
    )
}

/// Checks that the plan is one mux of the preset's two pads: the
/// primary first, then the assist, which therefore outranks it.
fn priority(plan: &Plan, config: MuxConfig) {
    assert_eq!(
        names(plan),
        (vec!["assist", "primary"], vec!["mux"], vec!["virtual"])
    );
    assert_eq!(
        plan.graph.nodes,
        [NodeSpec::Mux {
            inputs: vec![Input::Source(SourceId(1)), Input::Source(SourceId(0))],
            config,
        }]
    );
}

#[test]
fn a_pad_in_each_hand_is_the_priority_preset_as_it_comes() {
    // A button is down if either pad holds it, and each stick follows
    // the pad that moves it, so the mux needs no other settings.
    let config = MuxConfig::new(Mode::Priority, &Layout::gamepad());
    assert_ne!(config.ungrouped_buttons, Rule::Switched);
    priority(&plan(TWO_HANDS), config);
}

#[test]
fn a_helper_s_gamepad_assists_a_player_s_adaptive_pad() {
    let plan = plan(ADAPTIVE);
    // The player's pad, which is any adaptive pad on a cable, is the
    // primary. The helper's gamepad is the assist, which outranks it.
    let primary = plan
        .sources
        .iter()
        .find(|source| source.name == "primary")
        .unwrap();
    assert_eq!(primary.pad, PadRef::Model(0x045e, 0x0b0a));
    assert_eq!(plan.sinks[0].identity, Identity::Xbox);
    // The rest is the preset's defaults: a game's rumble goes to both
    // pads.
    priority(&plan, MuxConfig::new(Mode::Priority, &Layout::gamepad()));
}

#[test]
fn two_who_swap_are_two_toggles_that_follow_one_switch() {
    let plan = plan(CO_OP_SWAP);
    assert_eq!(
        names(&plan),
        (
            vec!["one", "two"],
            vec!["first", "second"],
            vec!["player-one", "player-two"]
        )
    );
    assert_eq!(plan.switches, ["swap"]);
    let (one, two) = (Input::Source(SourceId(0)), Input::Source(SourceId(1)));
    // Each virtual pad begins with its own player. Neither toggle has a
    // switch of its own: the Mode button of either pad works the one
    // named switch, which hands both over.
    let mut toggle = MuxConfig::new(Mode::Toggle, &Layout::gamepad());
    toggle.switch = None;
    assert_eq!(
        plan.graph.nodes,
        [
            NodeSpec::Mux {
                inputs: vec![one, two],
                config: toggle.clone(),
            },
            NodeSpec::Mux {
                inputs: vec![two, one],
                config: toggle,
            },
        ]
    );
    assert_eq!(
        plan.graph.switches,
        [NamedSwitch {
            button: gamepad::MODE,
            followers: vec![NodeId(0), NodeId(1)],
        }]
    );
    assert_eq!(
        plan.graph.sinks,
        [Input::Node(NodeId(0), 0), Input::Node(NodeId(1), 0)]
    );
}

#[test]
fn a_helper_for_two_is_a_unicast_into_each_player_s_mux() {
    let plan = plan(TAG_TEAM);
    assert_eq!(
        names(&plan),
        (
            vec!["helper", "one", "two"],
            vec!["first", "second", "share"],
            vec!["player-one", "player-two"]
        )
    );
    let (helper, one, two) = (SourceId(0), SourceId(1), SourceId(2));
    let share = NodeId(2);
    let priority = MuxConfig::new(Mode::Priority, &Layout::gamepad());
    assert_eq!(
        plan.graph.nodes,
        [
            NodeSpec::Mux {
                inputs: vec![Input::Source(one), Input::Node(share, 0)],
                config: priority.clone(),
            },
            NodeSpec::Mux {
                inputs: vec![Input::Source(two), Input::Node(share, 1)],
                config: priority,
            },
            NodeSpec::Demux {
                input: Input::Source(helper),
                config: DemuxConfig::new(DemuxMode::Unicast, 2),
            },
        ]
    );
}

#[test]
fn one_pad_as_another_is_a_mux_of_it_that_feeds_nothing_back() {
    let plan = plan(DISGUISE);
    assert_eq!(names(&plan), (vec!["pad"], vec!["mux"], vec!["virtual"]));
    assert_eq!(plan.sinks[0].identity, Identity::Xbox);
    assert_eq!(plan.graph.sources[0].deadzone, 0.0);
    let mut config = MuxConfig::new(Mode::Priority, &Layout::gamepad());
    config.feedback = MuxFeedback::None;
    assert_eq!((config.switch, config.gyro), (None, None));
    assert_eq!(
        plan.graph.nodes,
        [NodeSpec::Mux {
            inputs: vec![Input::Source(SourceId(0))],
            config,
        }]
    );
}

#[test]
fn one_pad_as_both_players_is_a_demux_of_two() {
    for (text, mode) in [
        (BOTH_PLAYERS, DemuxMode::Multicast),
        (IN_TURN, DemuxMode::Unicast),
    ] {
        let plan = plan(text);
        assert_eq!(plan.sinks.len(), 2, "{mode:?}");
        assert_eq!(
            plan.graph.nodes,
            [NodeSpec::Demux {
                input: Input::Source(SourceId(0)),
                config: DemuxConfig::new(mode, 2),
            }]
        );
    }
}
