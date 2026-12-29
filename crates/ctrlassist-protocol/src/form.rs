//! The description of the presets' fields, defined once: what a form
//! shows for each field, which presets it belongs to, and how a form's
//! values are converted to a profile and back.
//!
//! The daemon serves the description, and a client renders it without
//! knowing the presets itself, so a preset or a field added here
//! appears in every client's form. The description doesn't decide what
//! is valid: the daemon still checks a profile written by a form like
//! any other.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::profile::{
    ALWAYS, Audio, HapticsSource, HideMode, Identity, NO_BUTTON, Preset, Rumble, SCHEMA,
    gyro_button_names,
};

/// One choice of a field that offers choices.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Choice {
    /// The choice as a profile writes it.
    pub value: String,
    /// The choice as shown to a person.
    pub label: String,
    /// A sentence on what choosing it does. Empty when the label says
    /// enough.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub description: String,
    /// The text that a run of consecutive choices has in common, such
    /// as "Assist holds", for a form that can show it once above them,
    /// as a menu can. Empty for a choice that stands by itself.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub caption: String,
    /// The choice as shown under its caption, which says the rest:
    /// "Right bumper", for example. Empty if there is no caption.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub brief: String,
    /// The presets that offer the choice, among those its field belongs
    /// to, as a profile writes them. Empty if all of them offer it.
    pub presets: Vec<String>,
}

impl Choice {
    /// Returns whether `preset` offers the choice.
    #[must_use]
    pub fn is_offered_in(&self, preset: &str) -> bool {
        self.presets.is_empty() || self.presets.iter().any(|name| name == preset)
    }
}

/// The kind of value a field holds, which determines what a form shows
/// for it.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "kebab-case")]
#[non_exhaustive]
pub enum Kind {
    /// One of a few choices.
    Choice {
        /// The choices, in the order to list them.
        choices: Vec<Choice>,
    },
    /// A pad, given by the id it is known by.
    Pad,
    /// A whole number in a range.
    Number {
        /// The smallest value allowed.
        min: u32,
        /// The largest value allowed.
        max: u32,
    },
    /// On or off.
    Switch,
}

/// One field of a preset.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Field {
    /// The field's key in a profile.
    pub key: String,
    /// The field's name as shown to a person.
    pub label: String,
    /// A sentence on what the field is for.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub help: String,
    /// The kind of value the field holds.
    #[serde(flatten)]
    pub kind: Kind,
    /// The presets the field belongs to, as a profile writes them.
    /// Empty for a field of every preset.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub presets: Vec<String>,
    /// The value that applies when a profile leaves the field out, as a
    /// profile would write it. Empty for a field that must be given.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub default: String,
    /// The card a form shows the field in: [`INPUTS`], [`OUTPUTS`],
    /// [`ARRANGEMENT`] or [`AUDIO`]. Empty for a field that a form
    /// places by itself, such as whether the profile is managed.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub group: String,
}

/// The group of the fields that name the profile's pads.
pub const INPUTS: &str = "inputs";
/// The group of the fields about the profile's virtual pads.
pub const OUTPUTS: &str = "outputs";
/// The group of the fields that say how the pads and the virtual pads
/// are arranged.
pub const ARRANGEMENT: &str = "preset";
/// The group of the fields about the virtual pad's sound.
pub const AUDIO: &str = "audio";

/// Returns the card a field belongs in, which depends on its kind and
/// its key.
fn group_of(field: &Field) -> &'static str {
    match (&field.kind, field.key.as_str()) {
        (Kind::Pad, _) => INPUTS,
        (_, "identity" | "bluetooth" | "outputs") => OUTPUTS,
        (_, "speaker" | "microphone" | "haptics-source") => AUDIO,
        (_, "managed") => "",
        _ => ARRANGEMENT,
    }
}

impl Field {
    /// Returns whether the field belongs to `preset`.
    #[must_use]
    pub fn applies_to(&self, preset: &str) -> bool {
        self.presets.is_empty() || self.presets.iter().any(|name| name == preset)
    }

    /// Returns whether the field accepts `value` under `preset`.
    ///
    /// A value that is none of the field's choices is accepted, and so
    /// is any value of a field that doesn't have choices.
    /// Reporting what is wrong with those is left to the daemon's
    /// check.
    #[must_use]
    pub fn accepts(&self, preset: &str, value: &str) -> bool {
        let Kind::Choice { choices } = &self.kind else {
            return true;
        };
        let mut named = choices
            .iter()
            .filter(|choice| choice.value == value)
            .peekable();
        named.peek().is_none() || named.any(|choice| choice.is_offered_in(preset))
    }
}

/// The key of the field that selects the preset.
pub const PRESET: &str = "mode";

fn choice(value: &str, label: &str, description: &str) -> Choice {
    Choice {
        value: value.to_string(),
        label: label.to_string(),
        description: description.to_string(),
        caption: String::new(),
        brief: String::new(),
        presets: Vec::new(),
    }
}

/// Builds a choice that only the two-pad presets offer.
fn choice_for_two_pads(value: &str, label: &str, description: &str) -> Choice {
    Choice {
        presets: names(&TWO_PADS),
        ..choice(value, label, description)
    }
}

/// The presets that take two pads, as a profile writes them.
const TWO_PADS: [&str; 3] = ["priority", "average", "toggle"];
/// The two-pad presets in which the motion sensors are the primary's
/// unless the assist takes them over.
const MOTION_TAKEN: [&str; 2] = ["priority", "average"];
/// The presets in which a pad receives a game's rumble and sound: those
/// that take two pads, and the one that turns one pad into one virtual
/// pad.
const FED_BACK: [&str; 4] = ["priority", "average", "toggle", "disguise"];
/// The presets that take one pad, as a profile writes them.
const ONE_PAD: [&str; 3] = ["unicast", "multicast", "disguise"];
/// The one-pad presets that share the pad out among several virtual
/// pads.
const SHARED_OUT: [&str; 2] = ["unicast", "multicast"];

fn names(presets: &[&str]) -> Vec<String> {
    presets.iter().map(|name| (*name).to_string()).collect()
}

/// The description of the choice On for a virtual pad's sound, in
/// presets of one pad or two. It isn't used for rumble, which a toggle
/// sends only to the pad that has control.
const EVERY_PAD: &str = "Every pad of the profile.";

/// Returns a button's name as shown to a person: `left-bumper` becomes
/// `Left bumper`.
fn button_label(name: &str) -> String {
    let mut label = name.replace('-', " ");
    if let Some(first) = label.get_mut(..1) {
        first.make_ascii_uppercase();
    }
    label
}

/// Returns a description of where a back button is, for a paddle's name
/// as SDL numbers them, or of what a capacitive touch is. Returns an
/// empty string for any other button, whose name already says where it
/// is.
fn paddle_place(name: &str) -> &'static str {
    match name {
        "paddle-1" => "The upper right back button, as on a Steam Controller.",
        "paddle-2" => "The upper left back button, as on a Steam Controller.",
        "paddle-3" => "The lower right back button, as on a Steam Controller.",
        "paddle-4" => "The lower left back button, as on a Steam Controller.",
        "left-stick-touch" => {
            "A thumb resting on the left stick, as a Steam Controller senses it. The game is shown it with the motion."
        }
        "right-stick-touch" => {
            "A thumb resting on the right stick, as a Steam Controller senses it. The game is shown it with the motion."
        }
        "left-grip-touch" => {
            "A hand on the left grip, as a Steam Controller senses it. The game is shown it with the motion."
        }
        "right-grip-touch" => {
            "A hand on the right grip, as a Steam Controller senses it. The game is shown it with the motion."
        }
        _ => "",
    }
}

/// Returns the fields of all the presets, in the order a form shows
/// them.
#[must_use]
pub fn fields() -> Vec<Field> {
    let mut fields = all_fields();
    for field in &mut fields {
        field.group = group_of(field).to_string();
    }
    fields
}

/// Builds the fields without their groups, which [`fields`] fills in.
fn all_fields() -> Vec<Field> {
    let pad = |key: &str, label: &str, help: &str, presets: &[&str]| Field {
        key: key.to_string(),
        label: label.to_string(),
        help: help.to_string(),
        kind: Kind::Pad,
        presets: names(presets),
        default: String::new(),
        group: String::new(),
    };
    let audio = |key: &str, label: &str, help: &str, none: &str| {
        Field {
        key: key.to_string(),
        label: label.to_string(),
        help: help.to_string(),
        kind: Kind::Choice {
            choices: Audio::ALL
                .into_iter()
                .map(|audio| {
                    let value = audio.as_str();
                    match audio {
                        Audio::None => choice(value, "Off", none),
                        Audio::All => choice(value, "On", EVERY_PAD),
                        Audio::Primary => choice_for_two_pads(value, "Primary only", ""),
                        Audio::Assist => choice_for_two_pads(value, "Assist only", ""),
                        Audio::Active => choice_for_two_pads(
                            value,
                            "Active pad",
                            "Whoever has control: the pad a toggle is handed to, and both pads in any other mode.",
                        ),
                    }
                })
                .collect(),
        },
        presets: names(&FED_BACK),
        default: Audio::default().as_str().to_string(),
        group: String::new(),
    }
    };
    vec![
        Field {
            key: PRESET.to_string(),
            label: "Mode".to_string(),
            help: "How the pads and the virtual pads are arranged.".to_string(),
            kind: Kind::Choice {
                choices: vec![
                    choice(
                        Preset::Priority.as_str(),
                        "Priority",
                        "Two pads as one. The assist takes over whatever it touches.",
                    ),
                    choice(
                        Preset::Average.as_str(),
                        "Average",
                        "Two pads as one. Sticks and triggers blend.",
                    ),
                    choice(
                        Preset::Toggle.as_str(),
                        "Toggle",
                        "Two pads as one, one at a time. The Mode button hands over.",
                    ),
                    choice(
                        Preset::Unicast.as_str(),
                        "Unicast",
                        "One pad as several virtual pads, one at a time.",
                    ),
                    choice(
                        Preset::Multicast.as_str(),
                        "Multicast",
                        "One pad as several virtual pads, all at once.",
                    ),
                    choice(
                        Preset::Disguise.as_str(),
                        "Disguise",
                        "One pad as one virtual pad, which says it is whatever the identity is.",
                    ),
                ],
            },
            presets: Vec::new(),
            default: String::new(),
            group: String::new(),
        },
        pad("primary", "Primary", "The player's pad.", &TWO_PADS),
        pad(
            "assist",
            "Assist",
            "The helper's pad, which outranks the primary.",
            &TWO_PADS,
        ),
        pad(
            "pad",
            "Pad",
            "The pad the virtual pads are made from.",
            &ONE_PAD,
        ),
        Field {
            key: "outputs".to_string(),
            label: "Outputs".to_string(),
            help: "How many virtual pads to make.".to_string(),
            kind: Kind::Number { min: 1, max: 8 },
            presets: names(&SHARED_OUT),
            default: "2".to_string(),
            group: String::new(),
        },
        Field {
            key: "identity".to_string(),
            label: "Identity".to_string(),
            help: "What the virtual pad says it is to games.".to_string(),
            kind: Kind::Choice {
                choices: vec![
                    choice(
                        Identity::Generic.as_str(),
                        "Generic",
                        "A plain gamepad that games map from its buttons.",
                    ),
                    choice(
                        Identity::Xbox.as_str(),
                        "Xbox",
                        "An Xbox Series controller, which most games recognize outright.",
                    ),
                    choice(
                        Identity::DualSense.as_str(),
                        "DualSense",
                        "A PlayStation 5 controller, with PlayStation prompts where a game has them.",
                    ),
                    choice(
                        Identity::SteamController.as_str(),
                        "Steam Controller",
                        "A Steam Controller, with both trackpads and the back buttons, for Steam and games that read one as Steam does. Other games get nothing from it.",
                    ),
                ],
            },
            presets: Vec::new(),
            default: Identity::default().as_str().to_string(),
            group: String::new(),
        },
        Field {
            key: "bluetooth".to_string(),
            label: "On Bluetooth".to_string(),
            help: "Whether a DualSense identity says it is on Bluetooth, not on a cable. GE-Proton, with Steam Input off for the game, then gives it the game's haptics, which reach the pads behind it that are on Bluetooth. Only a DualSense identity takes it."
                .to_string(),
            kind: Kind::Switch,
            presets: Vec::new(),
            default: "false".to_string(),
            group: String::new(),
        },
        Field {
            key: "rumble".to_string(),
            label: "Rumble".to_string(),
            help: "Who feels what a game sends back: rumble, a DualSense's haptics and trigger effects, and its lights. On, a toggle sends it to the pad that has control.".to_string(),
            kind: Kind::Choice {
                choices: vec![
                    choice(
                        Rumble::All.as_str(),
                        "On",
                        "Every pad of the profile, or the pad that has control in a toggle.",
                    ),
                    choice_for_two_pads(Rumble::Primary.as_str(), "Primary only", ""),
                    choice_for_two_pads(Rumble::Assist.as_str(), "Assist only", ""),
                    choice(Rumble::None.as_str(), "Off", "Nobody feels it."),
                ],
            },
            presets: names(&FED_BACK),
            default: Rumble::default().as_str().to_string(),
            group: String::new(),
        },
        Field {
            key: "assist-gyro".to_string(),
            label: "Gyro".to_string(),
            help: "Whose motion sensors the virtual pad carries: the primary's, the assist's, or the assist's only while the assist holds a button of their pad, which the game then doesn't see. Only a DualSense or a Steam Controller identity carries motion."
                .to_string(),
            kind: Kind::Choice {
                // Each choice says whose motion the game gets, so that
                // it still makes sense on a line that shows only the
                // choice.
                choices: [
                    choice(NO_BUTTON, "Primary only", ""),
                    choice(ALWAYS, "Assist only", ""),
                ]
                .into_iter()
                    .chain(gyro_button_names().map(|name| {
                        let button = button_label(name);
                        Choice {
                            caption: "Assist holds".to_string(),
                            brief: button.clone(),
                            ..choice(name, &format!("Assist · {button}"), paddle_place(name))
                        }
                    }))
                    .collect(),
            },
            presets: names(&MOTION_TAKEN),
            default: NO_BUTTON.to_string(),
            group: String::new(),
        },
        Field {
            key: "hide".to_string(),
            label: "Visibility".to_string(),
            help: "How the pads behind the virtual pad are kept from games while this runs."
                .to_string(),
            kind: Kind::Choice {
                choices: vec![
                    choice(
                        HideMode::Full.as_str(),
                        "Hidden",
                        "Games don't see them: the hiding service takes them away, or they are grabbed where it isn't there, as a Steam Controller off its cable is.",
                    ),
                    choice(
                        HideMode::Grab.as_str(),
                        "Grabbed",
                        "Most games don't see them. A program that reads pads another way, as Steam does, still does.",
                    ),
                    choice(
                        HideMode::None.as_str(),
                        "Visible",
                        "Games see them beside the virtual pad, and may take what is pressed twice.",
                    ),
                ],
            },
            presets: Vec::new(),
            default: HideMode::default().as_str().to_string(),
            group: String::new(),
        },
        audio(
            "speaker",
            "Speaker",
            "Whose speaker or headphones a game's sound for the virtual pad is heard on. The virtual pad is then a sound device too, for the game to play to. Only a DualSense is heard, on USB or, where it is hidden, on Bluetooth, and any other pad with a sound card of its own.",
            "The virtual pad is no sound device.",
        ),
        audio(
            "microphone",
            "Microphone",
            "Whose microphone the game hears through the virtual pad. A headset plugged into the pad takes its microphone's place. A DualSense is heard on USB, and not on Bluetooth.",
            "The game hears nobody.",
        ),
        Field {
            key: "haptics-source".to_string(),
            label: "Haptics source".to_string(),
            help: "Where the haptics of the DualSenses on Bluetooth behind the virtual pad come from: the game's own, which GE-Proton gives a virtual DualSense on Bluetooth, or the virtual pad's sound."
                .to_string(),
            kind: Kind::Choice {
                choices: vec![
                    choice(
                        HapticsSource::Auto.as_str(),
                        "Auto",
                        "The game's own haptics while it sends them; its sound otherwise.",
                    ),
                    choice(HapticsSource::Game.as_str(), "Game only", "The game's own haptics alone."),
                    choice(
                        HapticsSource::Sound.as_str(),
                        "Sound only",
                        "The virtual pad's sound alone, as its rear pair plays it.",
                    ),
                    choice(HapticsSource::Both.as_str(), "Both", "The two together."),
                ],
            },
            presets: names(&FED_BACK),
            default: HapticsSource::default().as_str().to_string(),
            group: String::new(),
        },
        Field {
            key: "managed".to_string(),
            label: "Managed".to_string(),
            help: "The daemon starts it whenever every pad it names is connected. Unmanaged, it is started by hand."
                .to_string(),
            kind: Kind::Switch,
            presets: Vec::new(),
            default: "false".to_string(),
            group: String::new(),
        },
    ]
}

/// A form's values by field key, each written as a profile would write
/// it: a choice's value, a pad's id, a number in digits, `true` or
/// `false`.
pub type Values = BTreeMap<String, String>;

/// Returns the profile that a form's values make, as TOML.
///
/// A field is left out if:
///
/// - it doesn't belong to the chosen preset;
/// - it is at its default;
/// - it has no value;
/// - it holds a choice the preset doesn't offer, so that its default
///   applies.
///
/// If something the preset needs is missing, reporting it is left to
/// the daemon's check.
#[must_use]
pub fn to_toml(fields: &[Field], values: &Values) -> String {
    let preset = values.get(PRESET).map(String::as_str).unwrap_or_default();
    let mut text = String::new();
    for field in fields {
        let Some(value) = values.get(&field.key).filter(|value| !value.is_empty()) else {
            continue;
        };
        if !field.applies_to(preset) || (field.key != PRESET && *value == field.default) {
            continue;
        }
        // A choice that the preset doesn't offer, such as one kept from
        // another preset, is left out too, so that the default applies.
        if !field.accepts(preset, value) {
            continue;
        }
        // Only a number, `true` and `false` are written bare. Any other
        // value, whatever the field's kind, is written as a string,
        // which the check then refuses where a string doesn't belong. No
        // value can therefore add to the TOML.
        let quoted = || toml::Value::String(value.clone()).to_string();
        let written = match (&field.kind, value.as_str()) {
            (Kind::Number { .. }, _) => value
                .parse::<u32>()
                .map_or_else(|_| quoted(), |number| number.to_string()),
            (Kind::Switch, "true" | "false") => value.clone(),
            _ => quoted(),
        };
        text.push_str(&format!("{} = {written}\n", field.key));
    }
    text
}

/// Returns the values a form shows for a profile, or `None` for a
/// profile that a form can't show. A form can't show a profile that:
///
/// - isn't TOML;
/// - isn't written as a preset;
/// - holds a key that isn't a field, as a profile in the full form
///   does;
/// - gives a field a value that isn't a string, a whole number or a
///   boolean;
/// - is for a schema other than this version's.
///
/// The schema matters because the profile a form writes doesn't state
/// one. Showing a newer profile's values and writing them back would
/// silently turn it into a profile of this version's schema.
///
/// The values aren't checked against their fields: a number out of
/// range or a string where a number belongs is returned as it is.
#[must_use]
pub fn from_toml(fields: &[Field], toml: &str) -> Option<Values> {
    let table: toml::Table = toml.parse().ok()?;
    table.get(PRESET)?;
    let mut values = Values::new();
    for (key, value) in &table {
        if key == "schema" {
            if value.as_integer() != Some(i64::from(SCHEMA)) {
                return None;
            }
            continue;
        }
        fields.iter().find(|field| field.key == *key)?;
        let text = match value {
            toml::Value::String(text) => text.clone(),
            toml::Value::Integer(number) => number.to_string(),
            toml::Value::Boolean(flag) => flag.to_string(),
            _ => return None,
        };
        values.insert(key.clone(), text);
    }
    // A field that the profile leaves out is shown at its default.
    let preset = values.get(PRESET).cloned().unwrap_or_default();
    for field in fields {
        if field.applies_to(&preset) && !field.default.is_empty() {
            values
                .entry(field.key.clone())
                .or_insert_with(|| field.default.clone());
        }
    }
    Some(values)
}
