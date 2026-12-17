//! Whose speakers a virtual pad's sound reaches and whose microphones it
//! hears, written as scenarios before anything carried a sound.
//!
//! Each test builds a graph the way a profile would, steps it with pad
//! states, and asks it the two questions.

use ctrlassist_core::gamepad::*;
use ctrlassist_core::{
    AudioEnd, AudioId, AudioMode, AudioRoute, AudioSpec, AudioSwitch, Control, DemuxConfig,
    DemuxMode, Graph, GraphError, GraphSpec, Input, Layout, MAX_AUDIO, Mode, MuxConfig,
    MuxFeedback, NamedSwitch, NodeId, NodeSpec, PadState, SinkId, SourceId, SourceSet, SourceSpec,
};

const PRIMARY: SourceId = SourceId(0);
const ASSIST: SourceId = SourceId(1);
const GAME: SinkId = SinkId(0);

fn source() -> SourceSpec {
    SourceSpec {
        deadzone: 0.1,
        layout: Layout::gamepad(),
    }
}

fn pad() -> PadState {
    PadState::NEUTRAL
}

fn step(graph: &mut Graph, source: SourceId, state: PadState) {
    graph.update(source, state, &mut |_| {});
}

fn set(pads: &[SourceId]) -> SourceSet {
    SourceSet::of(pads)
}

fn node(end: AudioEnd, mode: AudioMode, switch: Option<AudioSwitch>) -> AudioSpec {
    AudioSpec {
        end,
        sink: GAME,
        pads: vec![PRIMARY, ASSIST],
        mode,
        switch,
    }
}

fn speaker(mode: AudioMode) -> AudioSpec {
    node(AudioEnd::Speaker, mode, None)
}

fn microphone(mode: AudioMode) -> AudioSpec {
    node(AudioEnd::Microphone, mode, None)
}

/// Two pads into one mux into one virtual pad, the assist preset, with
/// these audio nodes.
fn assist_spec(mode: Mode, audio: Vec<AudioSpec>) -> GraphSpec {
    GraphSpec {
        audio,
        switches: Vec::new(),
        sources: vec![source(), source()],
        nodes: vec![NodeSpec::Mux {
            inputs: vec![Input::Source(PRIMARY), Input::Source(ASSIST)],
            config: MuxConfig::new(mode, &Layout::gamepad()),
        }],
        sinks: vec![Input::Node(NodeId(0), 0)],
    }
}

fn assist(mode: Mode, audio: Vec<AudioSpec>) -> Graph {
    Graph::build(assist_spec(mode, audio)).unwrap()
}

// --- no audio ---------------------------------------------------------------

#[test]
fn a_virtual_pad_with_no_audio_node_has_no_audio() {
    let graph = assist(Mode::Priority, Vec::new());
    assert_eq!(graph.audio_nodes(), 0);
    assert!(graph.speakers(GAME).is_empty());
    assert!(graph.microphones(GAME).is_empty());
}

#[test]
fn a_virtual_pad_that_does_not_exist_has_no_audio() {
    let graph = assist(Mode::Priority, vec![speaker(AudioMode::All)]);
    assert!(graph.speakers(SinkId(7)).is_empty());
    assert!(graph.microphones(SinkId(7)).is_empty());
}

// --- every pad --------------------------------------------------------------

#[test]
fn a_game_s_sound_reaches_every_pad_of_a_node_that_joins_all() {
    let graph = assist(Mode::Priority, vec![speaker(AudioMode::All)]);
    assert_eq!(graph.speakers(GAME), set(&[PRIMARY, ASSIST]));
    // The node says nothing of microphones.
    assert!(graph.microphones(GAME).is_empty());
}

#[test]
fn a_game_hears_every_microphone_of_a_node_that_mixes() {
    let graph = assist(Mode::Priority, vec![microphone(AudioMode::All)]);
    assert_eq!(graph.microphones(GAME), set(&[PRIMARY, ASSIST]));
    assert!(graph.speakers(GAME).is_empty());
}

#[test]
fn a_pad_that_is_gone_is_joined_to_nothing() {
    let mut graph = assist(
        Mode::Priority,
        vec![speaker(AudioMode::All), microphone(AudioMode::All)],
    );
    graph.set_present(ASSIST, false, &mut |_| {});
    assert_eq!(graph.speakers(GAME), set(&[PRIMARY]));
    assert_eq!(graph.microphones(GAME), set(&[PRIMARY]));

    graph.set_present(ASSIST, true, &mut |_| {});
    assert_eq!(graph.speakers(GAME), set(&[PRIMARY, ASSIST]));
    assert_eq!(graph.microphones(GAME), set(&[PRIMARY, ASSIST]));

    graph.set_present(PRIMARY, false, &mut |_| {});
    graph.set_present(ASSIST, false, &mut |_| {});
    assert!(graph.speakers(GAME).is_empty(), "nobody is there to hear");
}

#[test]
fn a_node_joins_only_the_pads_it_names() {
    let mut only_assist = speaker(AudioMode::All);
    only_assist.pads = vec![ASSIST];
    let graph = assist(Mode::Priority, vec![only_assist]);
    assert_eq!(graph.speakers(GAME), set(&[ASSIST]));
}

#[test]
fn two_nodes_of_one_virtual_pad_join_what_either_does() {
    let mut first = microphone(AudioMode::All);
    first.pads = vec![PRIMARY];
    let mut second = microphone(AudioMode::All);
    second.pads = vec![ASSIST];
    let graph = assist(Mode::Priority, vec![first, second]);
    assert_eq!(graph.microphones(GAME), set(&[PRIMARY, ASSIST]));
}

// --- the selected pad -------------------------------------------------------

fn selecting(end: AudioEnd, pad: Option<usize>) -> Graph {
    assist(
        Mode::Priority,
        vec![node(
            end,
            AudioMode::Selected,
            Some(AudioSwitch::Button {
                pad,
                button: SELECT,
            }),
        )],
    )
}

#[test]
fn a_node_that_selects_begins_with_its_first_pad() {
    let graph = selecting(AudioEnd::Microphone, None);
    assert_eq!(graph.microphones(GAME), set(&[PRIMARY]));
    assert_eq!(graph.audio_selected(AudioId(0)), Some(0));
}

#[test]
fn a_press_of_its_button_moves_a_node_to_its_next_pad() {
    let mut graph = selecting(AudioEnd::Microphone, None);
    step(&mut graph, PRIMARY, pad().with(SELECT, 1.0));
    assert_eq!(graph.microphones(GAME), set(&[ASSIST]));
    assert_eq!(graph.audio_selected(AudioId(0)), Some(1));

    // Held, it moves nothing more; let go and pressed by the other pad,
    // it comes round again.
    step(
        &mut graph,
        PRIMARY,
        pad().with(SELECT, 1.0).with(SOUTH, 1.0),
    );
    assert_eq!(graph.microphones(GAME), set(&[ASSIST]));
    step(&mut graph, PRIMARY, pad());
    step(&mut graph, ASSIST, pad().with(SELECT, 1.0));
    assert_eq!(graph.microphones(GAME), set(&[PRIMARY]));
}

#[test]
fn presses_of_a_node_s_button_that_overlap_are_one() {
    let mut graph = selecting(AudioEnd::Speaker, None);
    step(&mut graph, PRIMARY, pad().with(SELECT, 1.0));
    step(&mut graph, ASSIST, pad().with(SELECT, 1.0));
    step(&mut graph, PRIMARY, pad());
    assert_eq!(graph.speakers(GAME), set(&[ASSIST]), "moved once");
    step(&mut graph, ASSIST, pad());
    step(&mut graph, ASSIST, pad().with(SELECT, 1.0));
    assert_eq!(graph.speakers(GAME), set(&[PRIMARY]));
}

#[test]
fn a_node_s_button_can_be_one_pad_s_alone() {
    // The assist's, the second of the node's pads.
    let mut graph = selecting(AudioEnd::Microphone, Some(1));
    step(&mut graph, PRIMARY, pad().with(SELECT, 1.0));
    assert_eq!(
        graph.microphones(GAME),
        set(&[PRIMARY]),
        "not the primary's"
    );
    // And the primary's button is a button still.
    assert_eq!(graph.sink(GAME).get(SELECT), 1.0);
    step(&mut graph, PRIMARY, pad());

    step(&mut graph, ASSIST, pad().with(SELECT, 1.0));
    assert_eq!(graph.microphones(GAME), set(&[ASSIST]));
    assert_eq!(graph.sink(GAME).get(SELECT), 0.0, "the assist's is taken");
}

#[test]
fn a_node_s_button_reaches_no_virtual_pad() {
    let mut graph = selecting(AudioEnd::Microphone, None);
    let mut seen = Vec::new();
    for source in [PRIMARY, ASSIST, PRIMARY] {
        graph.update(source, pad().with(SELECT, 1.0), &mut |change| {
            seen.push(change.control);
        });
        assert_eq!(graph.sink(GAME).get(SELECT), 0.0);
        graph.update(source, pad(), &mut |change| seen.push(change.control));
    }
    assert!(!seen.contains(&SELECT), "no game was sent the button");
}

#[test]
fn a_selection_never_rests_on_a_pad_that_is_gone_while_another_is_there() {
    let mut graph = selecting(AudioEnd::Speaker, None);
    graph.set_present(PRIMARY, false, &mut |_| {});
    assert_eq!(graph.speakers(GAME), set(&[ASSIST]), "it moved on");
    assert_eq!(graph.audio_selected(AudioId(0)), Some(1));

    // Back, the primary doesn't take it back: nobody asked.
    graph.set_present(PRIMARY, true, &mut |_| {});
    assert_eq!(graph.speakers(GAME), set(&[ASSIST]));

    // A press moves past a pad that is gone, to itself if it must.
    graph.set_present(PRIMARY, false, &mut |_| {});
    step(&mut graph, ASSIST, pad().with(SELECT, 1.0));
    assert_eq!(graph.speakers(GAME), set(&[ASSIST]));

    graph.set_present(ASSIST, false, &mut |_| {});
    assert!(graph.speakers(GAME).is_empty(), "and with none, nobody");
}

#[test]
fn a_client_selects_a_node_s_pad_and_raises_its_switch() {
    let mut graph = assist(
        Mode::Priority,
        vec![microphone(AudioMode::Selected), speaker(AudioMode::All)],
    );
    graph.select_audio(AudioId(0), 1, &mut |_| {});
    assert_eq!(graph.microphones(GAME), set(&[ASSIST]));
    // Again, out of range, and of a node that doesn't exist or select:
    // nothing.
    graph.select_audio(AudioId(0), 1, &mut |_| {});
    graph.select_audio(AudioId(0), 2, &mut |_| {});
    graph.select_audio(AudioId(9), 0, &mut |_| {});
    graph.select_audio(AudioId(1), 1, &mut |_| {});
    assert_eq!(graph.microphones(GAME), set(&[ASSIST]));
    assert_eq!(graph.speakers(GAME), set(&[PRIMARY, ASSIST]));
    assert_eq!(graph.audio_selected(AudioId(1)), None);
    assert_eq!(graph.audio_selected(AudioId(9)), None);

    graph.switch_audio(AudioId(0), &mut |_| {});
    assert_eq!(graph.microphones(GAME), set(&[PRIMARY]));
    graph.switch_audio(AudioId(9), &mut |_| {});

    // A pad that is gone is not selected, the selection staying put.
    graph.set_present(ASSIST, false, &mut |_| {});
    graph.select_audio(AudioId(0), 1, &mut |_| {});
    assert_eq!(graph.microphones(GAME), set(&[PRIMARY]));
}

// --- whoever has the virtual pad --------------------------------------------

#[test]
fn an_active_node_follows_a_toggle_s_hand_off() {
    let mut graph = assist(
        Mode::Toggle,
        vec![speaker(AudioMode::Active), microphone(AudioMode::Active)],
    );
    assert_eq!(graph.speakers(GAME), set(&[PRIMARY]));
    assert_eq!(graph.microphones(GAME), set(&[PRIMARY]));

    // The toggle's own button, the assist's, which is the controls': the
    // sound and the
    // voice go with them.
    step(&mut graph, ASSIST, pad().with(MODE, 1.0));
    assert_eq!(graph.selected(NodeId(0)), Some(1));
    assert_eq!(graph.speakers(GAME), set(&[ASSIST]));
    assert_eq!(graph.microphones(GAME), set(&[ASSIST]));
    assert_eq!(graph.speakers(GAME), graph.feedback_targets(GAME));
}

/// What a game plays for the actuators is feedback, and goes where its
/// rumble would, whatever the audio nodes say of the sound.
#[test]
fn what_is_felt_goes_where_a_rumble_would() {
    let speakers_of_the_assist = || AudioSpec {
        pads: vec![ASSIST],
        ..speaker(AudioMode::All)
    };
    let mut graph = assist(Mode::Toggle, vec![speakers_of_the_assist()]);
    let route = |graph: &Graph| graph.audio_route(GAME);
    assert_eq!(route(&graph).speakers, set(&[ASSIST]));
    assert_eq!(route(&graph).haptics, set(&[PRIMARY]));
    step(&mut graph, ASSIST, pad().with(MODE, 1.0));
    assert_eq!(route(&graph).speakers, set(&[ASSIST]));
    assert_eq!(route(&graph).haptics, set(&[ASSIST]));

    // The pad that has it gone, the other is who is left to feel it; and
    // with both gone, nobody, though the feedback still has an address.
    graph.set_present(ASSIST, false, &mut |_| {});
    assert_eq!(route(&graph).haptics, set(&[PRIMARY]));
    graph.set_present(PRIMARY, false, &mut |_| {});
    assert_ne!(graph.feedback_targets(GAME), SourceSet::EMPTY);
    assert_eq!(route(&graph).haptics, SourceSet::EMPTY);

    // A microphone alone brings them too; no audio at all, and a virtual
    // pad that doesn't exist, none.
    let heard = assist(Mode::Priority, vec![microphone(AudioMode::All)]);
    assert_eq!(heard.haptics(GAME), heard.feedback_targets(GAME));
    let silent = assist(Mode::Priority, Vec::new());
    assert_eq!(route(&silent), AudioRoute::default());
    assert_ne!(silent.feedback_targets(GAME), SourceSet::EMPTY);
    assert_eq!(heard.haptics(SinkId(1)), SourceSet::EMPTY);
}

#[test]
fn an_active_node_joins_everyone_where_nobody_is_selected() {
    let graph = assist(Mode::Priority, vec![speaker(AudioMode::Active)]);
    assert_eq!(graph.speakers(GAME), set(&[PRIMARY, ASSIST]));
}

#[test]
fn an_active_node_joins_nobody_a_game_s_feedback_does_not_reach() {
    let mut spec = assist_spec(Mode::Priority, vec![speaker(AudioMode::Active)]);
    let NodeSpec::Mux { config, .. } = &mut spec.nodes[0] else {
        unreachable!()
    };
    // The helper doesn't feel this game, so doesn't hear it either.
    config.feedback = MuxFeedback::Inputs(0b01);
    let graph = Graph::build(spec).unwrap();
    assert_eq!(graph.speakers(GAME), set(&[PRIMARY]));
}

#[test]
fn an_active_node_joins_only_its_own_pads_and_those_that_are_there() {
    let mut only_assist = speaker(AudioMode::Active);
    only_assist.pads = vec![ASSIST];
    let mut graph = assist(Mode::Priority, vec![only_assist]);
    assert_eq!(graph.speakers(GAME), set(&[ASSIST]));
    graph.set_present(ASSIST, false, &mut |_| {});
    assert!(graph.speakers(GAME).is_empty());
}

/// One helper lent to one of two players at a time: the sound of the
/// game the helper is in reaches the helper, and the other's doesn't.
#[test]
fn an_active_node_follows_a_helper_between_two_players() {
    let (one, two, helper) = (SourceId(0), SourceId(1), SourceId(2));
    let all = vec![one, two, helper];
    let audio = |sink| AudioSpec {
        end: AudioEnd::Speaker,
        sink: SinkId(sink),
        pads: all.clone(),
        mode: AudioMode::Active,
        switch: None,
    };
    let player = |pad, output| NodeSpec::Mux {
        inputs: vec![Input::Source(pad), Input::Node(NodeId(0), output)],
        config: MuxConfig::new(Mode::Priority, &Layout::gamepad()),
    };
    let mut graph = Graph::build(GraphSpec {
        audio: vec![audio(0), audio(1)],
        switches: Vec::new(),
        sources: vec![source(), source(), source()],
        nodes: vec![
            NodeSpec::Demux {
                input: Input::Source(helper),
                config: DemuxConfig::new(DemuxMode::Unicast, 2),
            },
            player(one, 0),
            player(two, 1),
        ],
        sinks: vec![Input::Node(NodeId(1), 0), Input::Node(NodeId(2), 0)],
    })
    .unwrap();
    assert_eq!(graph.speakers(SinkId(0)), set(&[one, helper]));
    assert_eq!(graph.speakers(SinkId(1)), set(&[two]));

    step(&mut graph, helper, pad().with(MODE, 1.0));
    assert_eq!(graph.speakers(SinkId(0)), set(&[one]));
    assert_eq!(graph.speakers(SinkId(1)), set(&[two, helper]));
}

// --- a named switch ---------------------------------------------------------

/// A toggle and a voice that follow one switch: one press hands over the
/// controls and the microphone together.
fn handing_over() -> Graph {
    let mut toggle = MuxConfig::new(Mode::Toggle, &Layout::gamepad());
    toggle.switch = None;
    Graph::build(GraphSpec {
        audio: vec![
            node(
                AudioEnd::Microphone,
                AudioMode::Selected,
                Some(AudioSwitch::Named(0)),
            ),
            speaker(AudioMode::All),
        ],
        switches: vec![NamedSwitch {
            button: MODE,
            followers: vec![NodeId(0)],
        }],
        sources: vec![source(), source()],
        nodes: vec![NodeSpec::Mux {
            inputs: vec![Input::Source(PRIMARY), Input::Source(ASSIST)],
            config: toggle,
        }],
        sinks: vec![Input::Node(NodeId(0), 0)],
    })
    .unwrap()
}

#[test]
fn one_press_of_a_named_switch_hands_over_the_controls_and_the_voice() {
    let mut graph = handing_over();
    assert_eq!(graph.audio_follows(AudioId(0)), Some(0));
    assert_eq!(graph.audio_follows(AudioId(1)), None);
    assert_eq!(graph.audio_follows(AudioId(9)), None);
    assert_eq!(graph.microphones(GAME), set(&[PRIMARY]));

    step(&mut graph, ASSIST, pad().with(MODE, 1.0).with(SOUTH, 1.0));
    assert_eq!(graph.selected(NodeId(0)), Some(1));
    assert_eq!(graph.audio_selected(AudioId(0)), Some(1));
    assert_eq!(graph.microphones(GAME), set(&[ASSIST]));
    assert_eq!(graph.sink(GAME).get(SOUTH), 1.0, "the assist has the pad");
    assert_eq!(graph.sink(GAME).get(MODE), 0.0);
    // The speakers follow nothing and are everyone's still.
    assert_eq!(graph.speakers(GAME), set(&[PRIMARY, ASSIST]));
}

#[test]
fn a_client_moves_everything_that_follows_a_named_switch_by_any_of_it() {
    let mut graph = handing_over();
    // By the audio node.
    graph.switch_audio(AudioId(0), &mut |_| {});
    assert_eq!(graph.selected(NodeId(0)), Some(1));
    assert_eq!(graph.microphones(GAME), set(&[ASSIST]));
    graph.select_audio(AudioId(0), 0, &mut |_| {});
    assert_eq!(graph.selected(NodeId(0)), Some(0));
    assert_eq!(graph.microphones(GAME), set(&[PRIMARY]));
    graph.select_audio(AudioId(0), 5, &mut |_| {});
    assert_eq!(graph.microphones(GAME), set(&[PRIMARY]), "out of range");
    // And by the mux.
    graph.switch(NodeId(0), &mut |_| {});
    assert_eq!(graph.audio_selected(AudioId(0)), Some(1));
    assert_eq!(graph.microphones(GAME), set(&[ASSIST]));
}

#[test]
fn a_voice_that_follows_a_named_switch_rests_while_its_selected_pad_is_gone() {
    let mut graph = handing_over();
    graph.set_present(PRIMARY, false, &mut |_| {});
    // Not lent to the assist: the mux rests too, and they stay together.
    assert!(graph.microphones(GAME).is_empty());
    assert_eq!(graph.audio_selected(AudioId(0)), Some(0));
    assert_eq!(graph.selected(NodeId(0)), Some(0));

    graph.set_present(PRIMARY, true, &mut |_| {});
    assert_eq!(graph.microphones(GAME), set(&[PRIMARY]));
}

#[test]
fn a_named_switch_can_have_audio_nodes_alone_to_follow_it() {
    let mut spec = assist_spec(
        Mode::Priority,
        vec![
            node(
                AudioEnd::Speaker,
                AudioMode::Selected,
                Some(AudioSwitch::Named(0)),
            ),
            node(
                AudioEnd::Microphone,
                AudioMode::Selected,
                Some(AudioSwitch::Named(0)),
            ),
        ],
    );
    spec.switches = vec![NamedSwitch {
        button: SELECT,
        followers: Vec::new(),
    }];
    let mut graph = Graph::build(spec).unwrap();
    step(&mut graph, PRIMARY, pad().with(SELECT, 1.0));
    assert_eq!(graph.speakers(GAME), set(&[ASSIST]));
    assert_eq!(graph.microphones(GAME), set(&[ASSIST]));
    assert_eq!(graph.sink(GAME).get(SELECT), 0.0, "its button is taken");
}

// --- push to talk -----------------------------------------------------------

fn push_to_talk() -> Graph {
    assist(
        Mode::Priority,
        vec![microphone(AudioMode::Held(LEFT_THUMB))],
    )
}

#[test]
fn a_held_button_joins_its_pad_for_as_long_as_it_is_held() {
    let mut graph = push_to_talk();
    assert!(graph.microphones(GAME).is_empty(), "nobody is talking");

    step(&mut graph, ASSIST, pad().with(LEFT_THUMB, 1.0));
    assert_eq!(graph.microphones(GAME), set(&[ASSIST]));
    // Both may talk at once.
    step(&mut graph, PRIMARY, pad().with(LEFT_THUMB, 1.0));
    assert_eq!(graph.microphones(GAME), set(&[PRIMARY, ASSIST]));

    step(&mut graph, ASSIST, pad());
    assert_eq!(graph.microphones(GAME), set(&[PRIMARY]));
    step(&mut graph, PRIMARY, pad());
    assert!(graph.microphones(GAME).is_empty());
}

#[test]
fn a_held_button_reaches_no_virtual_pad() {
    let mut graph = push_to_talk();
    let mut seen = Vec::new();
    graph.update(
        PRIMARY,
        pad().with(LEFT_THUMB, 1.0).with(SOUTH, 1.0),
        &mut |change| seen.push(change.control),
    );
    assert_eq!(seen, [SOUTH]);
    assert_eq!(graph.sink(GAME).get(LEFT_THUMB), 0.0);
}

#[test]
fn a_pad_that_goes_while_holding_the_button_stops_talking() {
    let mut graph = push_to_talk();
    step(&mut graph, ASSIST, pad().with(LEFT_THUMB, 1.0));
    graph.set_present(ASSIST, false, &mut |_| {});
    assert!(graph.microphones(GAME).is_empty());
    // Back, it is at rest: it isn't holding what it held as it went.
    graph.set_present(ASSIST, true, &mut |_| {});
    assert!(graph.microphones(GAME).is_empty());
}

// --- what is refused --------------------------------------------------------

fn refused(audio: AudioSpec) -> GraphError {
    Graph::build(assist_spec(Mode::Priority, vec![audio])).unwrap_err()
}

#[test]
fn an_audio_node_no_step_could_follow_is_refused() {
    let with = |change: &dyn Fn(&mut AudioSpec)| {
        let mut audio = speaker(AudioMode::All);
        change(&mut audio);
        refused(audio)
    };
    let button = |button| Some(AudioSwitch::Button { pad: None, button });
    let bad = GraphError::BadAudio;

    assert_eq!(
        with(&|audio| audio.sink = SinkId(1)),
        bad,
        "no such virtual pad"
    );
    assert_eq!(with(&|audio| audio.pads = Vec::new()), bad, "no pads");
    assert_eq!(
        with(&|audio| audio.pads = vec![SourceId(2)]),
        bad,
        "no such pad"
    );
    assert_eq!(with(&|audio| audio.pads = vec![SourceId(40)]), bad);
    assert_eq!(
        with(&|audio| audio.pads = vec![ASSIST, ASSIST]),
        bad,
        "a pad twice"
    );
    assert_eq!(
        with(&|audio| audio.mode = AudioMode::Held(LEFT_X)),
        bad,
        "an axis can't be held"
    );
    assert_eq!(
        with(&|audio| audio.mode = AudioMode::Held(Control::Button(200))),
        bad
    );
    // A switch only on a node that selects.
    for mode in [AudioMode::All, AudioMode::Active, AudioMode::Held(SOUTH)] {
        assert_eq!(
            with(&|audio| {
                audio.mode = mode;
                audio.switch = button(SELECT);
            }),
            bad
        );
    }
    let selecting = |switch| {
        with(&|audio| {
            audio.mode = AudioMode::Selected;
            audio.switch = switch;
        })
    };
    assert_eq!(selecting(button(LEFT_X)), bad, "an axis is no switch");
    assert_eq!(selecting(button(Control::Button(200))), bad);
    assert_eq!(
        selecting(Some(AudioSwitch::Button {
            pad: Some(2),
            button: SELECT,
        })),
        bad,
        "the node has no third pad"
    );
    assert_eq!(
        selecting(Some(AudioSwitch::Named(0))),
        bad,
        "no such switch"
    );
    assert!(bad.to_string().contains("audio node"));
}

#[test]
fn more_audio_nodes_than_a_graph_may_have_are_refused() {
    let many = |count| {
        Graph::build(assist_spec(
            Mode::Priority,
            vec![speaker(AudioMode::All); count],
        ))
    };
    assert!(many(MAX_AUDIO).is_ok());
    assert_eq!(many(MAX_AUDIO + 1).unwrap_err(), GraphError::BadAudio);
}

#[test]
fn a_follower_with_another_number_of_pads_than_the_switch_has_choices_is_refused() {
    let mut toggle = MuxConfig::new(Mode::Toggle, &Layout::gamepad());
    toggle.switch = None;
    let mut one_pad = node(
        AudioEnd::Microphone,
        AudioMode::Selected,
        Some(AudioSwitch::Named(0)),
    );
    one_pad.pads = vec![PRIMARY];
    let spec = GraphSpec {
        audio: vec![one_pad],
        switches: vec![NamedSwitch {
            button: MODE,
            followers: vec![NodeId(0)],
        }],
        sources: vec![source(), source()],
        nodes: vec![NodeSpec::Mux {
            inputs: vec![Input::Source(PRIMARY), Input::Source(ASSIST)],
            config: toggle,
        }],
        sinks: vec![Input::Node(NodeId(0), 0)],
    };
    assert_eq!(Graph::build(spec).unwrap_err(), GraphError::BadSwitch);
}
