//! Tests of a profile's audio: the audio nodes that a preset's two keys
//! and the full form's tables become, and the errors reported for a
//! table that is wrong.

use ctrlassist_core::{
    AudioEnd, AudioMode, AudioSpec, AudioSwitch, Graph, MAX_AUDIO, NamedSwitch, NodeId, SinkId,
    SourceId, gamepad,
};

use super::{plan, refusal};

const PRIMARY: SourceId = SourceId(1);
const ASSIST: SourceId = SourceId(0);

/// Returns a preset of two pads, followed by the lines in `rest`. Its
/// sources are numbered in name order, so the assist is the first.
fn preset(mode: &str, rest: &str) -> String {
    format!(
        "mode = \"{mode}\"\nprimary = \"model:0001:0001\"\nassist = \"model:0002:0002\"\n{rest}"
    )
}

fn node(end: AudioEnd, pads: &[SourceId], mode: AudioMode) -> AudioSpec {
    AudioSpec {
        end,
        sink: SinkId(0),
        pads: pads.to_vec(),
        mode,
        switch: None,
    }
}

#[test]
fn a_preset_that_says_nothing_of_audio_has_none() {
    let quiet = plan(&preset("priority", "")).unwrap();
    assert!(quiet.graph.audio.is_empty());
    assert!(quiet.audio.is_empty());
    // Writing `none` means the same as leaving the keys out.
    let none = plan(&preset(
        "priority",
        "speaker = \"none\"\nmicrophone = \"none\"\n",
    ))
    .unwrap();
    assert_eq!(none.graph, quiet.graph);
}

#[test]
fn a_preset_s_two_keys_are_an_audio_node_each() {
    let both = [PRIMARY, ASSIST];
    let cases = [
        ("all", &both[..], AudioMode::All),
        ("primary", &[PRIMARY][..], AudioMode::All),
        ("assist", &[ASSIST][..], AudioMode::All),
        ("active", &both[..], AudioMode::Active),
    ];
    for (word, pads, mode) in cases {
        let sound = plan(&preset("toggle", &format!("speaker = \"{word}\"\n"))).unwrap();
        assert_eq!(sound.audio, ["speaker"], "{word}");
        assert_eq!(
            sound.graph.audio,
            [node(AudioEnd::Speaker, pads, mode)],
            "{word}"
        );
        let voice = plan(&preset("average", &format!("microphone = \"{word}\"\n"))).unwrap();
        assert_eq!(voice.audio, ["microphone"], "{word}");
        assert_eq!(
            voice.graph.audio,
            [node(AudioEnd::Microphone, pads, mode)],
            "{word}"
        );
    }

    // Each key becomes an audio node of its own, and the nodes are in
    // the order of their names.
    let two = plan(&preset(
        "priority",
        "speaker = \"all\"\nmicrophone = \"active\"\n",
    ))
    .unwrap();
    assert_eq!(two.audio, ["microphone", "speaker"]);
    assert_eq!(
        two.graph.audio,
        [
            node(AudioEnd::Microphone, &both, AudioMode::Active),
            node(AudioEnd::Speaker, &both, AudioMode::All),
        ]
    );
}

#[test]
fn an_active_preset_s_sound_goes_with_the_toggle() {
    let handed = plan(&preset("toggle", "speaker = \"active\"\n")).unwrap();
    let mut graph = Graph::build(handed.graph).unwrap();
    assert_eq!(graph.speakers(SinkId(0)), PRIMARY.into());
    graph.switch(NodeId(0), &mut |_| {});
    assert_eq!(graph.speakers(SinkId(0)), ASSIST.into());
}

/// Returns a profile in the full form that has two pads and a virtual
/// pad, followed by the tables in `rest`.
fn full(rest: &str) -> String {
    format!(
        "[source.one]\npad = \"model:0001:0001\"\n[source.two]\npad = \"model:0002:0002\"\n\
         [node.share]\nmux = \"toggle\"\ninputs = [\"one\", \"two\"]\n\
         [sink.game]\ninput = \"share\"\n{rest}"
    )
}

const ONE: SourceId = SourceId(0);
const TWO: SourceId = SourceId(1);

#[test]
fn the_full_form_s_audio_tables_are_the_nodes_they_describe() {
    let text = full(
        "[audio.sound]\nspeaker = \"game\"\npads = [\"two\", \"one\"]\n\
         [audio.voice]\nmicrophone = \"game\"\npads = [\"one\", \"two\"]\nmode = \"active\"\n\
         [audio.talk]\nmicrophone = \"game\"\npads = [\"two\"]\nmode = \"held\"\nbutton = \"left-thumb\"\n",
    );
    let planned = plan(&text).unwrap();
    assert_eq!(planned.audio, ["sound", "talk", "voice"]);
    assert_eq!(
        planned.graph.audio,
        [
            // A node without a mode joins all of its pads.
            node(AudioEnd::Speaker, &[TWO, ONE], AudioMode::All),
            node(
                AudioEnd::Microphone,
                &[TWO],
                AudioMode::Held(gamepad::LEFT_THUMB)
            ),
            node(AudioEnd::Microphone, &[ONE, TWO], AudioMode::Active),
        ]
    );
    assert!(Graph::build(planned.graph).is_ok());
}

#[test]
fn an_audio_node_that_selects_has_a_switch_a_named_one_or_none() {
    let selecting = |switch: &str| {
        let text = full(&format!(
            "[audio.voice]\nmicrophone = \"game\"\npads = [\"one\", \"two\"]\nmode = \"selected\"\n{switch}"
        ));
        let planned = plan(&text).unwrap();
        assert_eq!(planned.graph.audio[0].mode, AudioMode::Selected);
        planned.graph.audio[0].switch
    };
    assert_eq!(selecting(""), None, "a client alone");
    assert_eq!(selecting("switch = false\n"), None);
    assert_eq!(
        selecting("switch = \"select\"\n"),
        Some(AudioSwitch::Button {
            pad: None,
            button: gamepad::SELECT,
        })
    );
    assert_eq!(
        selecting("switch = { button = \"select\", input = \"two\" }\n"),
        Some(AudioSwitch::Button {
            pad: Some(1),
            button: gamepad::SELECT,
        })
    );
}

/// Returns a profile in which a toggle and the audio node of a
/// microphone follow the same switch. `pads` is the audio node's list of
/// pads.
fn handing_over(pads: &str) -> String {
    format!(
        "[source.one]\npad = \"model:0001:0001\"\n[source.two]\npad = \"model:0002:0002\"\n\
         [switch.hand-off]\n\
         [node.share]\nmux = \"toggle\"\ninputs = [\"one\", \"two\"]\nswitch = \"hand-off\"\n\
         [sink.game]\ninput = \"share\"\n\
         [audio.voice]\nmicrophone = \"game\"\npads = {pads}\nmode = \"selected\"\nswitch = \"hand-off\"\n"
    )
}

#[test]
fn an_audio_node_follows_a_named_switch_with_the_toggles_that_do() {
    let planned = plan(&handing_over("[\"one\", \"two\"]")).unwrap();
    assert_eq!(
        planned.graph.switches,
        [NamedSwitch {
            button: gamepad::MODE,
            followers: vec![NodeId(0)],
        }]
    );
    assert_eq!(planned.graph.audio[0].switch, Some(AudioSwitch::Named(0)));

    let mut graph = Graph::build(planned.graph).unwrap();
    assert_eq!(graph.microphones(SinkId(0)), ONE.into());
    graph.switch(NodeId(0), &mut |_| {});
    assert_eq!(
        graph.microphones(SinkId(0)),
        TWO.into(),
        "with the controls"
    );

    // A named switch that only audio nodes follow is valid too.
    let alone = full(
        "[switch.voices]\nbutton = \"select\"\n\
         [audio.voice]\nmicrophone = \"game\"\npads = [\"one\", \"two\"]\nmode = \"selected\"\nswitch = \"voices\"\n",
    );
    let planned = plan(&alone).unwrap();
    assert_eq!(
        planned.graph.switches,
        [NamedSwitch {
            button: gamepad::SELECT,
            followers: Vec::new(),
        }]
    );
    assert!(Graph::build(planned.graph).is_ok());
}

#[test]
fn what_is_wrong_with_an_audio_node_is_said_with_where() {
    let voice = |rest: &str| full(&format!("[audio.voice]\n{rest}"));
    let cases: Vec<(String, &str, &str)> = vec![
        (
            voice("pads = [\"one\"]\n"),
            "audio.voice",
            "needs `speaker` or `microphone`",
        ),
        (
            voice("speaker = \"game\"\nmicrophone = \"game\"\npads = [\"one\"]\n"),
            "audio.voice",
            "not both",
        ),
        (
            voice("speaker = \"nope\"\npads = [\"one\"]\n"),
            "audio.voice.speaker",
            "no sink named `nope`",
        ),
        (
            voice("microphone = \"share\"\npads = [\"one\"]\n"),
            "audio.voice.microphone",
            "no sink named `share`",
        ),
        (
            voice("speaker = \"game\"\n"),
            "audio.voice.pads",
            "at least one pad",
        ),
        (
            voice("speaker = \"game\"\npads = [\"one\", \"three\"]\n"),
            "audio.voice.pads[1]",
            "no source named `three`",
        ),
        (
            voice("speaker = \"game\"\npads = [\"share\"]\n"),
            "audio.voice.pads[0]",
            "`share` is a node",
        ),
        (
            voice("speaker = \"game\"\npads = [\"one\", \"two\", \"one\"]\n"),
            "audio.voice.pads[2]",
            "among these pads already",
        ),
        (
            voice("speaker = \"game\"\npads = [\"one\"]\nmode = \"held\"\n"),
            "audio.voice.button",
            "needs the button",
        ),
        (
            voice("speaker = \"game\"\npads = [\"one\"]\nmode = \"held\"\nbutton = \"nope\"\n"),
            "audio.voice.button",
            "no button named `nope`",
        ),
        (
            voice("speaker = \"game\"\npads = [\"one\"]\nbutton = \"south\"\n"),
            "audio.voice.button",
            "only the `held` mode has a button",
        ),
        (
            voice("speaker = \"game\"\npads = [\"one\"]\nswitch = \"select\"\n"),
            "audio.voice.switch",
            "only a node whose mode is `selected`",
        ),
        (
            voice("speaker = \"game\"\npads = [\"one\"]\nmode = \"selected\"\nswitch = true\n"),
            "audio.voice.switch",
            "write `false` for none",
        ),
        (
            voice("speaker = \"game\"\npads = [\"one\"]\nmode = \"selected\"\nswitch = \"nope\"\n"),
            "audio.voice.switch",
            "no button named `nope`",
        ),
        (
            voice(
                "speaker = \"game\"\npads = [\"one\"]\nmode = \"selected\"\nswitch = { button = \"select\", input = \"two\" }\n",
            ),
            "audio.voice.switch.input",
            "`two` isn't one of this node's pads",
        ),
        (
            voice(
                "speaker = \"game\"\npads = [\"one\"]\nmode = \"selected\"\nswitch = { button = \"nope\", input = \"one\" }\n",
            ),
            "audio.voice.switch.button",
            "no button named `nope`",
        ),
        // An audio node with the name of a node, because `select` asks
        // for either by its name.
        (
            full("[audio.share]\nspeaker = \"game\"\npads = [\"one\"]\n"),
            "audio.share",
            "is a node's name too",
        ),
        // A name that no table may have, a mode that doesn't exist, and
        // a key that no audio table has.
        (
            full("[audio.Voice]\nspeaker = \"game\"\npads = [\"one\"]\n"),
            "audio.Voice",
            "",
        ),
        (
            voice("speaker = \"game\"\npads = [\"one\"]\nmode = \"loudest\"\n"),
            "line",
            "unknown variant `loudest`",
        ),
        (
            voice("speaker = \"game\"\npads = [\"one\"]\ngain = 2\n"),
            "line",
            "unknown field `gain`",
        ),
        // A number of pads that differs from the number of choices of
        // the switch that the node follows.
        (
            handing_over("[\"one\"]"),
            "audio.voice.pads",
            "as many pads as `share` has inputs, which is 2",
        ),
    ];
    for (text, want_at, want) in cases {
        let (at, problem) = refusal(&text);
        // Text that isn't a profile at all is reported with its line.
        let at = if at.starts_with("line ") {
            "line"
        } else {
            at.as_str()
        };
        assert_eq!(at, want_at, "{problem}");
        assert!(problem.contains(want), "{at}: {problem}");
    }
}

#[test]
fn a_button_an_audio_node_takes_is_not_also_a_node_s_own() {
    // The toggle's own switch is the Mode button of its second input.
    // The audio node would take that button from the pad before the
    // toggle saw it.
    let text = full(
        "[audio.voice]\nmicrophone = \"game\"\npads = [\"one\", \"two\"]\nmode = \"selected\"\nswitch = \"mode\"\n",
    );
    let (at, problem) = refusal(&text);
    assert_eq!(at, "node.share");
    assert!(
        problem.contains("the audio node `voice` takes this node's button from the pad `two`"),
        "{problem}"
    );
    // The same applies to a button that is held.
    let text = full(
        "[audio.voice]\nmicrophone = \"game\"\npads = [\"two\"]\nmode = \"held\"\nbutton = \"mode\"\n",
    );
    assert_eq!(refusal(&text).0, "node.share");
    // If the audio node takes the button only from the other pad, the
    // toggle keeps its own.
    let text = full(
        "[audio.voice]\nmicrophone = \"game\"\npads = [\"one\", \"two\"]\nmode = \"selected\"\nswitch = { button = \"mode\", input = \"one\" }\n",
    );
    assert!(plan(&text).is_ok());
}

#[test]
fn audio_belongs_to_the_presets_of_one_virtual_pad_or_to_the_full_form() {
    let said = |text: &str, want_at: &str, want: &str| {
        let (at, problem) = refusal(text);
        let at = if at.starts_with("line ") {
            "line"
        } else {
            at.as_str()
        };
        assert_eq!(at, want_at, "{problem}");
        assert!(problem.contains(want), "{at}: {problem}");
    };
    for key in ["speaker", "microphone"] {
        said(
            &format!("mode = \"unicast\"\npad = \"model:0001:0001\"\n{key} = \"all\"\n"),
            key,
            "priority, average, toggle and disguise",
        );
        // This is a preset's key in a profile that names no preset. The
        // full form uses an `[audio.*]` table for the same thing.
        said(
            &format!("{key} = \"all\"\n{}", full("")),
            key,
            "belongs to a preset",
        );
    }
    said(
        &preset(
            "priority",
            "[audio.voice]\nmicrophone = \"virtual\"\npads = [\"primary\"]\n",
        ),
        "mode",
        "not both",
    );
    said(
        &preset("priority", "speaker = \"loud\"\n"),
        "line",
        "unknown variant `loud`",
    );
}

#[test]
fn a_profile_has_at_most_as_many_audio_nodes_as_a_graph_may() {
    let tables = |count: usize| {
        let mut rest = String::new();
        for number in 0..count {
            rest.push_str(&format!(
                "[audio.n{number}]\nspeaker = \"game\"\npads = [\"one\"]\n"
            ));
        }
        full(&rest)
    };
    assert!(plan(&tables(MAX_AUDIO)).is_ok());
    let (at, problem) = refusal(&tables(MAX_AUDIO + 1));
    assert_eq!(at, "audio");
    assert!(problem.contains("at most 64 audio nodes"), "{problem}");
}
