//! The Profiles pane: its rows from kept profiles and served fields,
//! what the window holds until a change makes a profile, and the pane
//! in the window.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use ctrlassist::form::{self, Values};
use ctrlassist::{Pad, Phase, Problem, Profile, Setup, SetupNode, SetupSink, SetupSource};
use ctrlassist_gui::profiles::{self, Known};
use ctrlassist_gui::{
    AppWindow, Pane, ProfileFieldRow, ProfileRow, Profiles, Setups, keys, nav, setups,
};
use slint::{ComponentHandle, Model as _, SharedString};
use tokio::sync::mpsc::UnboundedReceiver;

use crate::support::{activate_shown, find_by_accessible_id, settle};

const COUCH: &str = "mode = \"priority\"\nprimary = \"0a:1b:2c:3d:4e:14\"\nassist = \"model:054c:09cc\"\nidentity = \"xbox\"\nhide = \"grab\"\n";
const FULL: &str = include_str!("../../../ctrlassist-protocol/tests/it/fixtures/full.toml");

fn pad(id: &str, name: &str, connected: bool) -> Pad {
    Pad {
        battery: None,
        id: id.to_string(),
        name: name.to_string(),
        vendor: 0x054c,
        product: 0x0ce6,
        connected,
        hidden: false,
        closed: false,
        setup: None,
        rumble: Some(true),
        identify: true,
        bus: connected.then_some(3),
        connection: None,
    }
}

fn profile(name: &str, toml: &str) -> Profile {
    Profile {
        name: name.to_string(),
        toml: toml.to_string(),
        unset: Vec::new(),
        problem: None,
    }
}

fn known() -> Known {
    Known {
        profiles: vec![
            profile(
                "quick",
                "mode = \"toggle\"\nprimary = \"address:0a:1b:2c:3d:4e:14\"\nassist = \"address:1a:2b:3c:4d:5e:da\"\n",
            ),
            profile("couch", COUCH),
            profile("attic", FULL),
            Profile {
                unset: Vec::new(),
                problem: Some(Problem {
                    at: "mode".into(),
                    message: "no such preset".into(),
                }),
                ..profile("broken", "mode = \"sideways\"\n")
            },
            // As a daemon makes it: its pads still to choose.
            Profile {
                unset: vec!["primary".to_string(), "assist".to_string()],
                ..profile("default", ctrlassist_protocol::profile::DEFAULT_TOML)
            },
        ],
        setups: vec![Setup {
            name: "quick".to_string(),
            start: 1,
            phase: Phase::Running,
            reason: None,
            sources: vec![
                SetupSource {
                    name: "assist".to_string(),
                    pad: Some("address:1a:2b:3c:4d:5e:da".to_string()),
                    present: true,
                    no_card: false,
                },
                SetupSource {
                    name: "primary".to_string(),
                    pad: Some("address:0a:1b:2c:3d:4e:14".to_string()),
                    present: true,
                    no_card: false,
                },
            ],
            sinks: vec![SetupSink {
                battery: None,
                name: "virtual".to_string(),
                identity: "generic".to_string(),
                node: Some("/dev/input/event31".to_string()),
                speakers: Vec::new(),
                microphones: Vec::new(),
                haptics: Vec::new(),
            }],
            nodes: vec![SetupNode {
                name: "mux".to_string(),
                choices: vec!["primary".to_string(), "assist".to_string()],
                selected: 0,
            }],
            // Its profile has changed since it started.
            stale: true,
        }],
        pads: vec![
            pad("serial:045e:02dd:7EED821FFB17", "Xbox pad", false),
            pad("address:1a:2b:3c:4d:5e:da", "Wireless Controller", true),
            pad("address:0a:1b:2c:3d:4e:14", "DualSense", true),
        ],
        fields: form::fields(),
        audio: None,
        hiding: None,
    }
}

fn row<'a>(rows: &'a [ProfileRow], name: &str) -> &'a ProfileRow {
    rows.iter()
        .find(|row| row.name == name)
        .expect("the profile has a row")
}

/// Every field of a row's form, in whichever card it is shown.
fn fields(row: &ProfileRow) -> Vec<ProfileFieldRow> {
    let mut all: Vec<ProfileFieldRow> = row.input_fields.iter().collect();
    if !row.identity_field.key.is_empty() {
        all.push(row.identity_field.clone());
    }
    all.extend(row.output_fields.iter());
    all.extend(row.preset_fields.iter());
    all.extend(row.audio_fields.iter());
    all
}

/// The keys of a row's fields, sorted.
fn keys(row: &ProfileRow) -> Vec<String> {
    let mut keys: Vec<String> = fields(row)
        .iter()
        .map(|field| field.key.to_string())
        .collect();
    keys.sort();
    keys
}

fn field(row: &ProfileRow, key: &str) -> ProfileFieldRow {
    fields(row)
        .into_iter()
        .find(|field| field.key == key)
        .expect("the form has the field")
}

/// A disguise has one pad: its form has the pad, the identity and what
/// one pad can be asked, on or off, with an audio card of its own.
#[test]
fn a_disguise_s_form_offers_on_and_off() {
    let mut known = known();
    known.profiles.push(profile(
        "solo",
        "mode = \"disguise\"\npad = \"address:0a:1b:2c:3d:4e:14\"\nspeaker = \"all\"\n",
    ));
    let rows = profiles::rows(&known, &BTreeMap::new());
    let solo = row(&rows, "solo");
    assert_eq!(
        keys(solo),
        [
            "hide",
            "identity",
            "microphone",
            "mode",
            "pad",
            "rumble",
            "speaker"
        ]
    );
    let options = |key: &str| -> Vec<(String, String)> {
        let field = field(solo, key);
        field
            .option_values
            .iter()
            .zip(field.options.iter())
            .map(|(value, label)| (value.to_string(), label.to_string()))
            .collect()
    };
    let pair = |value: &str, label: &str| (value.to_string(), label.to_string());
    assert_eq!(options("rumble"), [pair("all", "On"), pair("none", "Off")]);
    for key in ["speaker", "microphone"] {
        assert_eq!(
            options(key),
            [pair("none", "Off"), pair("all", "On")],
            "{key}"
        );
    }
    assert_eq!(field(solo, "speaker").value_label, "On");
    assert_eq!(field(solo, "mode").value_label, "Disguise");
    assert_eq!(solo.shape, "relay");
    assert_eq!(solo.audio_fields.row_count(), 2);
    // A preset of two pads is still offered every choice.
    assert_eq!(field(row(&rows, "couch"), "rumble").options.row_count(), 4);
}

/// A kept profile lacks its pads or is wrong as the daemon says, and not
/// as a form reads it. A form leaves out a choice its preset doesn't
/// offer and a key that is another preset's, so each of these, which the
/// daemon finds wrong for just that, would read as lacking only its pad.
#[test]
fn a_kept_profile_wrong_for_what_a_form_leaves_out_is_not_said_to_lack_its_pads() {
    use ctrlassist_protocol::profile::Profile as Written;
    let mut known = known();
    for (name, toml) in [
        ("solo", "mode = \"disguise\"\nrumble = \"primary\"\n"),
        ("desk", "mode = \"unicast\"\nrumble = \"none\"\n"),
    ] {
        // As a daemon lists it: wrong, with none of its pads to choose.
        let refused = Written::check(toml).unwrap_err();
        assert!(Written::unchosen_pads(toml).is_empty(), "{name}");
        known.profiles.push(Profile {
            problem: Some(Problem::from(refused)),
            ..profile(name, toml)
        });
    }
    let rows = profiles::rows(&known, &BTreeMap::new());
    for name in ["solo", "desk"] {
        let wrong = row(&rows, name);
        assert_eq!(
            (wrong.word.as_str(), wrong.note.as_str()),
            ("Wrong", "The daemon can't run it as it is written."),
            "{name}"
        );
        assert!(!wrong.can_start, "{name}");
    }
}

/// A preset of two pads has an audio card, as a disguise has, and one
/// that shares a pad out has none. A running profile says what keeps its
/// audio from being heard, and nothing of a profile that has none.
#[test]
fn a_profile_s_audio_is_a_card_and_what_is_wrong_with_it_a_note() {
    let mut known = known();
    known.profiles.push(profile(
        "solo",
        "mode = \"unicast\"\npad = \"address:0a:1b:2c:3d:4e:14\"\n",
    ));
    let rows = profiles::rows(&known, &BTreeMap::new());
    let audio = |name: &str| -> Vec<String> {
        let fields = row(&rows, name).audio_fields.iter();
        fields
            .map(|field| format!("{}: {}", field.label, field.value_label))
            .collect()
    };
    assert_eq!(audio("couch"), ["Speaker: Off", "Microphone: Off"]);
    assert!(audio("solo").is_empty() && audio("attic").is_empty());

    let note = |known: &Known| {
        let rows = profiles::rows(known, &BTreeMap::new());
        row(&rows, "quick").amiss.to_string()
    };
    let off = Some(ctrlassist::Audio::Off {
        reason: "PipeWire went away".to_string(),
    });
    known.audio.clone_from(&off);
    assert_eq!(note(&known), "", "it has no audio to miss");
    known.setups[0].sinks[0].speakers = vec!["primary".to_string()];
    assert_eq!(note(&known), "No audio: PipeWire went away.");
    known.audio = Some(ctrlassist::Audio::On);
    assert_eq!(note(&known), "");
    known.setups[0].sources[1].no_card = true;
    let part = profiles_part(&known.setups[0].sources[1].name);
    assert_eq!(
        note(&known),
        format!("{part} has no sound card, so it carries no audio.")
    );
}

/// A controller that isn't hidden, behind a virtual one of its own kind,
/// is said on the profile that runs, with what would hide it.
#[test]
fn a_running_profile_says_which_controller_a_game_may_see_twice() {
    let mut known = known();
    let said = |known: &Known| {
        let rows = profiles::rows(known, &BTreeMap::new());
        row(&rows, "quick").amiss.to_string()
    };
    known.setups[0].sinks[0].identity = "dualsense".to_string();
    let taken: Vec<_> = known.setups[0]
        .sources
        .iter()
        .filter(|source| source.present)
        .filter_map(|source| source.pad.clone())
        .collect();
    assert!(!taken.is_empty());
    for pad in &mut known.pads {
        pad.hidden = true;
        if taken.contains(&pad.id) {
            pad.vendor = 0x054c;
        }
    }
    assert_eq!(said(&known), "");
    for pad in &mut known.pads {
        pad.hidden = false;
    }
    known.hiding = Some(ctrlassist::Hiding::Grab);
    assert!(
        said(&known).contains("stutter. The hiding service isn't running."),
        "{}",
        said(&known)
    );
    known.hiding = Some(ctrlassist::Hiding::Service);
    assert!(said(&known).contains("stutter. Set Visibility to Hidden."));
    known.setups[0].sinks[0].identity = "xbox".to_string();
    assert_eq!(said(&known), "");
}

/// A part's name as the window writes it.
fn profiles_part(name: &str) -> String {
    ctrlassist_gui::status::capitalized(name)
}

#[test]
fn rows_show_a_preset_as_a_form_and_anything_else_as_text() {
    let rows = profiles::rows(&known(), &BTreeMap::new());
    let names: Vec<&str> = rows.iter().map(|row| row.name.as_str()).collect();
    // The one that runs first; then the default profile, and the rest
    // by name.
    assert_eq!(names, ["quick", "default", "attic", "broken", "couch"]);
    // The default profile as a daemon makes it: a preset with its pads
    // still to choose, which isn't wrong and can't start.
    let default = row(&rows, "default");
    assert!(default.is_default && default.kept && !default.unfinished);
    assert_eq!(
        (default.word.as_str(), default.word_tone.as_str()),
        ("Not set up", "neutral")
    );
    assert_eq!(default.note, "Choose its pads to start it.");
    assert!(!default.can_start && default.problem.is_empty());
    assert_eq!(default.kind, "preset");

    let couch = row(&rows, "couch");
    assert_eq!(couch.kind, "preset");
    assert!(couch.kept && !couch.unfinished && couch.setup_index < 0 && !couch.is_default);
    assert_eq!(
        keys(couch),
        [
            "assist",
            "assist-gyro",
            "hide",
            "identity",
            "microphone",
            "mode",
            "primary",
            "rumble",
            "speaker"
        ],
        "a preset of two pads has no pad count"
    );
    let preset = field(couch, "mode");
    assert_eq!(
        (preset.kind.as_str(), preset.value_label.as_str()),
        ("choice", "Priority")
    );
    assert_eq!(preset.options.row_count(), 6);
    // A pad named by its bare address is the pad of that address; the
    // dropdown lists connected pads first, absent ones marked.
    let primary = field(couch, "primary");
    assert_eq!(primary.value_label, "DualSense · 4e:14");
    assert!(!primary.read_only);
    let options: Vec<String> = primary
        .options
        .iter()
        .map(|option| option.to_string())
        .collect();
    assert_eq!(
        options,
        [
            "DualSense · 4e:14",
            "Wireless Controller · 5e:da",
            "Xbox pad · FFB17 (not connected)"
        ]
    );
    // Any pad of a model is said as that, and another can be picked.
    let assist = field(couch, "assist");
    assert!(!assist.read_only);
    assert_eq!(assist.value, "model:054c:09cc");
    assert_eq!(assist.value_label, "Any pad of model 054c:09cc");
    assert_eq!(assist.options.row_count(), 3);
    // So can one in place of a pad the daemon doesn't know, as one
    // that was forgotten.
    let mut gone = known();
    gone.pads
        .retain(|pad| pad.id != "address:0a:1b:2c:3d:4e:14");
    let rows_gone = profiles::rows(&gone, &BTreeMap::new());
    let primary = field(row(&rows_gone, "couch"), "primary");
    assert!(!primary.read_only);
    assert_eq!(primary.value_label, "4e:14 (not known)");
    assert_eq!(primary.status_word, "Not known");
    // What the profile leaves out stands at its default.
    assert_eq!(field(couch, "rumble").value_label, "On");
    // Whether it is managed is the row's own, not a field of the form.
    assert!(!couch.managed);

    // Each field says which card it is shown in, and a pad's field how
    // the pad chosen is: its connection, and its id for the pencil.
    let card = |key: &str| field(couch, key).group.to_string();
    assert_eq!(
        [
            card("mode"),
            card("primary"),
            card("identity"),
            card("hide")
        ],
        ["preset", "inputs", "outputs", "preset"]
    );
    let primary = field(couch, "primary");
    assert_eq!(primary.pad, "address:0a:1b:2c:3d:4e:14");
    assert_eq!(
        (primary.status_word.as_str(), primary.status_tone.as_str()),
        ("Connected", "success")
    );
    // A pad the profile that runs has is that profile's, to any other.
    let mut taken = known();
    taken.pads[2].setup = Some("quick".to_string());
    let taken = profiles::rows(&taken, &BTreeMap::new());
    let elsewhere = field(row(&taken, "couch"), "primary");
    assert_eq!(
        (
            elsewhere.status_word.as_str(),
            elsewhere.status_tone.as_str()
        ),
        ("quick", "warn")
    );
    assert_eq!(
        field(row(&taken, "quick"), "primary").status_word,
        "Connected"
    );
    // The assist of the profile that runs is connected too.
    assert_eq!(
        field(row(&rows, "quick"), "assist").status_word,
        "Connected"
    );
    // Any pad of a model the daemon knows none of.
    let assist = field(couch, "assist");
    assert_eq!(
        (assist.pad.as_str(), assist.status_word.as_str()),
        ("", "Not known")
    );

    // Its virtual pad, and where it is while it runs.
    let outputs: Vec<String> = row(&rows, "quick")
        .outputs
        .iter()
        .map(|output| format!("{} {} {}", output.name, output.identity, output.node))
        .collect();
    assert_eq!(outputs, ["Virtual Generic event31"]);
    // It exists while its profile runs, and its row opens it in Pads;
    // the first virtual pad's row carries the identity.
    let made = row(&rows, "quick").outputs.row_data(0).unwrap();
    assert_eq!(
        (made.word.as_str(), made.pad.as_str()),
        ("Connected", "virtual:quick/virtual")
    );
    let idle = couch.outputs.row_data(0).unwrap();
    assert_eq!(
        (idle.word.as_str(), idle.pad.as_str()),
        ("Disconnected", "")
    );
    assert_eq!(couch.identity_field.key, "identity");
    assert_eq!(couch.output_fields.row_count(), 0);

    // How each is, in a word, for the list and the chip.
    let said = |name: &str| {
        let row = row(&rows, name);
        format!("{} {}", row.word, row.word_tone)
    };
    assert_eq!(said("quick"), "Running success");
    assert_eq!(said("broken"), "Wrong danger");
    assert_eq!(said("couch"), "Waiting neutral");
    assert!(row(&rows, "couch").can_start && !row(&rows, "broken").can_start);
    assert_eq!(row(&rows, "couch").shape, "merge");
    // A field that has a default says whether it stands at it.
    assert!(field(couch, "rumble").at_default);
    let identity = field(couch, "identity");
    assert!(!identity.at_default);
    assert_eq!(identity.default_value, "generic");
    assert_eq!(field(couch, "primary").default_value, "");

    let quick = row(&rows, "quick");
    assert_eq!(quick.setup_index, 0);
    assert_eq!(row(&rows, "couch").setup_index, -1);
    assert_eq!(quick.note, "Games see the generic pad at event31.");
    // The pads it names, as its setup has them, for the header's links.
    let uses: Vec<String> = quick
        .uses
        .iter()
        .map(|used| format!("{} {} {}", used.part, used.name, used.pad))
        .collect();
    assert_eq!(
        uses,
        [
            "Assist Wireless Controller address:1a:2b:3c:4d:5e:da",
            "Primary DualSense address:0a:1b:2c:3d:4e:14"
        ]
    );
    // Any pad of a model the daemon knows none of goes by what the
    // profile calls it, and links nowhere.
    let couch_uses: Vec<String> = row(&rows, "couch")
        .uses
        .iter()
        .map(|used| format!("{} {} [{}]", used.part, used.name, used.pad))
        .collect();
    assert_eq!(
        couch_uses,
        [
            "Assist model:054c:09cc []",
            "Primary DualSense [address:0a:1b:2c:3d:4e:14]"
        ]
    );
    let attic = row(&rows, "attic");
    assert_eq!(attic.kind, "full");
    assert!(fields(attic).is_empty());
    // Written by hand: a shape for its tile and how it is, and nothing
    // of its text.
    assert_eq!(attic.shape, "merge", "it names more than one pad");
    assert_eq!(attic.word, "Waiting");
    assert_eq!(attic.mode_label, "Custom");
    // What it names is listed, each pad with its connection.
    assert_eq!(attic.uses.row_count(), 3);
    assert!(attic.uses.iter().all(|used| !used.word.is_empty()));
    assert_eq!(attic.outputs.row_count(), 2);

    let broken = row(&rows, "broken");
    assert_eq!(broken.problem, "mode: no such preset");
}

/// A pad a profile names with its address or its numbers in capitals is
/// the pad the daemon reads that as, so its field says that pad: its
/// label in the dropdown, its id for the pencil, and its connection.
#[test]
fn a_pad_named_in_capitals_is_the_pad_the_daemon_reads_it_as() {
    let mut known = known();
    known.profiles.push(profile(
        "loud",
        "mode = \"priority\"\nprimary = \"0A:1B:2C:3D:4E:14\"\nassist = \"serial:045E:02DD:7EED821FFB17\"\n",
    ));
    let rows = profiles::rows(&known, &BTreeMap::new());
    let loud = row(&rows, "loud");
    let primary = field(loud, "primary");
    assert_eq!(primary.value, "0A:1B:2C:3D:4E:14", "as it is written");
    assert_eq!(primary.value_label, "DualSense · 4e:14");
    assert_eq!(
        (primary.pad.as_str(), primary.status_word.as_str()),
        ("address:0a:1b:2c:3d:4e:14", "Connected")
    );
    let assist = field(loud, "assist");
    assert_eq!(assist.value_label, "Xbox pad · FFB17 (not connected)");
    assert_eq!(
        (assist.pad.as_str(), assist.status_word.as_str()),
        ("serial:045e:02dd:7EED821FFB17", "Disconnected")
    );
}

#[test]
fn what_the_window_holds_shows_as_unfinished_until_it_is_a_profile() {
    let fields = form::fields();
    // A new profile: a preset chosen, no pads.
    let mut held = BTreeMap::new();
    let mut new = Values::new();
    new.insert("mode".into(), "unicast".into());
    new.insert("outputs".into(), "3".into());
    held.insert("den".to_string(), new.clone());
    let rows = profiles::rows(&known(), &held);
    let den = row(&rows, "den");
    assert!(den.unfinished && !den.kept);
    assert_eq!(den.unfinished_why, "mode: this preset needs `pad`");
    assert_eq!(keys(den), ["hide", "identity", "mode", "outputs", "pad"]);
    let outputs = field(den, "outputs");
    assert_eq!((outputs.number, outputs.min, outputs.max), (3, 1, 8));
    assert_eq!(field(den, "pad").value_label, "");

    // With its pad picked it is a profile, and no longer unfinished.
    new.insert("pad".into(), "address:0a:1b:2c:3d:4e:14".into());
    held.insert("den".to_string(), new.clone());
    let rows = profiles::rows(&known(), &held);
    assert!(!row(&rows, "den").unfinished);
    assert!(ctrlassist_protocol::profile::Profile::check(&form::to_toml(&fields, &new)).is_ok());

    // A kept profile with a held change shows the change.
    let mut changed = form::from_toml(&fields, COUCH).unwrap();
    changed.insert("identity".into(), "dualsense".into());
    held.insert("couch".to_string(), changed);
    let rows = profiles::rows(&known(), &held);
    assert_eq!(
        field(row(&rows, "couch"), "identity").value_label,
        "DualSense"
    );
}

/// The window on the Profiles pane, with what `known` has: `quick`
/// running, a toggle, and `couch`, a preset that isn't.
pub(crate) fn app() -> AppWindow {
    i_slint_backend_testing::init_no_event_loop();
    profiles::forget_held();
    let app = AppWindow::new().expect("the window builds on the testing backend");
    let handles = nav::wire(&app);
    keys::bind_key_router(&app);
    profiles::bind_local(&app, &handles);
    app.set_daemon_available(true);
    app.set_active_pane(Pane::Profiles);
    // Tall enough for the whole form: what a scroll view clips isn't in
    // the tree the tests search.
    app.window()
        .set_size(slint::LogicalSize::new(1000.0, 1600.0));
    let known = known();
    let kept: Vec<String> = known
        .profiles
        .iter()
        .map(|profile| profile.name.clone())
        .collect();
    setups::show(&app, setups::rows(&known.setups, &kept));
    profiles::show(&app, known);
    app
}

/// A profile's name too long for the header at the window's least width
/// is one line cut short, as a pad's title is, and leaves the header's
/// buttons their room: it slides to show its end under the pointer.
#[test]
fn a_long_name_is_one_line_cut_short_in_the_header_at_the_least_width() {
    const LONG: &str = "abcdefghijklmnopqrstuvwxyz-01234";
    let app = app();
    let mut known_now = known();
    known_now.profiles.push(profile(LONG, COUCH));
    profiles::show(&app, known_now);
    app.window()
        .set_size(slint::LogicalSize::new(720.0, 1600.0));
    let shown = |app: &AppWindow, name: &str| {
        app.global::<Profiles>().invoke_select(name.into());
        settle();
        let shown = find_by_accessible_id(app, "profiles-name").expect("the header's name");
        assert_eq!(shown.accessible_label().unwrap_or_default(), name);
        (shown.size(), shown.absolute_position().x)
    };
    let (short, _) = shown(&app, "couch");
    let (long, left) = shown(&app, LONG);
    assert!(
        (long.height - short.height).abs() < 0.5,
        "one line: {} against {}",
        long.height,
        short.height
    );
    assert!(
        long.width >= short.width,
        "it has no less room than a short one"
    );
    // Short of the window's edge by the chips beside it.
    assert!(left + long.width < 720.0 - 60.0, "{left} + {}", long.width);

    // The header keeps to the window at its least width: its chips end
    // inside it, the buttons beside the mode end short of the chips, and
    // the mode has room left.
    let mode_width = |app: &AppWindow| {
        find_by_accessible_id(app, "profiles-mode")
            .expect("the header's mode")
            .size()
            .width
    };
    // Where the buttons start, for each profile shown.
    let mut starts = Vec::new();
    app.window().set_size(slint::LogicalSize::new(720.0, 480.0));
    for name in ["couch", LONG] {
        app.global::<Profiles>().invoke_select(name.into());
        settle();
        let edges = |id: &str| {
            let found = find_by_accessible_id(&app, id).unwrap_or_else(|| panic!("{id}"));
            let left = found.absolute_position().x;
            (left, left + found.size().width)
        };
        let (chip_left, chip_right) = edges("profiles-managed-chip");
        let (_, word_right) = edges("profiles-word");
        let (_, delete_right) = edges("profiles-delete");
        assert!(
            chip_right <= 720.0 && word_right <= 720.0,
            "{name}: {chip_right}, {word_right}"
        );
        assert!(
            delete_right <= chip_left,
            "{name}: {delete_right} against {chip_left}"
        );
        let mode = find_by_accessible_id(&app, "profiles-mode").unwrap();
        assert_eq!(
            mode.accessible_label().unwrap_or_default(),
            "Mode: Priority"
        );
        assert!(mode_width(&app) > 0.0, "{name}: the mode has no room");
        starts.push(edges("profiles-rename").0);
    }
    // One written by hand says Custom, a word of another length, and
    // the buttons are where they were: they keep to the row's far end.
    app.global::<Profiles>().invoke_select("attic".into());
    settle();
    let custom = find_by_accessible_id(&app, "profiles-mode").unwrap();
    assert_eq!(
        custom.accessible_label().unwrap_or_default(),
        "Mode: Custom"
    );
    let rename = find_by_accessible_id(&app, "profiles-rename").unwrap();
    starts.push(rename.absolute_position().x);
    assert!(
        starts.iter().all(|start| (start - starts[0]).abs() < 0.5),
        "{starts:?}"
    );
}

#[test]
fn a_new_profile_is_a_draft_that_is_named_checked_and_can_be_dropped() {
    let app = app();
    let pane = app.global::<Profiles>();
    assert_eq!(
        pane.invoke_name_problem("couch".into()),
        "A profile has that name already"
    );
    assert_eq!(
        pane.invoke_name_problem("Not A Name".into()),
        "Up to 32 lowercase letters, digits and hyphens"
    );
    assert_eq!(pane.invoke_name_problem("den".into()), "");

    pane.invoke_create("den".into());
    let rows: Vec<ProfileRow> = pane.get_rows().iter().collect();
    let den = row(&rows, "den");
    assert!(den.unfinished && !den.kept);
    assert_eq!(field(den, "mode").value, "priority");
    // It is selected, to be filled in; and its name is now taken.
    assert_eq!(
        pane.get_rows()
            .row_data(usize::try_from(pane.get_selected_index()).unwrap())
            .unwrap()
            .name,
        "den"
    );
    assert_eq!(
        pane.invoke_name_problem("den".into()),
        "A profile has that name already"
    );

    // What the daemon says next leaves it held: it isn't kept yet.
    profiles::show(&app, known());
    assert!(pane.get_rows().iter().any(|row| row.name == "den"));

    // Dropped, the row before it, the last now, is selected.
    pane.invoke_discard("den".into());
    let rows: Vec<ProfileRow> = pane.get_rows().iter().collect();
    assert!(!rows.iter().any(|row| row.name == "den"));
    assert_eq!(
        rows[usize::try_from(pane.get_selected_index()).unwrap()].name,
        "couch"
    );
}

/// A draft discarded while its first put is on its way is deleted after
/// it, on its lane, so the daemon doesn't keep it; one with nothing put
/// is only dropped, and the daemon is asked nothing.
#[test]
fn a_draft_discarded_while_it_is_being_saved_is_deleted_after_it() {
    let app = app();
    let (writer, mut asked) = profiles::Writer::detached();
    profiles::bind_edits(&app, &writer);
    let pane = app.global::<Profiles>();
    pane.invoke_create("den".into());
    pane.invoke_discard("den".into());
    assert!(asked.try_recv().is_err(), "nothing of it was put");

    pane.invoke_create("den".into());
    pane.invoke_set_field("den".into(), "rumble".into(), "assist".into());
    match asked.try_recv() {
        Ok(profiles::Op::Put(change)) => assert_eq!(change.name, "den"),
        other => unreachable!("a preset lacking only its pads is put, not {other:?}"),
    }
    pane.invoke_discard("den".into());
    match asked.try_recv() {
        Ok(profiles::Op::Delete(name)) => assert_eq!(name, "den"),
        other => unreachable!("the put is followed by its delete, not {other:?}"),
    }
    // The daemon keeps it, then deletes it: gone, not back as kept.
    let mut known_now = known();
    known_now.profiles.push(Profile {
        unset: vec!["primary".to_string(), "assist".to_string()],
        ..profile("den", "mode = \"priority\"\nrumble = \"assist\"\n")
    });
    profiles::show(&app, known_now);
    profiles::show(&app, known());
    assert!(!pane.get_rows().iter().any(|row| row.name == "den"));
}

#[test]
fn a_held_change_goes_once_the_kept_profile_says_the_same() {
    let app = app();
    let pane = app.global::<Profiles>();
    pane.invoke_create("den".into());
    assert!(
        pane.get_rows()
            .iter()
            .any(|row| row.name == "den" && row.unfinished)
    );
    // The daemon now keeps `den` as the window held it but for its
    // pads, which is another text: still held.
    let mut known_now = known();
    known_now.profiles.push(profile("den", COUCH));
    profiles::show(&app, known_now.clone());
    let rows: Vec<ProfileRow> = pane.get_rows().iter().collect();
    assert!(row(&rows, "den").unfinished && row(&rows, "den").kept);
    // Dropped, the form shows what is kept.
    pane.invoke_discard("den".into());
    let rows: Vec<ProfileRow> = pane.get_rows().iter().collect();
    assert!(!row(&rows, "den").unfinished);
    assert_eq!(field(row(&rows, "den"), "identity").value, "xbox");

    // Kept as the window holds it, a draft goes by itself: it is its
    // preset with each field at its default, which is how the preset's
    // bare text reads. The row is then the kept profile's, its pads
    // still to choose, and nothing of it is unfinished.
    pane.invoke_create("loft".into());
    let rows: Vec<ProfileRow> = pane.get_rows().iter().collect();
    assert!(row(&rows, "loft").unfinished && !row(&rows, "loft").kept);
    known_now.profiles.push(Profile {
        unset: vec!["primary".to_string(), "assist".to_string()],
        ..profile("loft", "mode = \"priority\"\n")
    });
    profiles::show(&app, known_now);
    let rows: Vec<ProfileRow> = pane.get_rows().iter().collect();
    assert!(row(&rows, "loft").kept && !row(&rows, "loft").unfinished);
}

/// Delete asks to delete the selected profile, as the detail's Delete
/// does, with focus on its row or in its detail, and only where Delete
/// could: for the default it does nothing. A dialog keeps it from the
/// pane behind.
#[test]
fn delete_asks_to_delete_the_selected_profile_where_delete_could() {
    use ctrlassist_gui::Nav;
    use slint::platform::Key;
    let app = app();
    let pane = app.global::<Profiles>();
    let nav = app.global::<Nav>();
    let deleted: Rc<RefCell<Vec<String>>> = Rc::default();
    let seen = deleted.clone();
    pane.on_delete(move |name| seen.borrow_mut().push(name.to_string()));
    // From the sidebar, Right lands on the selected row.
    let focus_row = |name: &str| {
        pane.invoke_select(name.into());
        settle();
        app.invoke_focus_active_sidebar_item();
        crate::support::press(&app, Key::RightArrow);
        assert_eq!(nav.get_focus_id(), format!("profiles-row-{name}"));
    };

    focus_row("default");
    crate::support::press(&app, Key::Delete);
    assert_eq!(
        nav.get_focus_id(),
        "profiles-row-default",
        "no dialog for the default profile"
    );

    // Another: the dialog, on Cancel, closing onto the row.
    focus_row("couch");
    crate::support::press(&app, Key::Delete);
    assert_eq!(nav.get_focus_id(), "dialog-cancel");
    crate::support::press(&app, Key::Escape);
    assert_eq!(nav.get_focus_id(), "profiles-row-couch");
    assert!(deleted.borrow().is_empty(), "nothing deleted unconfirmed");
    crate::support::press(&app, Key::Delete);
    activate_shown(&app, "dialog-confirm");
    assert_eq!(*deleted.borrow(), ["couch"]);

    // Picked with the mouse, which sends focus into the detail.
    find_by_accessible_id(&app, "profiles-row-couch")
        .expect("couch's row")
        .mock_single_click(slint::platform::PointerEventButton::Left);
    settle();
    assert!(
        !nav.get_focus_id().starts_with("profiles-row-"),
        "focus is in the detail: {}",
        nav.get_focus_id()
    );
    crate::support::press(&app, Key::Delete);
    assert_eq!(nav.get_focus_id(), "dialog-cancel");
    crate::support::press(&app, Key::Escape);

    // On the Rename dialog's buttons, Delete opens nothing behind it:
    // Escape closes the one dialog, onto its opener.
    activate_shown(&app, "profiles-rename");
    crate::support::press(&app, Key::Tab);
    assert!(nav.get_focus_id().starts_with("dialog-"));
    crate::support::press(&app, Key::Delete);
    crate::support::press(&app, Key::Escape);
    assert_eq!(nav.get_focus_id(), "profiles-rename");
    assert_eq!(*deleted.borrow(), ["couch"]);

    let selected = || {
        pane.get_rows()
            .row_data(usize::try_from(pane.get_selected_index()).unwrap())
            .unwrap()
            .name
    };
    // The daemon drops attic, amid the rows, while its row has focus:
    // the row that took its place is selected, and has focus, which Down
    // moves on from. Focus lost with attic's row would be found again by
    // that Down instead.
    focus_row("attic");
    let mut fewer = known();
    fewer.profiles.retain(|profile| profile.name != "attic");
    profiles::show(&app, fewer.clone());
    settle();
    crate::support::refocus();
    assert_eq!(selected(), "broken");
    assert_eq!(nav.get_focus_id(), "profiles-row-broken");
    crate::support::press(&app, Key::DownArrow);
    assert_eq!(nav.get_focus_id(), "profiles-row-couch");

    // Then couch, the last row: the row before it.
    fewer.profiles.retain(|profile| profile.name != "couch");
    profiles::show(&app, fewer);
    settle();
    crate::support::refocus();
    assert_eq!(selected(), "broken");
    assert_eq!(nav.get_focus_id(), "profiles-row-broken");
    crate::support::press(&app, Key::UpArrow);
    assert_eq!(nav.get_focus_id(), "profiles-row-default");

    // A draft, not kept yet: Delete asks to discard it, which the window
    // does itself, asking nothing of the daemon. Made as the "+" makes
    // one, from its dialog, with focus off the rows.
    app.invoke_focus_active_sidebar_item();
    pane.invoke_create("den".into());
    settle();
    focus_row("den");
    crate::support::press(&app, Key::Delete);
    assert_eq!(nav.get_focus_id(), "dialog-cancel");
    activate_shown(&app, "dialog-confirm");
    assert!(!pane.get_rows().iter().any(|row| row.name == "den"));
    assert_eq!(selected(), "broken");
    assert_eq!(*deleted.borrow(), ["couch"], "the daemon was asked nothing");
    crate::support::refocus();
    assert_eq!(nav.get_focus_id(), "profiles-row-broken");
}

/// A dialog of the pane's takes Delete while it is open, also once focus
/// was moved out from under it: the profile it asks about going from
/// elsewhere sends focus to the list behind it, and Delete there doesn't
/// turn the dialog to the profile focus is on, nor open another.
#[test]
fn an_open_dialog_keeps_delete_from_the_pane_behind_it() {
    use ctrlassist_gui::Nav;
    use slint::platform::Key;
    let app = app();
    let pane = app.global::<Profiles>();
    let nav = app.global::<Nav>();
    let deleted: Rc<RefCell<Vec<String>>> = Rc::default();
    let seen = deleted.clone();
    pane.on_delete(move |name| seen.borrow_mut().push(name.to_string()));
    pane.invoke_select("attic".into());
    settle();
    app.invoke_focus_active_sidebar_item();
    crate::support::press(&app, Key::RightArrow);
    crate::support::press(&app, Key::Delete);
    assert_eq!(nav.get_focus_id(), "dialog-cancel");
    let mut fewer = known();
    fewer.profiles.retain(|profile| profile.name != "attic");
    profiles::show(&app, fewer);
    settle();
    crate::support::refocus();
    crate::support::press(&app, Key::Delete);
    activate_shown(&app, "dialog-confirm");
    assert_eq!(*deleted.borrow(), ["attic"]);
}

/// Delete with no stop focused, after a click on the window's empty
/// background, asks nothing: the column the last stop reported isn't
/// where focus is.
#[test]
fn delete_after_a_click_on_the_background_asks_nothing() {
    use ctrlassist_gui::Nav;
    use slint::platform::{Key, PointerEventButton, WindowEvent};
    let app = app();
    let pane = app.global::<Profiles>();
    let nav = app.global::<Nav>();
    pane.invoke_select("couch".into());
    settle();
    app.invoke_focus_active_sidebar_item();
    crate::support::press(&app, Key::RightArrow);
    assert_eq!(nav.get_focus_id(), "profiles-row-couch");
    // The sidebar's corner, its padding: nothing there takes a click.
    let (position, button) = (
        slint::LogicalPosition::new(2.0, 2.0),
        PointerEventButton::Left,
    );
    let window = app.window();
    window.dispatch_event(WindowEvent::PointerPressed { position, button });
    window.dispatch_event(WindowEvent::PointerReleased { position, button });
    settle();
    crate::support::press(&app, Key::Delete);
    assert!(find_by_accessible_id(&app, "dialog-cancel").is_none());
    assert_eq!(nav.get_focus_id(), "profiles-row-couch");
}

/// Focus on the list's "+" stays there when the profile selected goes
/// from elsewhere: it was neither on that profile's row nor in its
/// detail, so nothing went from under it.
#[test]
fn focus_on_the_new_button_stays_when_the_selected_profile_goes() {
    use ctrlassist_gui::Nav;
    use slint::platform::Key;
    let app = app();
    let pane = app.global::<Profiles>();
    let nav = app.global::<Nav>();
    // Up from the first row, quick's.
    pane.invoke_select("quick".into());
    settle();
    app.invoke_focus_active_sidebar_item();
    crate::support::press(&app, Key::RightArrow);
    crate::support::press(&app, Key::UpArrow);
    assert_eq!(nav.get_focus_id(), "profiles-new");
    pane.invoke_select("couch".into());
    settle();
    let mut fewer = known();
    fewer.profiles.retain(|profile| profile.name != "couch");
    profiles::show(&app, fewer);
    settle();
    crate::support::refocus();
    assert_eq!(nav.get_focus_id(), "profiles-new");
}

#[test]
fn the_pane_s_buttons_go_by_what_a_profile_is_and_the_dialogs_name_and_confirm() {
    let app = app();
    let pane = app.global::<Profiles>();
    let asked: Rc<RefCell<Vec<String>>> = Rc::default();
    let log = |what: &'static str| {
        let asked = asked.clone();
        move |name: SharedString| asked.borrow_mut().push(format!("{what} {name}"))
    };
    pane.on_start(log("start"));
    pane.on_delete(log("delete"));
    let copied = asked.clone();
    pane.on_duplicate(move |from, to| copied.borrow_mut().push(format!("duplicate {from} {to}")));
    let set = asked.clone();
    pane.on_set_field(move |name, key, value| {
        set.borrow_mut().push(format!("set {name} {key} {value}"));
    });
    let enabled = |id: &str| {
        find_by_accessible_id(&app, id)
            .and_then(|control| control.accessible_enabled())
            .unwrap_or(false)
    };
    let select = |name: &str| {
        pane.invoke_select(name.into());
        settle();
    };

    // Running: its one button is Stop, which asks first; it can't be
    // renamed from under its setup; and what its setup has is here: an
    // update to take, its pads, who has control.
    let running = app.global::<Setups>();
    running.on_stop(log("stop"));
    running.on_ask_update(log("ask-update"));
    let handed = asked.clone();
    running.on_select(move |name, node, choice| {
        handed
            .borrow_mut()
            .push(format!("select {name} {node} {choice}"));
    });
    let opened = asked.clone();
    pane.on_open_pad(move |id| opened.borrow_mut().push(format!("pad {id}")));
    select("quick");
    assert!(find_by_accessible_id(&app, "profiles-start").is_none());
    assert!(enabled("profiles-stop"));
    assert!(!enabled("profiles-rename"));
    // Stop is done as pressed, with no dialog: Start undoes it.
    activate_shown(&app, "profiles-stop");
    assert!(find_by_accessible_id(&app, "dialog-confirm").is_none());
    activate_shown(&app, "profiles-update");
    activate_shown(&app, "profiles-pad-assist");
    activate_shown(&app, "profiles-pad-primary");
    assert!(find_by_accessible_id(&app, "profiles-select-mux").is_some());
    assert_eq!(
        *asked.borrow(),
        [
            "stop quick",
            "ask-update quick",
            "pad address:1a:2b:3c:4d:5e:da",
            "pad address:0a:1b:2c:3d:4e:14"
        ]
    );
    asked.borrow_mut().clear();
    // What the update costs is said before it is done.
    running.on_update(log("update"));
    running.set_pending_update_cost("restart".into());
    running.set_pending_update("quick".into());
    settle();
    activate_shown(&app, "dialog-confirm");
    assert_eq!(*asked.borrow(), ["update quick"]);
    assert_eq!(running.get_pending_update(), "");
    asked.borrow_mut().clear();

    // Something wrong with it: not startable, and it says what.
    select("broken");
    assert!(!enabled("profiles-start"));
    assert!(find_by_accessible_id(&app, "profiles-problem").is_some());

    // Written by hand: no form, and none of its text.
    select("attic");
    assert!(find_by_accessible_id(&app, "profiles-by-hand").is_some());
    assert!(find_by_accessible_id(&app, "profiles-field-mode").is_none());
    assert!(find_by_accessible_id(&app, "profiles-update").is_none());

    // The default profile keeps its name and is always kept; its row
    // carries its mark.
    select("default");
    assert!(!enabled("profiles-rename") && !enabled("profiles-delete"));
    assert!(!enabled("profiles-start"));
    assert!(enabled("profiles-duplicate"));
    let marked = find_by_accessible_id(&app, "profiles-row-default")
        .and_then(|row| row.accessible_label())
        .unwrap_or_default();
    assert_eq!(marked, "default, default profile");
    assert!(find_by_accessible_id(&app, "profiles-field-primary").is_some());

    select("couch");
    assert!(enabled("profiles-rename") && enabled("profiles-delete"));
    assert!(enabled("profiles-start"));
    activate_shown(&app, "profiles-start");
    assert_eq!(*asked.borrow(), ["start couch"]);
    assert!(find_by_accessible_id(&app, "profiles-field-mode").is_some());
    for id in [
        "profiles-help-status",
        "profiles-help-inputs",
        "profiles-help-outputs",
    ] {
        assert!(find_by_accessible_id(&app, id).is_some(), "{id}");
    }

    // Delete asks first.
    activate_shown(&app, "profiles-delete");
    assert_eq!(asked.borrow().len(), 1);
    activate_shown(&app, "dialog-confirm");
    assert_eq!(asked.borrow().last().unwrap(), "delete couch");

    // Duplicate offers a name that is free, and makes the copy.
    activate_shown(&app, "profiles-duplicate");
    activate_shown(&app, "dialog-confirm");
    assert_eq!(asked.borrow().last().unwrap(), "duplicate couch couch-copy");

    // The Managed switch, in the STATUS group, sets its field at once.
    activate_shown(&app, "profiles-managed");
    assert_eq!(asked.borrow().last().unwrap(), "set couch managed true");

    // A field that isn't at its default can be put back; one that is
    // has nothing to reset.
    let reset = asked.clone();
    pane.on_reset_field(move |name, key| reset.borrow_mut().push(format!("reset {name} {key}")));
    assert!(enabled("profiles-reset-hide"));
    assert!(!enabled("profiles-reset-rumble"));
    assert!(find_by_accessible_id(&app, "profiles-reset-primary").is_none());
    activate_shown(&app, "profiles-reset-hide");
    assert_eq!(asked.borrow().last().unwrap(), "reset couch hide");
    // The identity is the virtual pad's row's, which ends in the one
    // slot an input's row has: it has no reset.
    assert!(find_by_accessible_id(&app, "profiles-field-identity").is_some());
    assert!(find_by_accessible_id(&app, "profiles-reset-identity").is_none());
    // The header says the mode, not the pads.
    let mode = find_by_accessible_id(&app, "profiles-mode")
        .and_then(|text| text.accessible_label())
        .unwrap_or_default();
    assert_eq!(mode, "Mode: Priority");
}

/// A dropdown opens with its cursor on the current choice, the second
/// time as the first.
#[test]
fn a_dropdown_opens_on_its_current_choice_every_time() {
    use ctrlassist_gui::Select;
    use slint::platform::Key;
    let app = app();
    let mut known_now = known();
    known_now.profiles.push(profile(
        "den",
        "mode = \"priority\"\nprimary = \"address:0a:1b:2c:3d:4e:14\"\nassist = \"address:1a:2b:3c:4d:5e:da\"\nrumble = \"assist\"\n",
    ));
    profiles::show(&app, known_now);
    app.global::<Profiles>().invoke_select("den".into());
    settle();
    // By keys to the dropdown: the sidebar, the list, the detail, then
    // down the form.
    app.show().expect("the testing backend shows a window");
    app.invoke_focus_active_sidebar_item();
    settle();
    let nav = app.global::<ctrlassist_gui::Nav>();
    crate::support::press(&app, Key::RightArrow);
    crate::support::press(&app, Key::RightArrow);
    for _ in 0..12 {
        if nav.get_focus_id() == "profiles-field-rumble" {
            break;
        }
        crate::support::press(&app, Key::DownArrow);
    }
    assert_eq!(nav.get_focus_id(), "profiles-field-rumble");
    let select = app.global::<Select>();
    for time in ["first", "second"] {
        crate::support::press(&app, Key::Return);
        assert!(select.get_open(), "the {time} time");
        assert_eq!(select.get_highlight(), 2, "the {time} time");
        crate::support::press(&app, Key::Escape);
        assert!(!select.get_open());
    }
}

/// A step through the history closes a dropdown's open list. The
/// mouse's Back button steps it whatever has the keys, and the page
/// left takes the dropdown with it: the list would stay over the next
/// page, its picks going nowhere.
#[test]
fn a_step_through_the_history_closes_a_dropdown_s_open_list() {
    use ctrlassist_gui::Select;
    use slint::platform::Key;
    let app = app();
    // Somewhere to go back to.
    app.invoke_navigate(Pane::Settings);
    app.invoke_navigate(Pane::Profiles);
    settle();
    app.global::<Profiles>().invoke_select("couch".into());
    settle();
    focus_by_keys(&app, "profiles-field-primary");
    crate::support::press(&app, Key::Return);
    let select = app.global::<Select>();
    assert!(select.get_open());
    app.invoke_nav_back();
    settle();
    assert_eq!(app.get_active_pane(), Pane::Settings);
    assert!(!select.get_open());
}

/// What an update costs is answered a while after it is asked. An
/// answer that comes with the Profiles pane left, or a dialog the pane
/// was left with, isn't shown when the pane is next made: the ask is
/// dropped, to be made again.
#[test]
fn an_update_asked_before_the_pane_was_left_is_not_shown_on_the_way_back() {
    let app = app();
    app.show().expect("the testing backend shows a window");
    settle();
    assert!(find_by_accessible_id(&app, "profiles-new").is_some());
    app.invoke_navigate(Pane::Settings);
    settle();
    assert!(find_by_accessible_id(&app, "profiles-new").is_none());
    let running = app.global::<Setups>();
    running.set_pending_update_cost("restart".into());
    running.set_pending_update("quick".into());
    app.invoke_navigate(Pane::Profiles);
    settle();
    assert!(find_by_accessible_id(&app, "profiles-new").is_some());
    assert!(find_by_accessible_id(&app, "dialog-confirm").is_none());
    assert_eq!(running.get_pending_update(), "");
}

/// A profile's pad and a pad's profile are a click apart, and back
/// returns to each in turn: what the Setups pane's links did, between
/// the two panes that are left.
#[test]
fn a_profile_s_pad_and_a_pad_s_profile_are_a_click_apart_and_back_returns() {
    use ctrlassist_gui::{Pads, pads};
    use slint::platform::Key;

    use crate::support::press_with_alt;

    i_slint_backend_testing::init_no_event_loop();
    profiles::forget_held();
    let app = AppWindow::new().expect("the window builds on the testing backend");
    let handles = nav::wire(&app);
    keys::bind_key_router(&app);
    profiles::bind_local(&app, &handles);
    pads::bind_links(&app, &handles);
    app.set_daemon_available(true);
    app.window()
        .set_size(slint::LogicalSize::new(1000.0, 1600.0));
    let known = known();
    let kept: Vec<String> = known
        .profiles
        .iter()
        .map(|profile| profile.name.clone())
        .collect();
    setups::show(&app, setups::rows(&known.setups, &kept));
    pads::show(
        &app,
        pads::rows(&known.pads, &known.setups, &known.profiles, &[]),
    );
    profiles::show(&app, known);
    let pads_pane = app.global::<Pads>();
    let profiles_pane = app.global::<Profiles>();
    let pad_shown = || {
        pads_pane
            .get_rows()
            .row_data(usize::try_from(pads_pane.get_selected_index()).unwrap())
            .unwrap()
            .name
    };
    let profile_shown = || {
        profiles_pane
            .get_rows()
            .row_data(usize::try_from(profiles_pane.get_selected_index()).unwrap())
            .unwrap()
            .name
    };

    // From the DualSense's detail to the profile running with it.
    pads_pane.set_selected_index(0);
    settle();
    assert_eq!(pad_shown(), "DualSense");
    activate_shown(&app, "pads-profile-quick");
    assert_eq!(app.get_active_pane(), Pane::Profiles);
    assert_eq!(profile_shown(), "quick");

    // From that profile's header to its assist.
    activate_shown(&app, "profiles-pad-assist");
    assert_eq!(app.get_active_pane(), Pane::Pads);
    assert_eq!(pad_shown(), "Wireless Controller");

    // Back, to the profile; back again, to the pad first looked at.
    press_with_alt(&app, Key::LeftArrow);
    assert_eq!(app.get_active_pane(), Pane::Profiles);
    assert_eq!(profile_shown(), "quick");
    // Focus is put back where it was on that page a tick later; a key
    // before then would find nothing focused.
    for _ in 0..4 {
        settle();
    }
    press_with_alt(&app, Key::LeftArrow);
    assert_eq!(app.get_active_pane(), Pane::Pads);
    assert_eq!(pad_shown(), "DualSense");
}

/// The cases the tray's picks and the window's both meet, kept with the
/// tray's.
const SWAP_CASES: &str = include_str!("../../../ctrlassist-protocol/src/swap_cases.txt");

/// Each case of the tray's `swap_cases.txt`, run through the window's
/// own rule for what a pick moves.
#[test]
fn a_pick_moves_the_other_parts_as_the_shared_cases_say() {
    let mut ran = 0;
    for case in SWAP_CASES.split("\ncase: ").skip(1) {
        let mut lines = case.lines();
        let title = lines.next().unwrap_or_default();
        let mut given = BTreeMap::new();
        for line in lines {
            if let Some((key, rest)) = line.split_once(": ") {
                given.insert(key, rest);
            }
        }
        let pads: Vec<Pad> = given["pads"]
            .split(' ')
            .map(|entry| {
                let (id, rest) = entry.split_once('=').unwrap();
                let (rest, setup) = rest
                    .split_once('@')
                    .map_or((rest, None), |(rest, setup)| (rest, Some(setup)));
                let connected = !rest.ends_with('~');
                let (vendor, product) = rest.trim_end_matches('~').split_once(':').unwrap();
                Pad {
                    vendor: u16::from_str_radix(vendor, 16).unwrap(),
                    product: u16::from_str_radix(product, 16).unwrap(),
                    setup: setup.map(str::to_string),
                    ..pad(id, id, connected)
                }
            })
            .collect();
        let pairs = |line: &str| -> Vec<(String, String)> {
            line.split(' ')
                .filter(|pair| !pair.is_empty())
                .map(|pair| {
                    let (key, value) = pair.split_once('=').unwrap();
                    (key.to_string(), value.to_string())
                })
                .collect()
        };
        let mut toml = "mode = \"toggle\"\n".to_string();
        for (key, value) in pairs(given["before"]) {
            toml.push_str(&format!("{key} = \"{value}\"\n"));
        }
        let setups = given
            .get("running")
            .map(|running| Setup {
                name: "couch".to_string(),
                start: 1,
                phase: Phase::Running,
                reason: None,
                sources: pairs(running)
                    .into_iter()
                    .map(|(name, pad)| SetupSource {
                        name,
                        pad: Some(pad),
                        present: true,
                        no_card: false,
                    })
                    .collect(),
                sinks: Vec::new(),
                nodes: Vec::new(),
                stale: false,
            })
            .into_iter()
            .collect();
        let known = Known {
            profiles: vec![profile("couch", &toml)],
            setups,
            pads,
            fields: form::fields(),
            audio: None,
            hiding: None,
        };
        let mut values = form::from_toml(&known.fields, &toml).unwrap();
        let (key, value) = pairs(given["pick"]).remove(0);
        profiles::change_places(&known, "couch", &mut values, &key, &value);
        values.insert(key, value);
        for (key, value) in pairs(given["after"]) {
            let held = values.get(&key).map_or("-", String::as_str);
            assert_eq!(held, value, "{title}: {key}");
        }
        ran += 1;
    }
    assert_eq!(ran, 12, "every case was read");
}

/// Picking the pad another part has makes the two change places, so two
/// pads can change parts without the profile ever naming one twice.
#[test]
fn picking_the_other_part_s_pad_changes_the_two_places() {
    let known = known();
    let two = "mode = \"toggle\"\nprimary = \"address:0a:1b:2c:3d:4e:14\"\nassist = \"address:1a:2b:3c:4d:5e:da\"\n";
    let mut values = form::from_toml(&known.fields, two).unwrap();
    let (primary, assist) = (values["primary"].clone(), values["assist"].clone());
    profiles::change_places(&known, "den", &mut values, "primary", &assist);
    assert_eq!(values["assist"], primary);
    // Nothing changes places for a pad no other part has, a pad that
    // isn't known, or a field that isn't a pad.
    let before = values.clone();
    profiles::change_places(
        &known,
        "den",
        &mut values,
        "primary",
        "serial:045e:02dd:7EED821FFB17",
    );
    profiles::change_places(
        &known,
        "den",
        &mut values,
        "primary",
        "address:00:00:00:00:00:00",
    );
    profiles::change_places(&known, "den", &mut values, "identity", "xbox");
    assert_eq!(values, before);
    // A part with no pad yet takes the other's, which is left to choose.
    let mut one = form::from_toml(
        &known.fields,
        "mode = \"priority\"\nassist = \"address:0a:1b:2c:3d:4e:14\"\n",
    )
    .unwrap();
    profiles::change_places(
        &known,
        "den",
        &mut one,
        "primary",
        "address:0a:1b:2c:3d:4e:14",
    );
    assert!(!one.contains_key("assist"));
}

/// By keys from the sidebar to the control of that id in the form of
/// the profile selected; the window shown, as keys need.
pub(crate) fn focus_by_keys(app: &AppWindow, id: &str) {
    use slint::platform::Key;
    app.show().expect("the testing backend shows a window");
    app.invoke_focus_active_sidebar_item();
    settle();
    let nav = app.global::<ctrlassist_gui::Nav>();
    crate::support::press(app, Key::RightArrow);
    crate::support::press(app, Key::RightArrow);
    for _ in 0..16 {
        if nav.get_focus_id() == id {
            break;
        }
        crate::support::press(app, Key::DownArrow);
    }
    assert_eq!(nav.get_focus_id(), id);
}

/// Whatever the window is asked to set, as `name key value`.
fn record_set_field(app: &AppWindow) -> Rc<RefCell<Vec<String>>> {
    let asked: Rc<RefCell<Vec<String>>> = Rc::default();
    let set = asked.clone();
    app.global::<Profiles>()
        .on_set_field(move |name, key, value| {
            set.borrow_mut().push(format!("{name} {key} {value}"));
        });
    asked
}

/// The Identity dropdown sits in the first virtual pad's row. A change
/// the daemon reports while it is open, or after a pick, keeps that row
/// and so the dropdown: the list stays its own, a pick from it lands,
/// and the keys go on from it.
#[test]
fn a_dropdown_in_a_virtual_pad_s_row_lives_through_a_daemon_change() {
    use ctrlassist_gui::Select;
    use slint::platform::Key;
    let app = app();
    let asked = record_set_field(&app);
    app.global::<Profiles>().invoke_select("couch".into());
    settle();
    let outputs = |app: &AppWindow| {
        let rows: Vec<ProfileRow> = app.global::<Profiles>().get_rows().iter().collect();
        row(&rows, "couch").outputs.clone()
    };
    let before = outputs(&app);
    focus_by_keys(&app, "profiles-field-identity");
    crate::support::press(&app, Key::Return);
    let select = app.global::<Select>();
    assert!(select.get_open());
    // A pad connects, or anything else the daemon says.
    profiles::show(&app, known());
    settle();
    assert!(before == outputs(&app), "the rows are the same ones");
    crate::support::press(&app, Key::DownArrow);
    crate::support::press(&app, Key::Return);
    assert!(!select.get_open());
    assert_eq!(*asked.borrow(), ["couch identity dualsense"]);
    // Again after the pick: focus is still on the dropdown.
    profiles::show(&app, known());
    settle();
    crate::support::press(&app, Key::Return);
    assert!(select.get_open(), "the dropdown kept focus");
    crate::support::press(&app, Key::Escape);
}

/// A dropdown made anew while its list is open, its card's rows made
/// again, still takes the pick: it is routed by the control's key, the
/// same for the one made in its place, not by the button that opened it.
#[test]
fn a_pick_lands_on_a_dropdown_made_anew_while_its_list_was_open() {
    use ctrlassist_gui::Select;
    use slint::platform::Key;
    let app = app();
    let asked = record_set_field(&app);
    app.global::<Profiles>().invoke_select("couch".into());
    settle();
    focus_by_keys(&app, "profiles-field-hide");
    let opener = find_by_accessible_id(&app, "profiles-field-hide").unwrap();
    crate::support::press(&app, Key::Return);
    let select = app.global::<Select>();
    assert!(select.get_open());
    // The profile is given another preset from elsewhere: the card has
    // other rows, and those it keeps are made anew with it.
    let mut now = known();
    let couch = now
        .profiles
        .iter_mut()
        .find(|profile| profile.name == "couch")
        .unwrap();
    couch.toml = COUCH.replace("priority", "toggle");
    profiles::show(&app, now);
    settle();
    assert!(!opener.is_valid(), "the dropdown is another one now");
    assert!(select.get_open());
    let values: Vec<String> = select
        .get_values()
        .iter()
        .map(|value| value.to_string())
        .collect();
    let at = values
        .iter()
        .position(|value| value == "none")
        .expect("another way to hide to pick");
    select.invoke_pick(i32::try_from(at).unwrap());
    settle();
    assert_eq!(*asked.borrow(), ["couch hide none"]);
}

/// A pad list puts connected pads first, so it may change order while
/// it is open; the pick is the pad that was picked, not the one now in
/// its place.
#[test]
fn a_pick_is_the_pad_shown_when_the_list_opened() {
    use ctrlassist_gui::Select;
    use slint::platform::Key;
    let app = app();
    let asked = record_set_field(&app);
    app.global::<Profiles>().invoke_select("couch".into());
    settle();
    focus_by_keys(&app, "profiles-field-primary");
    crate::support::press(&app, Key::Return);
    let select = app.global::<Select>();
    assert!(select.get_open());
    // The cursor to the Xbox pad, last as it isn't connected.
    crate::support::press(&app, Key::DownArrow);
    crate::support::press(&app, Key::DownArrow);
    assert_eq!(
        select.get_options().row_data(2).unwrap(),
        "Xbox pad · FFB17 (not connected)"
    );
    // It connects and the DualSense leaves: the two change places.
    let mut moved = known();
    moved.pads[0].connected = true;
    moved.pads[2].connected = false;
    profiles::show(&app, moved);
    settle();
    crate::support::press(&app, Key::Return);
    assert_eq!(
        *asked.borrow(),
        ["couch primary serial:045e:02dd:7EED821FFB17"]
    );
}

/// A pad named by its model is said by the pad of that model a start
/// would take: a free one before one another profile has.
#[test]
fn any_pad_of_a_model_is_said_by_the_one_a_start_would_take() {
    let mut known_now = known();
    let of_model = |id: &str, setup: Option<&str>| Pad {
        product: 0x09cc,
        setup: setup.map(str::to_string),
        ..pad(id, "Wireless Controller", true)
    };
    known_now
        .pads
        .push(of_model("address:aa:aa:aa:aa:aa:01", Some("quick")));
    known_now
        .pads
        .push(of_model("address:aa:aa:aa:aa:aa:02", None));
    let rows = profiles::rows(&known_now, &BTreeMap::new());
    let couch = row(&rows, "couch");
    let assist = field(couch, "assist");
    assert_eq!(
        (assist.status_word.as_str(), assist.status_tone.as_str()),
        ("Connected", "success")
    );
    let used = couch
        .uses
        .iter()
        .find(|used| used.part == "Assist")
        .unwrap();
    assert_eq!(used.pad, "address:aa:aa:aa:aa:aa:02");
}

/// Leaving a draft that isn't a profile yet asks first. It is discarded
/// as a profile is deleted, by the header's Delete, which asks only
/// that, though the selection moves off it too: not whether to leave it.
#[test]
fn leaving_an_unfinished_draft_asks_and_deleting_it_asks_only_that() {
    let app = app();
    let pane = app.global::<Profiles>();
    // The pane is made as the tree is first walked, as a window shown
    // makes it at once; what it follows starts from then.
    assert!(find_by_accessible_id(&app, "profiles-new").is_some());
    pane.invoke_create("den".into());
    settle();
    // A draft has a kept profile's buttons, and only Delete works; its
    // status card says what it lacks, with no button of its own.
    let enabled = |id: &str| {
        find_by_accessible_id(&app, id)
            .and_then(|control| control.accessible_enabled())
            .unwrap_or(false)
    };
    assert!(enabled("profiles-delete"));
    for id in ["profiles-rename", "profiles-duplicate", "profiles-reveal"] {
        assert!(
            find_by_accessible_id(&app, id).is_some() && !enabled(id),
            "{id}"
        );
    }
    assert!(find_by_accessible_id(&app, "profiles-discard").is_none());
    assert!(find_by_accessible_id(&app, "profiles-unfinished-why").is_some());
    pane.invoke_select("couch".into());
    settle();
    assert!(find_by_accessible_id(&app, "dialog-confirm").is_some());
    // Back to it, to finish it.
    activate_shown(&app, "dialog-cancel");
    let rows: Vec<ProfileRow> = pane.get_rows().iter().collect();
    assert_eq!(
        rows[usize::try_from(pane.get_selected_index()).unwrap()].name,
        "den"
    );
    activate_shown(&app, "profiles-delete");
    assert!(
        pane.get_rows().iter().any(|row| row.name == "den"),
        "nothing is discarded until confirmed"
    );
    activate_shown(&app, "dialog-confirm");
    assert!(find_by_accessible_id(&app, "dialog-confirm").is_none());
    let rows: Vec<ProfileRow> = pane.get_rows().iter().collect();
    assert!(!rows.iter().any(|row| row.name == "den"));
    assert_eq!(
        rows[usize::try_from(pane.get_selected_index()).unwrap()].name,
        "couch"
    );
}

/// A draft discarded from its detail, by the header's Delete or by the
/// Delete key, hands focus to the list on the row that took its place,
/// as a profile deleted under focus does: not to the control in that
/// row's detail that has the opener's place, which the dialog closing
/// onto its opener would find by the opener's id.
#[test]
fn a_draft_discarded_from_its_detail_lands_on_the_row_that_took_its_place() {
    use ctrlassist_gui::Nav;
    use slint::platform::Key;
    let app = app();
    let pane = app.global::<Profiles>();
    let nav = app.global::<Nav>();
    let selected = || {
        pane.get_rows()
            .row_data(usize::try_from(pane.get_selected_index()).unwrap())
            .unwrap()
            .name
    };
    // Picked with the mouse, which sends focus into the detail.
    let into_detail = |name: &str| {
        pane.invoke_create(name.into());
        settle();
        find_by_accessible_id(&app, &format!("profiles-row-{name}"))
            .expect("the draft's row")
            .mock_single_click(slint::platform::PointerEventButton::Left);
        settle();
        assert_eq!(selected(), name);
        assert!(
            !nav.get_focus_id().starts_with("profiles-row-"),
            "focus is in the detail: {}",
            nav.get_focus_id()
        );
    };
    let discard = || {
        assert_eq!(nav.get_focus_id(), "dialog-cancel");
        crate::support::press(&app, Key::RightArrow);
        assert_eq!(nav.get_focus_id(), "dialog-confirm");
        crate::support::press(&app, Key::Return);
        crate::support::refocus();
        assert!(!pane.get_rows().iter().any(|row| row.name == "den"));
        assert_eq!(selected(), "couch");
        assert_eq!(nav.get_focus_id(), "profiles-row-couch");
    };

    // The Delete key, from the stop the click landed on.
    into_detail("den");
    crate::support::press(&app, Key::Delete);
    discard();

    // The header's Delete, reached by keys: its row is the detail's
    // first, and the only stop there a draft can use.
    into_detail("den");
    for _ in 0..4 {
        if nav.get_focus_id() == "profiles-delete" {
            break;
        }
        crate::support::press(&app, Key::UpArrow);
    }
    assert_eq!(nav.get_focus_id(), "profiles-delete");
    crate::support::press(&app, Key::Return);
    discard();
}

/// Cancel goes back to a draft the keys stepped off: the row stepped
/// to opened the dialog, and focus put back on that row would select it
/// and ask again.
#[test]
fn cancelling_the_leave_goes_back_to_a_draft_the_keys_stepped_off() {
    use slint::platform::Key;
    let app = app();
    app.show().expect("the testing backend shows a window");
    let pane = app.global::<Profiles>();
    let nav = app.global::<ctrlassist_gui::Nav>();
    pane.invoke_create("den".into());
    settle();
    // Onto the draft's row, the one selected, and up off it.
    app.invoke_focus_active_sidebar_item();
    settle();
    crate::support::press(&app, Key::RightArrow);
    assert_eq!(nav.get_focus_id(), "profiles-row-den");
    crate::support::press(&app, Key::UpArrow);
    settle();
    assert!(find_by_accessible_id(&app, "dialog-confirm").is_some());
    crate::support::press(&app, Key::Escape);
    // Closing lands focus through a request and its fallback, each a
    // timer of its own.
    for _ in 0..4 {
        settle();
    }
    let rows: Vec<ProfileRow> = pane.get_rows().iter().collect();
    assert_eq!(
        rows[usize::try_from(pane.get_selected_index()).unwrap()].name,
        "den"
    );
    assert!(find_by_accessible_id(&app, "dialog-confirm").is_none());
    assert_eq!(nav.get_focus_id(), "profiles-row-den");
}

/// Managed follows the profile as the daemon keeps it, after a toggle
/// as before. Through the window's own path: a toggle is held and shown
/// at once, says it is on its way and asks for the change; what the
/// daemon then keeps is what it shows, and a change from elsewhere
/// reaches it.
#[test]
fn the_managed_switch_follows_the_profile_after_a_toggle() {
    let app = app();
    let (writer, mut asked) = profiles::Writer::detached();
    profiles::bind_edits(&app, &writer);
    app.global::<Profiles>().invoke_select("couch".into());
    settle();
    let checked = |app: &AppWindow| {
        find_by_accessible_id(app, "profiles-managed")
            .and_then(|switch| switch.accessible_checked())
            .unwrap_or_default()
    };
    let chip = |app: &AppWindow| {
        find_by_accessible_id(app, "profiles-managed-chip")
            .and_then(|chip| chip.accessible_label())
            .unwrap_or_default()
            .to_string()
    };
    let kept = |app: &AppWindow, managed: bool| {
        let mut known_now = known();
        let couch = known_now
            .profiles
            .iter_mut()
            .find(|profile| profile.name == "couch")
            .unwrap();
        couch.toml = format!("{COUCH}managed = {managed}\n");
        profiles::show(app, known_now);
        settle();
    };
    assert!(!checked(&app));
    let word = |app: &AppWindow| {
        let rows: Vec<ProfileRow> = app.global::<Profiles>().get_rows().iter().collect();
        row(&rows, "couch").word.to_string()
    };
    activate_shown(&app, "profiles-managed");
    let put = match asked.try_recv() {
        Ok(profiles::Op::Put(change)) => change,
        other => unreachable!("a toggle asks for the change, not {other:?}"),
    };
    assert_eq!(put.name, "couch");
    assert!(put.toml.contains("managed = true"), "{}", put.toml);
    // Held and shown at once, and said to be on its way.
    assert!(checked(&app));
    assert_eq!(word(&app), "Saving…");
    kept(&app, true);
    assert!(checked(&app));
    assert_eq!(chip(&app), "Managed");
    // Turned off from the tray, then on again from a file.
    kept(&app, false);
    assert!(!checked(&app));
    assert_eq!(chip(&app), "Unmanaged");
    kept(&app, true);
    assert!(checked(&app));
}

/// A switch the daemon serves, other than Managed, gets a control in
/// its card, as any field does.
#[test]
fn a_served_switch_has_a_control_of_its_own() {
    use ctrlassist::form::{Field, Kind};
    let app = app();
    let asked = record_set_field(&app);
    let mut known_now = known();
    known_now.fields.push(Field {
        key: "lights".to_string(),
        label: "Lights".to_string(),
        help: String::new(),
        kind: Kind::Switch,
        presets: Vec::new(),
        default: "false".to_string(),
        group: form::ARRANGEMENT.to_string(),
    });
    profiles::show(&app, known_now);
    app.global::<Profiles>().invoke_select("couch".into());
    settle();
    let switch = find_by_accessible_id(&app, "profiles-field-lights").expect("a control");
    assert_eq!(switch.accessible_checked(), Some(false));
    activate_shown(&app, "profiles-field-lights");
    assert_eq!(*asked.borrow(), ["couch lights true"]);
}

/// A running profile with a change to take up and another the window
/// still holds has Discard and, under it, Update…: Down goes from the
/// one to the other.
#[test]
fn down_from_discard_is_the_update_under_it() {
    use slint::platform::Key;
    let app = app();
    let (writer, _asked) = profiles::Writer::detached();
    profiles::bind_edits(&app, &writer);
    let pane = app.global::<Profiles>();
    pane.invoke_select("quick".into());
    settle();
    // Its setup is stale already; a preset that needs a pad it hasn't
    // been given is unfinished as well.
    pane.invoke_set_field("quick".into(), "mode".into(), "unicast".into());
    settle();
    focus_by_keys(&app, "profiles-discard");
    crate::support::press(&app, Key::DownArrow);
    assert_eq!(
        app.global::<ctrlassist_gui::Nav>().get_focus_id(),
        "profiles-update"
    );
}

/// Walking one profile's detail by keys scrolls that detail alone.
/// Every profile has a detail at the same place, one of them shown:
/// another's is at its top when it is next shown.
#[test]
fn walking_a_detail_by_keys_scrolls_no_other_profile_s() {
    let app = app();
    // Short enough that a detail scrolls.
    app.window()
        .set_size(slint::LogicalSize::new(1000.0, 480.0));
    let pane = app.global::<Profiles>();
    // Where the first card's "i" of the profile shown is, if it is in
    // view at all.
    let top_of = |name: &str| {
        pane.invoke_select(name.into());
        settle();
        find_by_accessible_id(&app, "profiles-help-status").map(|help| help.absolute_position().y)
    };
    let default_at = top_of("default");
    let couch_at = top_of("couch");
    assert!(default_at.is_some() && couch_at.is_some());
    focus_by_keys(&app, "profiles-help-preset");
    assert_ne!(
        top_of("couch"),
        couch_at,
        "the walk scrolled the detail it was in"
    );
    assert_eq!(top_of("default"), default_at);
}

/// A profile deleted while it runs leaves its setup running: the setup
/// keeps a row, with its pads and virtual pads as it has them, and its
/// Stop.
#[test]
fn a_running_profile_that_is_deleted_keeps_a_row_to_stop_it() {
    let mut known_now = known();
    known_now.profiles.retain(|profile| profile.name != "quick");
    let rows = profiles::rows(&known_now, &BTreeMap::new());
    let gone = row(&rows, "quick");
    assert_eq!(gone.kind, "gone");
    assert!(!gone.kept && !gone.unfinished && !gone.can_start);
    assert_eq!(
        (gone.word.as_str(), gone.word_tone.as_str()),
        ("Running", "success")
    );
    assert_eq!(gone.setup_index, 0);
    assert_eq!(gone.shape, "merge");
    let uses: Vec<String> = gone
        .uses
        .iter()
        .map(|used| format!("{} {} {}", used.part, used.name, used.word))
        .collect();
    assert_eq!(
        uses,
        [
            "Assist Wireless Controller Connected",
            "Primary DualSense Connected"
        ]
    );
    let made = gone.outputs.row_data(0).unwrap();
    assert_eq!(
        (made.name.as_str(), made.pad.as_str()),
        ("Virtual", "virtual:quick/virtual")
    );
    // A disguise gone the same way: with no profile left to name its
    // preset, one pad as one virtual pad still has that tile, and not
    // the one of a profile written by hand.
    let mut alone = known_now.clone();
    alone.setups[0].sources.truncate(1);
    alone.setups[0].nodes.clear();
    let rows = profiles::rows(&alone, &BTreeMap::new());
    assert_eq!(row(&rows, "quick").shape, "relay");

    let app = app();
    let stopped: Rc<RefCell<Vec<String>>> = Rc::default();
    let log = stopped.clone();
    app.global::<Setups>()
        .on_stop(move |name| log.borrow_mut().push(name.to_string()));
    let kept: Vec<String> = known_now
        .profiles
        .iter()
        .map(|profile| profile.name.clone())
        .collect();
    setups::show(&app, setups::rows(&known_now.setups, &kept));
    profiles::show(&app, known_now);
    app.global::<Profiles>().invoke_select("quick".into());
    settle();
    for id in ["profiles-gone", "profiles-stale"] {
        assert!(find_by_accessible_id(&app, id).is_some(), "{id}");
    }
    // Nothing to update to, delete, or say how it starts.
    for id in [
        "profiles-update",
        "profiles-delete",
        "profiles-managed",
        "profiles-managed-chip",
    ] {
        assert!(find_by_accessible_id(&app, id).is_none(), "{id}");
    }
    activate_shown(&app, "profiles-stop");
    assert_eq!(*stopped.borrow(), ["quick"]);
}

/// A running profile has a row in the sidebar, from every pane: what its
/// setup is in, on the rail between the last pane and Reload, and a way
/// to its profile.
#[test]
fn a_running_profile_s_row_in_the_sidebar_says_its_state_and_opens_it() {
    use ctrlassist_gui::Nav;
    use slint::platform::Key;

    use crate::support::{elapse, press};

    /// A name too long for the sidebar to show whole.
    const LONG: &str = "zz-a-profile-name-far-too-long";

    i_slint_backend_testing::init_no_event_loop();
    profiles::forget_held();
    let app = AppWindow::new().expect("the window builds on the testing backend");
    let handles = nav::wire(&app);
    keys::bind_key_router(&app);
    profiles::bind_local(&app, &handles);
    setups::bind_links(&app, &handles);
    app.set_daemon_available(true);
    app.show().expect("the testing backend shows a window");
    settle();

    // Nothing runs: no rows.
    assert!(find_by_accessible_id(&app, "sidebar-status-quick").is_none());

    let mut known = known();
    let held = Setup {
        name: "couch".to_string(),
        phase: Phase::Held,
        ..known.setups[0].clone()
    };
    known.setups.push(held);
    let long = Setup {
        name: LONG.to_string(),
        ..known.setups[0].clone()
    };
    known.setups.push(long);
    let kept: Vec<String> = known
        .profiles
        .iter()
        .map(|profile| profile.name.clone())
        .collect();
    setups::show(&app, setups::rows(&known.setups, &kept));
    profiles::show(&app, known);
    settle();
    let label = |name: &str| {
        find_by_accessible_id(&app, &format!("sidebar-status-{name}"))
            .and_then(|row| row.accessible_label())
            .map(|label| label.to_string())
    };
    assert_eq!(label("quick").as_deref(), Some("quick: running"));
    assert_eq!(
        label("couch").as_deref(),
        Some("couch: held, waiting for a pad")
    );

    // Down the rail from the last pane: each row in name order, then
    // Reload, and back up the same way.
    find_by_accessible_id(&app, "sidebar-about")
        .unwrap()
        .invoke_accessible_default_action();
    settle();
    app.invoke_focus_active_sidebar_item();
    settle();
    let focus = || app.global::<Nav>().get_focus_id().to_string();
    assert_eq!(focus(), "sidebar-about");
    let mut walked = Vec::new();
    for key in [
        Key::DownArrow,
        Key::DownArrow,
        Key::DownArrow,
        Key::DownArrow,
        Key::DownArrow,
        Key::UpArrow,
        Key::UpArrow,
        Key::UpArrow,
        Key::UpArrow,
    ] {
        press(&app, key);
        settle();
        walked.push(focus());
    }
    assert_eq!(
        walked,
        [
            "sidebar-status-couch",
            "sidebar-status-quick",
            &format!("sidebar-status-{LONG}"),
            "sidebar-reload",
            "sidebar-reload",
            &format!("sidebar-status-{LONG}"),
            "sidebar-status-quick",
            "sidebar-status-couch",
            "sidebar-about",
        ]
    );
    // The pane didn't follow focus onto a row.
    assert_eq!(app.get_active_pane(), Pane::About);

    // A name too long to show whole slides to its end while its row has
    // focus, once, and stays there; it is back, cut short, when the row
    // hasn't. One that fits never moves.
    let left_of = |name: &str| {
        i_slint_backend_testing::ElementHandle::find_by_accessible_label(&app, name)
            .filter(|text| text.size().width > 0.0)
            .map(|text| text.absolute_position().x)
            .fold(f32::INFINITY, f32::min)
    };
    let (still, fits) = (left_of(LONG), left_of("couch"));
    for _ in 0..3 {
        press(&app, Key::DownArrow);
        settle();
    }
    assert_eq!(focus(), format!("sidebar-status-{LONG}"));
    elapse(500);
    assert_eq!(left_of(LONG), still, "it waits before it sets off");
    elapse(1000);
    let going = left_of(LONG);
    assert!(going < still, "it slides toward its end");
    elapse(60_000);
    let there = left_of(LONG);
    assert!(there <= going);
    elapse(60_000);
    assert_eq!(left_of(LONG), there, "and stays there");
    for _ in 0..3 {
        press(&app, Key::UpArrow);
        settle();
    }
    assert_eq!(left_of(LONG), still, "it is back at once");
    assert_eq!(left_of("couch"), fits);

    // One that fits stays where it is with focus on its row, however
    // long; and Return on a row opens its profile.
    press(&app, Key::DownArrow);
    settle();
    assert_eq!(focus(), "sidebar-status-couch");
    elapse(60_000);
    assert_eq!(left_of("couch"), fits);
    press(&app, Key::Return);
    settle();
    assert_eq!(app.get_active_pane(), Pane::Profiles);
    let pane = app.global::<Profiles>();
    let shown = pane
        .get_rows()
        .row_data(usize::try_from(pane.get_selected_index()).unwrap())
        .unwrap()
        .name;
    assert_eq!(shown, "couch");

    // Back on the sidebar: Tab stops at one row of them, the one last
    // focused, on its way from the active item to Reload.
    find_by_accessible_id(&app, "sidebar-about")
        .unwrap()
        .invoke_accessible_default_action();
    settle();
    app.invoke_focus_active_sidebar_item();
    settle();
    let mut tabbed = Vec::new();
    for _ in 0..2 {
        press(&app, Key::Tab);
        settle();
        tabbed.push(focus());
    }
    assert_eq!(tabbed, ["sidebar-status-couch", "sidebar-reload"]);

    // The state in words comes to a row with focus, as to one under a
    // pointer, once focus has rested on it.
    press(&app, Key::UpArrow);
    settle();
    assert_eq!(focus(), format!("sidebar-status-{LONG}"));
    press(&app, Key::UpArrow);
    settle();
    assert_eq!(focus(), "sidebar-status-quick");
    let help = app.global::<ctrlassist_gui::Help>();
    assert!(!help.get_shown());
    elapse(800);
    assert!(help.get_shown());
    assert_eq!(help.get_text(), "quick: running");

    // Another profile starts while a row has focus, and the rows are
    // made again: the row of the same profile has focus still.
    let mut more = self::known().setups;
    more.push(Setup {
        name: "attic".to_string(),
        ..more[0].clone()
    });
    setups::show(&app, setups::rows(&more, &kept));
    for _ in 0..4 {
        settle();
    }
    assert_eq!(label("attic").as_deref(), Some("attic: running"));
    assert_eq!(focus(), "sidebar-status-quick");

    // A setup that failed and one still starting say so too, and the
    // rows go as their setups do.
    let state = |name: &str, phase: Phase| Setup {
        name: name.to_string(),
        phase,
        ..self::known().setups[0].clone()
    };
    setups::show(
        &app,
        setups::rows(
            &[state("den", Phase::Failed), state("nook", Phase::Starting)],
            &kept,
        ),
    );
    settle();
    assert_eq!(label("den").as_deref(), Some("den: failed"));
    assert_eq!(label("nook").as_deref(), Some("nook: starting"));
    assert_eq!(label("couch"), None, "its setup ended");
    setups::show(&app, Vec::new());
    settle();
    assert_eq!(label("den"), None);
    assert_eq!(label("nook"), None);
}

/// A running profile's row takes focus back when it is made again under
/// focus, and only then. One that stopped with focus on its row takes
/// none as it next runs, from wherever the keys have gone since.
#[test]
fn a_profile_that_stopped_under_focus_takes_none_as_it_runs_again() {
    use ctrlassist_gui::Nav;
    use slint::platform::Key;

    use crate::support::press;

    let app = app();
    app.show().expect("the testing backend shows a window");
    let kept: Vec<String> = known()
        .profiles
        .iter()
        .map(|profile| profile.name.clone())
        .collect();
    let quick = known().setups.remove(0);
    let attic = Setup {
        name: "attic".to_string(),
        ..quick.clone()
    };
    let both = [attic.clone(), quick];
    setups::show(&app, setups::rows(&both, &kept));
    settle();
    let focus = || app.global::<Nav>().get_focus_id().to_string();
    // Down the rail to its row, past the panes' items, each showing
    // its pane: About is the last.
    app.invoke_focus_active_sidebar_item();
    settle();
    for _ in 0..8 {
        if focus() == "sidebar-status-quick" {
            break;
        }
        press(&app, Key::DownArrow);
    }
    assert_eq!(focus(), "sidebar-status-quick");

    // It stops, and its row goes with focus on it; the keys go on from
    // the active pane's item.
    setups::show(&app, setups::rows(&[attic], &kept));
    for _ in 0..4 {
        settle();
    }
    assert!(find_by_accessible_id(&app, "sidebar-status-quick").is_none());
    app.invoke_focus_active_sidebar_item();
    settle();
    assert_eq!(focus(), "sidebar-about");

    // It runs again: its row is back, and focus is where it was.
    setups::show(&app, setups::rows(&both, &kept));
    for _ in 0..4 {
        settle();
    }
    assert!(find_by_accessible_id(&app, "sidebar-status-quick").is_some());
    assert_eq!(focus(), "sidebar-about");
}

/// A profile started from the tray while the window is in the background
/// makes the sidebar's rows again: the row that had focus has it once
/// the window is back, and the keys go on from it.
#[test]
fn a_running_profile_s_row_keeps_focus_through_rows_made_in_the_background() {
    use ctrlassist_gui::Nav;
    use slint::platform::{Key, WindowEvent};

    use crate::support::{press, refocus};

    let app = app();
    app.show().expect("the testing backend shows a window");
    let kept: Vec<String> = known()
        .profiles
        .iter()
        .map(|profile| profile.name.clone())
        .collect();
    let quick = known().setups.remove(0);
    setups::show(&app, setups::rows(std::slice::from_ref(&quick), &kept));
    settle();
    let focus = || app.global::<Nav>().get_focus_id().to_string();
    app.invoke_focus_active_sidebar_item();
    settle();
    for _ in 0..8 {
        if focus() == "sidebar-status-quick" {
            break;
        }
        press(&app, Key::DownArrow);
    }
    assert_eq!(focus(), "sidebar-status-quick");

    let window = app.window();
    window.dispatch_event(WindowEvent::WindowActiveChanged(false));
    settle();
    let attic = Setup {
        name: "attic".to_string(),
        ..quick.clone()
    };
    setups::show(&app, setups::rows(&[attic, quick], &kept));
    refocus();
    refocus();
    window.dispatch_event(WindowEvent::WindowActiveChanged(true));
    settle();
    // Up moves on from it, to attic's row above, at once.
    press(&app, Key::UpArrow);
    assert_eq!(focus(), "sidebar-status-attic");
}

/// A profile renamed from its detail by keys stays the one shown, under
/// its new name, as the daemon keeps that name and drops the old. The
/// detail that had focus goes with the old name, so the next key finds
/// nothing focused and lands in the detail of the new one, not on the
/// list.
#[test]
fn a_profile_renamed_by_keys_stays_shown_under_its_new_name() {
    use slint::platform::Key;
    let app = app();
    let (writer, mut asked) = profiles::Writer::detached();
    profiles::bind_edits(&app, &writer);
    app.global::<Profiles>().invoke_select("couch".into());
    settle();
    let nav = app.global::<ctrlassist_gui::Nav>();
    let shown = |app: &AppWindow| {
        find_by_accessible_id(app, "profiles-name")
            .and_then(|name| name.accessible_label())
            .unwrap_or_default()
            .to_string()
    };

    // Into the detail and up to the header's Rename, then a new name.
    app.show().expect("the testing backend shows a window");
    app.invoke_focus_active_sidebar_item();
    settle();
    crate::support::press(&app, Key::RightArrow);
    crate::support::press(&app, Key::RightArrow);
    crate::support::press(&app, Key::UpArrow);
    crate::support::press(&app, Key::UpArrow);
    assert_eq!(nav.get_focus_id(), "profiles-rename");
    crate::support::press(&app, Key::Return);
    for letter in ["d", "e", "n"] {
        crate::support::press_text(&app, letter.into());
    }
    activate_shown(&app, "dialog-confirm");
    assert!(
        matches!(asked.try_recv(), Ok(profiles::Op::Copy { from, to, rename: true, .. })
            if from == "couch" && to == "den")
    );
    assert_eq!(shown(&app), "couch", "until the new name is kept");

    // Kept under the new name, and then the old one gone.
    let mut now = known();
    now.profiles.push(profile("den", COUCH));
    profiles::show(&app, now.clone());
    settle();
    assert_eq!(shown(&app), "den");
    now.profiles.retain(|profile| profile.name != "couch");
    profiles::show(&app, now);
    settle();
    assert_eq!(shown(&app), "den");
    assert_eq!(nav.get_column(), 2, "the list didn't take the keys back");

    let seen = keys::key_seen(&app);
    crate::support::press(&app, Key::DownArrow);
    assert!(keys::recover_if_unhandled(&app, seen));
    for _ in 0..4 {
        settle();
    }
    assert_eq!(nav.get_focus_id(), "profiles-start");
    assert_eq!(shown(&app), "den");
}

/// A dropdown with more options than its list shows opens scrolled to
/// its current choice, and stays there under the pointer: a row hovered
/// takes the cursor, and the list doesn't move under it, so a click
/// lands on the row aimed at. A step by keys past the list's edge still
/// scrolls it.
#[test]
fn hovering_a_long_dropdown_list_moves_its_cursor_and_not_the_list() {
    use ctrlassist_gui::Select;
    use i_slint_backend_testing::ElementHandle;
    use slint::platform::{Key, WindowEvent};
    let app = app();
    let mut known_now = known();
    known_now.pads = (0..10)
        .map(|n| {
            pad(
                &format!("address:0a:1b:2c:3d:4e:{n:02x}"),
                &format!("Pad {n}"),
                true,
            )
        })
        .collect();
    known_now.profiles.push(profile(
        "den",
        "mode = \"priority\"\nprimary = \"address:0a:1b:2c:3d:4e:08\"\nassist = \"address:0a:1b:2c:3d:4e:09\"\n",
    ));
    profiles::show(&app, known_now);
    app.global::<Profiles>().invoke_select("den".into());
    settle();
    focus_by_keys(&app, "profiles-field-primary");
    crate::support::press(&app, Key::Return);
    let select = app.global::<Select>();
    assert_eq!(select.get_options().row_count(), 10);
    assert_eq!(select.get_highlight(), 8, "it opens on its ninth option");

    // Six rows show, the current choice the last of them: the fourth
    // option is the first in view, the third above the list's top edge.
    let list_top = ElementHandle::find_by_element_id(&app, "SelectOverlay::flyout")
        .next()
        .expect("Return opened the list")
        .absolute_position()
        .y;
    let row = |at: usize| {
        let label = select.get_options().row_data(at).unwrap();
        ElementHandle::find_by_accessible_label(&app, &label)
            .next()
            .expect("the list has a row for the option")
    };
    let opened_at = row(3).absolute_position().y;
    assert!(
        opened_at >= list_top && row(2).absolute_position().y < list_top,
        "the fourth option is the first in view"
    );

    let (at, size) = (row(3).absolute_position(), row(3).size());
    app.window().dispatch_event(WindowEvent::PointerMoved {
        position: slint::LogicalPosition::new(at.x + size.width / 2.0, at.y + size.height / 2.0),
    });
    settle();
    assert_eq!(select.get_highlight(), 3, "the row hovered has the cursor");
    assert_eq!(
        row(3).absolute_position().y,
        opened_at,
        "and is where it was"
    );

    // Up from the first row in view brings the one above it in.
    crate::support::press(&app, Key::UpArrow);
    assert_eq!(select.get_highlight(), 2);
    assert!(
        row(2).absolute_position().y >= list_top,
        "the keys scrolled the list to their cursor"
    );
    crate::support::press(&app, Key::Escape);
}

/// A dropdown's list is drawn over the window, outside its button, and
/// the button closes it. A button that goes away under its open list,
/// its profile deleted from elsewhere, takes the list with it: nothing
/// is left to pick for.
#[test]
fn a_dropdown_whose_profile_is_removed_closes_its_open_list() {
    use ctrlassist_gui::Select;
    use slint::platform::Key;
    let app = app();
    let asked = record_set_field(&app);
    app.global::<Profiles>().invoke_select("couch".into());
    settle();
    focus_by_keys(&app, "profiles-field-identity");
    crate::support::press(&app, Key::Return);
    let select = app.global::<Select>();
    assert!(select.get_open());

    let mut without = known();
    without.profiles.retain(|profile| profile.name != "couch");
    profiles::show(&app, without);
    for _ in 0..4 {
        settle();
    }
    assert!(!select.get_open(), "the list went with its dropdown");
    assert!(asked.borrow().is_empty());
}

/// The same when the daemon goes, and every profile with it.
#[test]
fn a_dropdown_closes_its_open_list_as_the_daemon_goes() {
    use ctrlassist_gui::Select;
    use slint::platform::Key;
    let app = app();
    let asked = record_set_field(&app);
    app.global::<Profiles>().invoke_select("couch".into());
    settle();
    focus_by_keys(&app, "profiles-field-identity");
    crate::support::press(&app, Key::Return);
    let select = app.global::<Select>();
    assert!(select.get_open());

    app.set_daemon_available(false);
    setups::show(&app, setups::rows(&[], &[]));
    profiles::show(&app, Known::default());
    for _ in 0..4 {
        settle();
    }
    assert_eq!(app.global::<Profiles>().get_rows().row_count(), 0);
    assert!(!select.get_open(), "the list went with its dropdown");
    assert!(asked.borrow().is_empty());
}

/// A number row whose key the profile's file doesn't have shows the
/// preset's own value. Typed at while only a ring, or entered with
/// Return and left with Return with nothing typed, it writes nothing:
/// the value shown isn't made the profile's own.
#[test]
fn an_untouched_number_field_writes_nothing() {
    use slint::platform::Key;
    let app = app();
    let (writer, mut asked) = profiles::Writer::detached();
    profiles::bind_edits(&app, &writer);
    let mut known_now = known();
    known_now.profiles.push(profile(
        "den",
        "mode = \"unicast\"\npad = \"address:0a:1b:2c:3d:4e:14\"\n",
    ));
    profiles::show(&app, known_now);
    app.global::<Profiles>().invoke_select("den".into());
    settle();
    let den = |app: &AppWindow| {
        let rows: Vec<ProfileRow> = app.global::<Profiles>().get_rows().iter().collect();
        let den = row(&rows, "den");
        (den.word.to_string(), fields(den))
    };
    let before = den(&app);
    focus_by_keys(&app, OUTPUTS);
    crate::support::press_text(&app, "3".into());
    crate::support::press(&app, Key::Return);
    crate::support::press(&app, Key::Return);
    assert!(
        asked.try_recv().is_err(),
        "nothing is asked of the daemon for a value nobody typed"
    );
    assert!(before == den(&app), "and the window holds no change");

    // Entered, a digit does write: the number typed, as the profile's
    // own.
    crate::support::press(&app, Key::Return);
    crate::support::press_text(&app, "3".into());
    crate::support::press(&app, Key::Return);
    match asked.try_recv() {
        Ok(profiles::Op::Put(change)) => {
            assert!(change.toml.contains("outputs = 3"), "{}", change.toml);
        }
        other => unreachable!("a typed number asks for the change, not {other:?}"),
    }
}

/// A wheel notch over a profile's unfocused number field scrolls the
/// detail and writes nothing: the field steps only while it has focus.
#[test]
fn a_wheel_notch_over_an_unfocused_number_field_scrolls_the_detail_and_writes_nothing() {
    let app = app();
    app.show().expect("the testing backend shows a window");
    let (writer, mut asked) = profiles::Writer::detached();
    profiles::bind_edits(&app, &writer);
    let numbers: Rc<RefCell<Vec<String>>> = Rc::default();
    let set = numbers.clone();
    app.global::<Profiles>()
        .on_set_number(move |name, key, number| {
            set.borrow_mut().push(format!("{name} {key} {number}"));
        });
    let mut known_now = known();
    known_now.profiles.push(profile(
        "den",
        "mode = \"unicast\"\npad = \"address:0a:1b:2c:3d:4e:14\"\noutputs = 3\n",
    ));
    profiles::show(&app, known_now);
    app.global::<Profiles>().invoke_select("den".into());
    // Short enough that the detail scrolls, with the Outputs row in view.
    app.window()
        .set_size(slint::LogicalSize::new(1000.0, 560.0));
    settle();
    let outputs =
        find_by_accessible_id(&app, "profiles-field-outputs").expect("the Outputs row is in view");
    let (before_y, before) = (outputs.absolute_position().y, outputs.accessible_value());
    assert_eq!(before.as_deref(), Some("3"));
    crate::support::wheel(&app, crate::support::middle(&outputs), -60.0);
    assert!(
        numbers.borrow().is_empty(),
        "no number was set: {:?}",
        numbers.borrow()
    );
    assert!(
        asked.try_recv().is_err(),
        "nothing is asked of the daemon for a wheel over an unfocused field"
    );
    let outputs = find_by_accessible_id(&app, "profiles-field-outputs")
        .expect("the Outputs row is still in view");
    assert_eq!(
        outputs.accessible_value(),
        before,
        "the field shows the value it had"
    );
    assert!(
        outputs.absolute_position().y < before_y,
        "the detail scrolled down under the pointer: the field stayed at {before_y}"
    );
}

/// The Outputs row's control, the profile form's number field.
const OUTPUTS: &str = "profiles-field-outputs";

/// The Profiles pane with `den` selected, a unicast preset of three
/// outputs, which isn't Outputs' default of two, so the row's reset is
/// lit. Its edits go to a writer that sends nothing; what they ask of
/// the daemon comes out of the receiver.
fn den() -> (AppWindow, UnboundedReceiver<profiles::Op>) {
    let app = app();
    let (writer, asked) = profiles::Writer::detached();
    profiles::bind_edits(&app, &writer);
    let mut known_now = known();
    known_now.profiles.push(profile(
        "den",
        "mode = \"unicast\"\npad = \"address:0a:1b:2c:3d:4e:14\"\noutputs = 3\n",
    ));
    profiles::show(&app, known_now);
    app.global::<Profiles>().invoke_select("den".into());
    settle();
    (app, asked)
}

/// The number of outputs in each change asked of the daemon since the
/// last call, in order.
fn outputs_asked(asked: &mut UnboundedReceiver<profiles::Op>) -> Vec<u32> {
    let mut outputs = Vec::new();
    while let Ok(op) = asked.try_recv() {
        let profiles::Op::Put(change) = op else {
            unreachable!("a number field asks for a change, not {op:?}");
        };
        let number = change
            .toml
            .lines()
            .find_map(|line| line.strip_prefix("outputs = "))
            .expect("the change has its outputs")
            .parse()
            .expect("outputs is a number");
        outputs.push(number);
    }
    outputs
}

/// What the number field shows.
fn outputs_shown(app: &AppWindow) -> Option<String> {
    find_by_accessible_id(app, OUTPUTS)
        .expect("the Outputs row is in view")
        .accessible_value()
        .map(|value| value.to_string())
}

/// A click and release with the left button at the middle height of the
/// number field, over its text, as a pointer clicks into it.
fn click_text(app: &AppWindow) {
    use slint::platform::{PointerEventButton, WindowEvent};
    let field = find_by_accessible_id(app, OUTPUTS).expect("the Outputs row is in view");
    let (at, size) = (field.absolute_position(), field.size());
    let position = slint::LogicalPosition::new(at.x + 20.0, at.y + size.height / 2.0);
    let button = PointerEventButton::Left;
    app.window()
        .dispatch_event(WindowEvent::PointerPressed { position, button });
    app.window()
        .dispatch_event(WindowEvent::PointerReleased { position, button });
    settle();
}

/// A click on the number field's stepper of that label, Increase or
/// Decrease.
fn click_stepper(app: &AppWindow, label: &str) {
    use i_slint_backend_testing::ElementHandle;
    use slint::platform::PointerEventButton;
    let label = label.to_string();
    find_by_accessible_id(app, OUTPUTS)
        .expect("the Outputs row is in view")
        .query_descendants()
        .match_predicate(move |e: &ElementHandle| {
            e.accessible_label().as_deref() == Some(label.as_str())
        })
        .find_first()
        .expect("the number field has the stepper")
        .mock_single_click(PointerEventButton::Left);
    settle();
}

/// A number field reached by keys is only a ring: typing goes nowhere,
/// the wheel passes on, the arrows navigate, Right to the row's reset
/// and Left back, then Left again to the list, and nothing is written.
#[test]
fn a_number_field_reached_by_keys_is_only_a_ring() {
    use ctrlassist_gui::Nav;
    use slint::platform::Key;
    let (app, mut asked) = den();
    let nav = app.global::<Nav>();
    focus_by_keys(&app, OUTPUTS);
    assert!(
        nav.get_value_idle(),
        "a field reached by keys isn't entered"
    );
    assert!(!nav.get_number_entered());
    crate::support::press_text(&app, "9".into());
    let at = crate::support::middle(&find_by_accessible_id(&app, OUTPUTS).expect("in view"));
    crate::support::wheel(&app, at, 60.0);
    crate::support::press(&app, Key::RightArrow);
    assert_eq!(
        nav.get_focus_id(),
        "profiles-reset-outputs",
        "Right walked the row"
    );
    crate::support::press(&app, Key::LeftArrow);
    assert_eq!(nav.get_focus_id(), OUTPUTS);
    crate::support::press(&app, Key::DownArrow);
    assert_eq!(nav.get_focus_id(), "profiles-field-identity");
    crate::support::press(&app, Key::UpArrow);
    assert_eq!(nav.get_focus_id(), OUTPUTS);
    crate::support::press(&app, Key::LeftArrow);
    assert_eq!(
        nav.get_focus_id(),
        "profiles-row-den",
        "Left went to the list"
    );
    assert_eq!(
        outputs_asked(&mut asked),
        [] as [u32; 0],
        "nothing was written"
    );
    assert_eq!(outputs_shown(&app).as_deref(), Some("3"));
}

/// The one change asked of the daemon since the last call, which a
/// reset of `key` makes: the profile without the key, its default.
fn reset_asked(asked: &mut UnboundedReceiver<profiles::Op>, key: &str) {
    match asked.try_recv() {
        Ok(profiles::Op::Put(change)) => {
            assert!(
                !change.toml.contains(&format!("{key} =")),
                "{}",
                change.toml
            );
        }
        other => unreachable!("a reset asks for the change, not {other:?}"),
    }
    assert!(asked.try_recv().is_err(), "the reset asked once");
}

/// Return on a number field's reset puts the default back and lands on
/// the field, ringed and not entered. From there the keys go as from the
/// field reached any other way: Return enters it rather than resetting
/// again, Right stays (the reset has nothing to do now), Down and Up
/// step the rows and Left goes to the list.
#[test]
fn a_reset_lands_on_its_number_field_as_a_ring() {
    use ctrlassist_gui::Nav;
    use slint::platform::Key;
    let (app, mut asked) = den();
    let nav = app.global::<Nav>();
    focus_by_keys(&app, OUTPUTS);
    crate::support::press(&app, Key::RightArrow);
    assert_eq!(nav.get_focus_id(), "profiles-reset-outputs");
    crate::support::press(&app, Key::Return);
    reset_asked(&mut asked, "outputs");
    assert_eq!(nav.get_focus_id(), OUTPUTS, "the reset landed on the field");
    assert!(crate::support::ring_shown(&app, OUTPUTS), "with its ring");
    assert!(nav.get_value_idle() && !nav.get_number_entered());
    assert_eq!(outputs_shown(&app).as_deref(), Some("2"));

    crate::support::press(&app, Key::Return);
    assert!(nav.get_number_entered(), "Return entered the field");
    crate::support::press(&app, Key::Escape);
    assert!(asked.try_recv().is_err(), "and asked nothing");
    crate::support::press(&app, Key::RightArrow);
    assert_eq!(nav.get_focus_id(), OUTPUTS, "Right had nowhere to go");
    crate::support::press(&app, Key::DownArrow);
    assert_eq!(nav.get_focus_id(), "profiles-field-identity");
    crate::support::press(&app, Key::UpArrow);
    assert_eq!(nav.get_focus_id(), OUTPUTS);
    crate::support::press(&app, Key::LeftArrow);
    assert_eq!(nav.get_focus_id(), "profiles-row-den");
}

/// In couch mode as on a desktop: the field a reset lands on is a ring,
/// and the on-screen keyboard has no editable field to rise for.
#[test]
fn in_couch_mode_a_reset_lands_on_its_number_field_as_a_ring() {
    use ctrlassist_gui::{Couch, Nav};
    use slint::platform::Key;
    let (app, mut asked) = den();
    app.global::<Couch>().set_active(true);
    let nav = app.global::<Nav>();
    focus_by_keys(&app, OUTPUTS);
    crate::support::press(&app, Key::RightArrow);
    crate::support::press(&app, Key::Return);
    reset_asked(&mut asked, "outputs");
    assert_eq!(nav.get_focus_id(), OUTPUTS);
    assert!(crate::support::ring_shown(&app, OUTPUTS));
    assert!(nav.get_value_idle() && !nav.get_number_entered());
}

/// Return on a dropdown's reset lands on the dropdown with its list
/// closed; Return there opens the list, as on any dropdown.
#[test]
fn a_reset_lands_on_its_dropdown_closed() {
    use ctrlassist_gui::{Nav, Select};
    use slint::platform::Key;
    const HIDE: &str = "profiles-field-hide";
    let app = app();
    let (writer, mut asked) = profiles::Writer::detached();
    profiles::bind_edits(&app, &writer);
    app.global::<Profiles>().invoke_select("couch".into());
    settle();
    let nav = app.global::<Nav>();
    focus_by_keys(&app, HIDE);
    crate::support::press(&app, Key::RightArrow);
    assert_eq!(nav.get_focus_id(), "profiles-reset-hide");
    crate::support::press(&app, Key::Return);
    reset_asked(&mut asked, "hide");
    assert_eq!(nav.get_focus_id(), HIDE);
    assert!(crate::support::ring_shown(&app, HIDE));
    let select = app.global::<Select>();
    assert!(!select.get_open(), "the list stayed closed");
    crate::support::press(&app, Key::Return);
    assert!(select.get_open(), "Return opened it");
    crate::support::press(&app, Key::Escape);
    assert!(asked.try_recv().is_err());
}

/// Return on a switch's reset lands on the switch, turned back to its
/// default.
#[test]
fn a_reset_lands_on_its_switch() {
    use ctrlassist::form::{Field, Kind};
    use ctrlassist_gui::Nav;
    use slint::platform::Key;
    const LIGHTS: &str = "profiles-field-lights";
    let app = app();
    let (writer, mut asked) = profiles::Writer::detached();
    profiles::bind_edits(&app, &writer);
    let mut known_now = known();
    known_now.fields.push(Field {
        key: "lights".to_string(),
        label: "Lights".to_string(),
        help: String::new(),
        kind: Kind::Switch,
        presets: Vec::new(),
        default: "false".to_string(),
        group: form::ARRANGEMENT.to_string(),
    });
    let couch = known_now
        .profiles
        .iter_mut()
        .find(|profile| profile.name == "couch")
        .expect("the fixture has couch");
    couch.toml = format!("{COUCH}lights = true\n");
    profiles::show(&app, known_now);
    app.global::<Profiles>().invoke_select("couch".into());
    settle();
    let nav = app.global::<Nav>();
    focus_by_keys(&app, LIGHTS);
    crate::support::press(&app, Key::RightArrow);
    assert_eq!(nav.get_focus_id(), "profiles-reset-lights");
    crate::support::press(&app, Key::Return);
    reset_asked(&mut asked, "lights");
    assert_eq!(nav.get_focus_id(), LIGHTS);
    assert!(crate::support::ring_shown(&app, LIGHTS));
    let switch = find_by_accessible_id(&app, LIGHTS).expect("the switch is in view");
    assert_eq!(switch.accessible_checked(), Some(false));
}

/// A click on a reset lands on the row's control too, with no ring,
/// the pointer's, and the number field not entered.
#[test]
fn a_click_on_a_reset_lands_on_the_row_s_control() {
    use ctrlassist_gui::Nav;
    use slint::platform::PointerEventButton;
    let (app, mut asked) = den();
    app.show().expect("the testing backend shows a window");
    let nav = app.global::<Nav>();
    find_by_accessible_id(&app, "profiles-reset-outputs")
        .expect("the reset is in view")
        .mock_single_click(PointerEventButton::Left);
    settle();
    reset_asked(&mut asked, "outputs");
    assert_eq!(nav.get_focus_id(), OUTPUTS);
    assert!(!nav.get_focus_visible() && !crate::support::ring_shown(&app, OUTPUTS));
    assert!(!nav.get_number_entered());
}

/// A field put back at its default by another way while its reset has
/// focus (here the daemon's copy of a change made elsewhere) moves
/// focus to the row's control as well, rather than leaving it on a
/// reset that does nothing now.
#[test]
fn a_reset_that_turns_off_under_focus_hands_it_to_the_row_s_control() {
    use ctrlassist_gui::Nav;
    use slint::platform::Key;
    let (app, mut asked) = den();
    let nav = app.global::<Nav>();
    focus_by_keys(&app, OUTPUTS);
    crate::support::press(&app, Key::RightArrow);
    assert_eq!(nav.get_focus_id(), "profiles-reset-outputs");
    let mut known_now = known();
    known_now.profiles.push(profile(
        "den",
        "mode = \"unicast\"\npad = \"address:0a:1b:2c:3d:4e:14\"\n",
    ));
    profiles::show(&app, known_now);
    settle();
    assert_eq!(nav.get_focus_id(), OUTPUTS);
    assert!(crate::support::ring_shown(&app, OUTPUTS));
    assert_eq!(outputs_shown(&app).as_deref(), Some("2"));
    assert!(asked.try_recv().is_err(), "nothing was asked");
}

/// Return enters a number field: Up and Down step its value, Up
/// increasing, and stay on the field. Each step is written as it's
/// made, so leaving (here with Escape) writes nothing more, and the
/// arrows walk the rows again.
#[test]
fn return_enters_a_number_field_and_up_and_down_step_it() {
    use ctrlassist_gui::Nav;
    use slint::platform::Key;
    let (app, mut asked) = den();
    let nav = app.global::<Nav>();
    focus_by_keys(&app, OUTPUTS);
    crate::support::press(&app, Key::Return);
    assert!(nav.get_number_entered(), "Return entered the field");
    assert!(!nav.get_value_idle());
    crate::support::press(&app, Key::UpArrow);
    crate::support::press(&app, Key::UpArrow);
    crate::support::press(&app, Key::DownArrow);
    assert_eq!(outputs_asked(&mut asked), [4, 5, 4]);
    assert_eq!(nav.get_focus_id(), OUTPUTS, "the steps stayed on the field");
    crate::support::press(&app, Key::Escape);
    assert!(!nav.get_number_entered(), "Escape left the field");
    assert_eq!(nav.get_focus_id(), OUTPUTS, "keeping focus on it");
    crate::support::press(&app, Key::DownArrow);
    assert_eq!(nav.get_focus_id(), "profiles-field-identity");
    assert_eq!(outputs_asked(&mut asked), [] as [u32; 0]);
}

/// Escape leaves an entered number field, putting back what was typed
/// and writing nothing, with focus kept on the field; the next Escape
/// goes on along the chain, to the list.
#[test]
fn escape_leaves_a_number_field_and_reverts_what_was_typed() {
    use ctrlassist_gui::Nav;
    use slint::platform::Key;
    let (app, mut asked) = den();
    let nav = app.global::<Nav>();
    focus_by_keys(&app, OUTPUTS);
    crate::support::press(&app, Key::Return);
    crate::support::press_text(&app, "7".into());
    crate::support::press(&app, Key::Escape);
    assert!(!nav.get_number_entered(), "Escape left the field");
    assert_eq!(nav.get_focus_id(), OUTPUTS, "keeping focus on it");
    assert_eq!(outputs_shown(&app).as_deref(), Some("3"));
    crate::support::press(&app, Key::Escape);
    assert_eq!(nav.get_focus_id(), "profiles-row-den", "the next Escape");
    assert_eq!(
        outputs_asked(&mut asked),
        [] as [u32; 0],
        "nothing was written"
    );
}

/// What was typed into an entered number field is written as focus
/// leaves it by Tab, and the field is left; a digit typed at it before
/// Return entered it went nowhere.
#[test]
fn a_typed_number_is_written_as_tab_leaves_the_field() {
    use ctrlassist_gui::Nav;
    use slint::platform::Key;
    let (app, mut asked) = den();
    let nav = app.global::<Nav>();
    focus_by_keys(&app, OUTPUTS);
    crate::support::press_text(&app, "8".into());
    crate::support::press(&app, Key::Return);
    crate::support::press_text(&app, "5".into());
    crate::support::press(&app, Key::Tab);
    assert_eq!(nav.get_focus_id(), "profiles-reset-outputs");
    assert!(!nav.get_number_entered(), "Tab left the field");
    assert_eq!(outputs_asked(&mut asked), [5]);
}

/// A click into a number field's text enters it at once, with no ring,
/// the pointer's: Up steps it. A click on a stepper steps the value in
/// place and moves neither focus nor the entered state: focus on the
/// sidebar stays there, and an entered field stays entered.
#[test]
fn a_click_enters_a_number_field_and_a_stepper_click_steps_in_place() {
    use ctrlassist_gui::Nav;
    use slint::platform::Key;
    let (app, mut asked) = den();
    let nav = app.global::<Nav>();
    focus_by_keys(&app, OUTPUTS);
    app.invoke_focus_active_sidebar_item();
    settle();
    let sidebar = nav.get_focus_id();
    assert!(sidebar.starts_with("sidebar-"), "{sidebar}");

    click_stepper(&app, "Increase");
    assert_eq!(outputs_asked(&mut asked), [4]);
    assert_eq!(nav.get_focus_id(), sidebar, "the stepper took no focus");
    assert!(!nav.get_number_entered());

    click_text(&app);
    assert_eq!(nav.get_focus_id(), OUTPUTS);
    assert!(nav.get_number_entered(), "the click entered the field");
    assert!(!nav.get_focus_visible(), "with no ring, the pointer's");
    crate::support::press(&app, Key::UpArrow);
    assert_eq!(outputs_asked(&mut asked), [5]);
    assert_eq!(nav.get_focus_id(), OUTPUTS, "Up stepped the field");

    click_stepper(&app, "Decrease");
    assert_eq!(outputs_asked(&mut asked), [4]);
    assert!(nav.get_number_entered(), "the field is still entered");
    crate::support::press(&app, Key::Return);
    assert!(!nav.get_number_entered(), "Return left it");
    assert_eq!(outputs_asked(&mut asked), [] as [u32; 0]);
}

/// On a desktop as in couch mode, the wheel steps a number field only
/// while it's entered: over a field reached by keys it passes on, and
/// over one entered it steps the value, up or down, each step asking the
/// daemon for the profile with it. Once Escape has left the field, it
/// passes on again.
#[test]
fn a_wheel_notch_steps_a_number_field_only_while_entered() {
    use slint::platform::Key;
    let (app, mut asked) = den();
    focus_by_keys(&app, OUTPUTS);
    let at = crate::support::middle(&find_by_accessible_id(&app, OUTPUTS).expect("in view"));
    crate::support::wheel(&app, at, 60.0);
    assert_eq!(outputs_asked(&mut asked), [] as [u32; 0], "a ringed field");
    crate::support::press(&app, Key::Return);
    crate::support::wheel(&app, at, 60.0);
    crate::support::wheel(&app, at, -60.0);
    assert_eq!(
        outputs_asked(&mut asked),
        [4, 3],
        "one change for each notch"
    );
    crate::support::press(&app, Key::Escape);
    crate::support::wheel(&app, at, 60.0);
    assert_eq!(outputs_asked(&mut asked), [] as [u32; 0], "after Escape");
}

/// Couch mode's entered number field moves the caret on Left and Right,
/// as a desktop's does, writing nothing until Return; and a click into
/// its text enters it at once there too.
#[test]
fn in_couch_mode_left_and_right_move_the_caret_and_a_click_enters() {
    use ctrlassist_gui::{Couch, Nav};
    use slint::platform::Key;
    let (app, mut asked) = den();
    app.global::<Couch>().set_active(true);
    let nav = app.global::<Nav>();
    focus_by_keys(&app, OUTPUTS);
    crate::support::press(&app, Key::Return);
    // "3": the end, back before the 3, on past it, where Backspace
    // takes it and the digit typed goes in its place.
    crate::support::press(&app, Key::End);
    crate::support::press(&app, Key::LeftArrow);
    crate::support::press(&app, Key::RightArrow);
    assert_eq!(
        outputs_asked(&mut asked),
        [] as [u32; 0],
        "Left and Right wrote"
    );
    assert_eq!(nav.get_focus_id(), OUTPUTS, "and stayed in the field");
    crate::support::press(&app, Key::Backspace);
    crate::support::press_text(&app, "5".into());
    crate::support::press(&app, Key::Return);
    assert_eq!(outputs_asked(&mut asked), [5]);
    assert!(!nav.get_number_entered(), "Return left the field");

    click_text(&app);
    assert!(nav.get_number_entered(), "the click entered the field");
    crate::support::press(&app, Key::UpArrow);
    assert_eq!(outputs_asked(&mut asked), [6]);
}

/// A dialog opened from an entered number field (a click on Delete while
/// typing) ends the entered state: what was typed is written on the way
/// out, and the dialog keeps Up and Down, which step nothing. The keys
/// back on the field afterwards find it a ring, not entered: Right walks
/// to its reset and Down on to the next row.
#[test]
fn a_dialog_ends_an_entered_number_field_and_it_comes_back_a_ring() {
    use ctrlassist_gui::Nav;
    use slint::platform::{Key, PointerEventButton};
    let (app, mut asked) = den();
    let nav = app.global::<Nav>();
    focus_by_keys(&app, OUTPUTS);
    crate::support::press(&app, Key::Return);
    crate::support::press_text(&app, "7".into());
    find_by_accessible_id(&app, "profiles-delete")
        .expect("the Delete button renders")
        .mock_single_click(PointerEventButton::Left);
    nav.set_focus_visible(true);
    settle();
    assert_eq!(
        nav.get_focus_id(),
        "dialog-cancel",
        "the dialog has the keys"
    );
    assert!(!nav.get_number_entered(), "the field isn't entered");
    assert_eq!(
        outputs_asked(&mut asked),
        [7],
        "what was typed was written as focus left"
    );
    crate::support::press(&app, Key::UpArrow);
    crate::support::press(&app, Key::DownArrow);
    assert!(
        nav.get_focus_id().starts_with("dialog-"),
        "{}",
        nav.get_focus_id()
    );
    assert_eq!(outputs_asked(&mut asked), [] as [u32; 0]);
    crate::support::press(&app, Key::Escape);
    assert_eq!(
        nav.get_focus_id(),
        "profiles-delete",
        "the dialog closed onto its opener"
    );

    focus_by_keys(&app, OUTPUTS);
    assert!(nav.get_value_idle(), "the field is a ring");
    assert!(!nav.get_number_entered());
    crate::support::press(&app, Key::RightArrow);
    assert_eq!(nav.get_focus_id(), "profiles-reset-outputs");
    crate::support::press(&app, Key::LeftArrow);
    crate::support::press(&app, Key::DownArrow);
    assert_eq!(nav.get_focus_id(), "profiles-field-identity");
    assert_eq!(outputs_asked(&mut asked), [] as [u32; 0]);
}
