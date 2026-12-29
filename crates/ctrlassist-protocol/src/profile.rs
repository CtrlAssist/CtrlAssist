//! The profile: a TOML file that says which pads feed which virtual
//! pads, and how.
//!
//! A profile is either a preset, whose graph is implied by its name, or
//! in the full form, which names sources, nodes and sinks. Both become
//! a [`Plan`]: a graph for the core to build, and a description of what
//! each of its sources and sinks is to be.
//!
//! A profile is a user's file and is validated as one. Every problem is
//! reported with its location, in the file's own terms.

#![warn(
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::string_slice,
    clippy::cast_possible_truncation
)]

use std::collections::BTreeMap;

use ctrlassist_core::{
    AudioEnd, AudioMode, AudioSpec, AudioSwitch, Control, DemuxConfig, DemuxFeedback, DemuxMode,
    Graph, GraphSpec, Gyro, Input, Kind, Layout, MAX_AUDIO, MAX_INPUTS, MAX_NODES, MAX_OUTPUTS,
    MAX_SINKS, MAX_SOURCES, Mode, MuxConfig, MuxFeedback, NamedSwitch, NodeId, NodeSpec, Rule,
    SinkId, SourceId, SourceSpec, Switch, gamepad,
};
use serde::{Deserialize, Serialize};

/// The schema version this build reads and writes.
pub const SCHEMA: u32 = 1;

/// The deadzone of a source that doesn't set one.
const DEADZONE: f32 = 0.1;

/// A profile as written in its file.
///
/// `schema`, `managed` and `hide` belong to both forms. The other keys
/// belong to one form, and some of a preset's keys only to the presets
/// that their fields name. [`plan`](Self::plan) refuses a key that the
/// profile's form or preset doesn't take.
#[derive(Clone, PartialEq, Debug, Default, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
pub struct Profile {
    /// The schema version the file was written for, from 1 to
    /// [`SCHEMA`]. If absent, it is [`SCHEMA`].
    #[serde(default = "schema")]
    pub schema: u32,
    /// Whether the daemon manages when this profile runs. The daemon
    /// starts a managed profile once the daemon is up and the profile's
    /// pads are connected. Any other profile is started by hand.
    #[serde(default)]
    pub managed: bool,

    /// The preset, for a profile in the short form: the mode that its
    /// pads and virtual pads are arranged in. The file writes it as
    /// `mode`.
    #[serde(default, rename = "mode")]
    pub preset: Option<Preset>,
    /// The first pad of a mux preset.
    #[serde(default)]
    pub primary: Option<String>,
    /// The second pad of a mux preset, which outranks the first.
    #[serde(default)]
    pub assist: Option<String>,
    /// The pad of a demux preset or of a disguise.
    #[serde(default)]
    pub pad: Option<String>,
    /// How many virtual pads a demux preset makes, from 1 to 8. If
    /// absent, it makes 2.
    #[serde(default)]
    pub outputs: Option<usize>,
    /// The identity that a preset's virtual pads present. If absent, it
    /// is [`Identity::Generic`].
    #[serde(default)]
    pub identity: Option<Identity>,
    /// Whether a preset's virtual DualSenses say they are on Bluetooth and
    /// not on a USB cable. Only a DualSense identity takes it; another
    /// passes over it. If absent, they are on a cable.
    #[serde(default)]
    pub bluetooth: Option<bool>,
    /// Where the actuators of the Bluetooth DualSenses behind a preset's
    /// virtual pads take their haptics from. If absent, it is
    /// [`HapticsSource::Auto`].
    #[serde(default)]
    pub haptics_source: Option<HapticsSource>,
    /// Which pads feel a game's rumble, for a mux preset or a disguise.
    /// If absent, it is [`Rumble::All`].
    #[serde(default)]
    pub rumble: Option<Rumble>,
    /// When the virtual pad carries the assist's motion sensors in place
    /// of the primary's, for the priority and average presets: while the
    /// assist holds a button or a capacitive touch, one of the names
    /// that [`gyro_button_names`] returns; [`always`](ALWAYS); or
    /// [`none`](NO_BUTTON), never, which is also what leaving it out
    /// means.
    #[serde(default)]
    pub assist_gyro: Option<String>,
    /// Which pads' speakers play the sound of the virtual pad of a mux
    /// preset or a disguise. If absent, none do, and the virtual pad
    /// has no sound.
    #[serde(default)]
    pub speaker: Option<Audio>,
    /// Which pads' microphones the virtual pad of a mux preset or a
    /// disguise hears. If absent, it hears none.
    #[serde(default)]
    pub microphone: Option<Audio>,
    /// How the setup's pads are kept from games. If absent, it is
    /// [`HideMode::Full`].
    #[serde(default)]
    pub hide: Option<HideMode>,

    /// The pads, by name, for a profile in the full form.
    #[serde(default)]
    pub source: BTreeMap<String, Source>,
    /// The nodes, by name.
    #[serde(default)]
    pub node: BTreeMap<String, Node>,
    /// The named switches. Each is followed by the nodes and the audio
    /// nodes whose `switch` is its name. A switch that nothing follows
    /// is refused, and so is one with a button's name.
    #[serde(default)]
    pub switch: BTreeMap<String, NamedSwitchTable>,
    /// The audio nodes, by name.
    #[serde(default)]
    pub audio: BTreeMap<String, AudioTable>,
    /// The virtual pads, by name.
    #[serde(default)]
    pub sink: BTreeMap<String, Sink>,
}

fn schema() -> u32 {
    SCHEMA
}

/// A switch with a name of its own, in the full form. What follows it
/// hands over together, at one press of its button on any of the
/// followers' pads, and no virtual pad sees that button.
///
/// Two kinds of node can follow it: a toggle without `rules`, and an
/// audio node in the `selected` mode. A demux can't. All the followers
/// of one switch need the same number of inputs or pads, and at least
/// one of them needs a pad among its inputs.
#[derive(Clone, PartialEq, Eq, Debug, Default, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
pub struct NamedSwitchTable {
    /// The name of the button that raises the switch. If absent, it is
    /// the Mode button.
    #[serde(default)]
    pub button: Option<String>,
}

/// Which of a preset's pads a virtual pad's sound reaches, or which
/// pads' microphones it hears. A disguise, which has one pad, takes
/// only `all` or `none`.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Audio {
    /// No pad: the virtual pad has no such audio end. This is also what
    /// a preset that doesn't set the key gets.
    #[default]
    None,
    /// Every pad of the profile.
    All,
    /// The primary alone.
    Primary,
    /// The assist alone.
    Assist,
    /// The pads that a game's rumble reaches: the pad a toggle has
    /// handed the controls to, or both where neither is selected. With
    /// `rumble` set to one pad or to none, it is that pad or none.
    Active,
}

impl Audio {
    /// Every choice, in the order a menu lists them.
    pub const ALL: [Self; 5] = [
        Self::None,
        Self::All,
        Self::Primary,
        Self::Assist,
        Self::Active,
    ];

    /// Returns the choice as a profile writes it.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::All => "all",
            Self::Primary => "primary",
            Self::Assist => "assist",
            Self::Active => "active",
        }
    }
}

/// An audio node in the full form: which of the profile's pads one end
/// of a virtual pad's audio is joined to, and when. No sound passes
/// through a profile; this only says where the sound goes.
#[derive(Clone, PartialEq, Eq, Debug, Default, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
pub struct AudioTable {
    /// The virtual pad whose sound this node sends to the pads. The
    /// sound is what a game plays, and it goes to a pad's speaker or to
    /// the headphones plugged into the pad. A table has either this or
    /// `microphone`.
    #[serde(default)]
    pub speaker: Option<String>,
    /// The virtual pad that hears the pads through this node: a pad's
    /// microphone, or that of a headset plugged into it.
    #[serde(default)]
    pub microphone: Option<String>,
    /// The pads, by the names of their sources: from 1 to 8 of them,
    /// each named once.
    #[serde(default)]
    pub pads: Vec<String>,
    /// Which of the pads are joined. If absent, all of them are.
    #[serde(default)]
    pub mode: Option<AudioModeName>,
    /// The button that joins a pad while that pad holds it, for the
    /// `held` mode. No virtual pad sees it.
    #[serde(default)]
    pub button: Option<String>,
    /// What moves the selection, for the `selected` mode. It is one of:
    ///
    /// - a button's name, for that button on any of the pads
    /// - a table of `button` and `input`, for the button on one pad
    /// - the name of one of the profile's named switches, to select
    ///   together with the toggles that follow it
    /// - `false`, which is also what leaving it out means, so that only
    ///   a client can move the selection
    #[serde(default)]
    pub switch: Option<SwitchSpec>,
}

/// Which of its pads an audio node joins.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum AudioModeName {
    /// Every pad.
    #[default]
    All,
    /// The pad that the node's switch last selected.
    Selected,
    /// The pads that the virtual pad's feedback goes to.
    Active,
    /// The pads that are holding the table's `button`.
    Held,
}

/// Which pads feel a game's rumble, in a preset that has two pads or
/// that presents one pad as one virtual pad. The latter takes only
/// `all` or `none`.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Rumble {
    /// Every pad that reaches the virtual pad.
    #[default]
    All,
    /// The primary alone.
    Primary,
    /// The assist alone.
    Assist,
    /// No pad: nobody feels a game's rumble.
    None,
}

impl Rumble {
    /// Every choice, in the order a menu lists them.
    pub const ALL: [Self; 4] = [Self::All, Self::Primary, Self::Assist, Self::None];

    /// Returns the choice as a profile writes it.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::All => "all",
            Self::Primary => "primary",
            Self::Assist => "assist",
            Self::None => "none",
        }
    }
}

/// Where the actuators of a DualSense on Bluetooth behind a virtual pad
/// take their haptics from: the game's own, which GE-Proton writes a
/// virtual DualSense on Bluetooth, or the virtual pad's sound, its rear
/// pair.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum HapticsSource {
    /// The game's own while it writes them, and the sound otherwise.
    #[default]
    Auto,
    /// The game's alone.
    Game,
    /// The sound's alone.
    Sound,
    /// The two summed.
    Both,
}

impl HapticsSource {
    /// Every choice, in the order a menu lists them.
    pub const ALL: [Self; 4] = [Self::Auto, Self::Game, Self::Sound, Self::Both];

    /// Returns the choice as a profile writes it.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Game => "game",
            Self::Sound => "sound",
            Self::Both => "both",
        }
    }
}

/// How a setup's pads are kept from games while it runs, so that a game
/// reads the virtual pad and not the pads behind it.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum HideMode {
    /// Hidden as well as possible: by the hiding service, or by
    /// grabbing the pads where the daemon can't use the service.
    #[default]
    Full,
    /// Grabbed only, which hides a pad from most games but not from a
    /// program that reads it some other way.
    Grab,
    /// Not hidden: games see the pads beside the virtual pad.
    None,
}

impl HideMode {
    /// Every choice, in the order a menu lists them.
    pub const ALL: [Self; 3] = [Self::Full, Self::Grab, Self::None];

    /// Returns the choice as a profile writes it.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Full => "full",
            Self::Grab => "grab",
            Self::None => "none",
        }
    }
}

/// The name of the profile a daemon always keeps. The daemon makes it
/// if there is none, and never deletes it. It is the profile that is
/// quickest to reach from the tray.
pub const DEFAULT: &str = "default";

/// The default profile as a daemon makes it: the first preset, with its
/// pads still to be chosen.
pub const DEFAULT_TOML: &str = "mode = \"priority\"\n";

/// The presets: profiles whose graph is implied by a name.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Preset {
    /// Two pads as one. The assist overrides what it touches.
    Priority,
    /// Two pads as one. Sticks and triggers blend.
    Average,
    /// Two pads as one, one at a time, handed over by a button.
    Toggle,
    /// One pad as several, one at a time.
    Unicast,
    /// One pad as several, all at once.
    Multicast,
    /// One pad as one virtual pad, which presents the identity the
    /// profile sets.
    Disguise,
}

impl Preset {
    /// Every preset, in the order they are listed to a person.
    pub const ALL: [Self; 6] = [
        Self::Priority,
        Self::Average,
        Self::Toggle,
        Self::Unicast,
        Self::Multicast,
        Self::Disguise,
    ];

    /// Returns the preset's name, as a profile writes it.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Priority => "priority",
            Self::Average => "average",
            Self::Toggle => "toggle",
            Self::Unicast => "unicast",
            Self::Multicast => "multicast",
            Self::Disguise => "disguise",
        }
    }
}

/// What a virtual pad presents itself as.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Identity {
    /// A pad that doesn't claim to be any other.
    #[default]
    Generic,
    /// An Xbox pad.
    Xbox,
    /// A DualSense, made through uhid and the kernel's PlayStation
    /// driver.
    #[serde(rename = "dualsense")]
    DualSense,
    /// A Steam Controller (2026), for programs that read one as Steam
    /// does.
    SteamController,
}

impl Identity {
    /// Every identity, in the order they are listed to a person.
    pub const ALL: [Self; 4] = [
        Self::Generic,
        Self::Xbox,
        Self::DualSense,
        Self::SteamController,
    ];

    /// Returns the identity's name, as a profile writes it.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Generic => "generic",
            Self::Xbox => "xbox",
            Self::DualSense => "dualsense",
            Self::SteamController => "steam-controller",
        }
    }
}

/// A pad in the full form.
#[derive(Clone, PartialEq, Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
pub struct Source {
    /// Which pad the source is. See [`PadRef`].
    pub pad: String,
    /// The source's deadzone, as a part of the whole travel: a stick or
    /// a trigger resting inside it reads as at rest. It is at least 0
    /// and less than 1. If absent, it is 0.1. The presets that take one
    /// pad set it to 0, and those that take two leave it at 0.1.
    #[serde(default)]
    pub deadzone: Option<f32>,
}

/// A node in the full form: a mux or a demux, depending on which of the
/// two keys it has.
#[derive(Clone, PartialEq, Debug, Default, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
pub struct Node {
    /// The mode, for a mux.
    #[serde(default)]
    pub mux: Option<MuxMode>,
    /// The mode, for a demux.
    #[serde(default)]
    pub demux: Option<Fanout>,
    /// A mux's inputs, from 1 to 8 of them. Later inputs outrank
    /// earlier ones.
    #[serde(default)]
    pub inputs: Vec<String>,
    /// A demux's input, which a demux must have.
    #[serde(default)]
    pub input: Option<String>,
    /// How many outputs a demux has, from 1 to 16. A demux must say.
    #[serde(default)]
    pub outputs: Option<usize>,
    /// The level at or above which a mux input becomes active on a
    /// group: more than 0 and at most 1, which is all the way. If
    /// absent, it is 0.1.
    #[serde(default)]
    pub engage: Option<f32>,
    /// The level below which an active mux input stops being active on
    /// a group: more than 0 and at most `engage`. If absent, it is
    /// 0.05, so an `engage` below that is refused unless `release` is
    /// lowered too.
    #[serde(default)]
    pub release: Option<f32>,
    /// A mux's rules, by kind of group, for the kinds whose rule
    /// differs from that of the mux's mode.
    #[serde(default)]
    pub rules: BTreeMap<GroupKind, RuleName>,
    /// Where feedback goes: `"active"`, `"none"`, or for a mux a list
    /// of its inputs. If absent, it is `"active"`.
    #[serde(default)]
    pub feedback: Option<Feedback>,
    /// The button that switches the node: a button's name, or `false`
    /// for none. A mux may use a table to say which input's button it
    /// is. A toggle may instead name one of the profile's named
    /// switches, and follow it.
    ///
    /// If absent, a toggle's is the Mode button of its second input, or
    /// of its only one, and a unicast's is the Mode button. A button is
    /// refused on a node that never selects: a mux with no `switched`
    /// rule, or a multicast.
    #[serde(default)]
    pub switch: Option<SwitchSpec>,
    /// The input that a mux's motion is handed to. The motion sensors
    /// are the named input's while it holds the button, or always if no
    /// button is named. If absent, the motion is the first input's. It
    /// is refused on a mux that selects an input, as a toggle does,
    /// because the motion follows the selection there.
    #[serde(default)]
    pub gyro: Option<GyroSpec>,
}

/// The input that a mux's motion is handed to, and the button that
/// hands it over.
#[derive(Clone, PartialEq, Eq, Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
pub struct GyroSpec {
    /// The name of the button or of the capacitive touch that hands the
    /// motion over while it is held: one of those that
    /// [`gyro_button_names`] returns. If absent, the motion is the
    /// input's always.
    #[serde(default)]
    pub button: Option<String>,
    /// The input whose motion it is, and whose button.
    pub input: String,
}

/// The modes of a mux.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum MuxMode {
    /// The later input overrides what it touches.
    Priority,
    /// Sticks and triggers blend.
    Average,
    /// One input at a time.
    Toggle,
}

/// The modes of a demux.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Fanout {
    /// One output at a time.
    Unicast,
    /// Every output at once.
    Multicast,
}

/// The kinds of group a rule can be set for.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum GroupKind {
    /// Sticks.
    Stick,
    /// Triggers.
    Trigger,
    /// Buttons.
    Button,
    /// The directional pad.
    Hat,
}

/// How a group's output is chosen from a mux's inputs.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum RuleName {
    /// The highest active input owns the whole group.
    Owned,
    /// Each control takes the input furthest from rest.
    Largest,
    /// Axes are the mean of the active inputs.
    Blended,
    /// The selected input owns the group.
    Switched,
}

/// Where a node's feedback goes.
#[derive(Clone, PartialEq, Eq, Debug, Deserialize)]
#[serde(untagged)]
pub enum Feedback {
    /// A named setting, `"active"` or `"none"`.
    Named(FeedbackName),
    /// A list of a mux's inputs, by the names they have in `inputs`.
    Inputs(Vec<String>),
}

/// The named feedback settings.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum FeedbackName {
    /// Feedback goes to whatever currently reaches the output.
    Active,
    /// Feedback goes nowhere.
    None,
}

/// What switches a node.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum SwitchSpec {
    /// A boolean. `false` means no button: only a client can switch the
    /// node. `true` is read and then refused when the profile is
    /// planned.
    Off(bool),
    /// A button, on any input or pad, or the name of a named switch.
    Button(String),
    /// A button on one of a mux's inputs, or on one of an audio node's
    /// pads.
    On {
        /// The button's name.
        button: String,
        /// The input or the pad whose button it is.
        input: String,
    },
}

// Implemented by hand, choosing by the type of the value. A derived
// untagged enum tries each variant in turn and reports only that none
// matched. This names an unknown key in the table form, as reading any
// other table does.
impl<'de> Deserialize<'de> for SwitchSpec {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        /// The table form of a switch.
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields, rename_all = "kebab-case")]
        struct SwitchTable {
            button: String,
            input: String,
        }

        struct SwitchSpecVisitor;

        impl<'de> serde::de::Visitor<'de> for SwitchSpecVisitor {
            type Value = SwitchSpec;

            fn expecting(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                formatter
                    .write_str("the name of a button or of a named switch, `false`, or a table of `button` and `input`")
            }

            fn visit_bool<E: serde::de::Error>(self, off: bool) -> Result<Self::Value, E> {
                Ok(SwitchSpec::Off(off))
            }

            fn visit_str<E: serde::de::Error>(self, button: &str) -> Result<Self::Value, E> {
                Ok(SwitchSpec::Button(button.to_string()))
            }

            fn visit_map<A: serde::de::MapAccess<'de>>(
                self,
                table: A,
            ) -> Result<Self::Value, A::Error> {
                let SwitchTable { button, input } =
                    SwitchTable::deserialize(serde::de::value::MapAccessDeserializer::new(table))?;
                Ok(SwitchSpec::On { button, input })
            }
        }

        deserializer.deserialize_any(SwitchSpecVisitor)
    }
}

/// A virtual pad in the full form.
#[derive(Clone, PartialEq, Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
pub struct Sink {
    /// The source or node output that the virtual pad follows.
    pub input: String,
    /// The identity the virtual pad presents. If absent, it is
    /// [`Identity::Generic`].
    #[serde(default)]
    pub identity: Identity,
    /// Whether the virtual pad, a DualSense, says it is on Bluetooth and
    /// not on a USB cable: GE-Proton then pairs it with a sound device of
    /// its own and writes it a game's haptics. Only a DualSense identity
    /// takes it; another passes over it. If absent, it is on a cable.
    #[serde(default)]
    pub bluetooth: bool,
    /// Where the actuators of the Bluetooth DualSenses behind the virtual
    /// pad take their haptics from. If absent, it is
    /// [`HapticsSource::Auto`].
    #[serde(default)]
    pub haptics_source: HapticsSource,
}

/// A reference to the pad a source is.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum PadRef {
    /// One pad, by the id it is known by across reconnects, such as
    /// `address:0a:1b:2c:3d:4e:14`.
    Exact(String),
    /// Any pad of a model, by vendor and product.
    Model(u16, u16),
}

/// Returns whether `text` is exactly twelve hex digits. That is almost
/// always a MAC address written without its colons, and no pad's driver
/// gives its address in that form.
#[must_use]
pub fn is_bare_mac(text: &str) -> bool {
    text.len() == 12 && text.bytes().all(|byte| byte.is_ascii_hexdigit())
}

impl PadRef {
    /// Parses a pad reference. Returns `None` if `text` isn't one of
    /// these:
    ///
    /// - a MAC address, such as `0a:1b:2c:3d:4e:14`
    /// - one of the `address:`, `serial:`, `port:` or `model:` ids a
    ///   pad is known by
    /// - `model:<vendor>:<product>`, for any pad of that model
    ///
    /// A MAC address is accepted in upper or lower case, with or
    /// without `address:` before it. After `address:` may also come
    /// whatever else a pad's driver gives as the pad's own address, such
    /// as a Steam Controller's serial number. It is letters and digits,
    /// kept as written, and it isn't recognized without the prefix.
    /// [Twelve hex digits](is_bare_mac) are refused as an address.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        // Exactly four hex digits. The digits are checked first because
        // `from_str_radix` alone would accept a sign.
        let hex = |text: &str| {
            (text.len() == 4 && text.bytes().all(|byte| byte.is_ascii_hexdigit()))
                .then(|| u16::from_str_radix(text, 16).ok())
                .flatten()
        };
        let is_address = |text: &str| {
            text.len() == 17
                && text.bytes().enumerate().all(|(index, byte)| {
                    if index % 3 == 2 {
                        byte == b':'
                    } else {
                        byte.is_ascii_hexdigit()
                    }
                })
        };
        // An address that a pad's driver gives and that isn't a MAC
        // address. A Steam Controller's is its serial number, which is
        // the same on every transport. It is letters and digits, and is
        // kept as written.
        let is_serial = |text: &str| {
            !text.is_empty()
                && !is_bare_mac(text)
                && text.bytes().all(|byte| byte.is_ascii_alphanumeric())
        };
        if is_address(text) {
            return Some(Self::Exact(format!(
                "address:{}",
                text.to_ascii_lowercase()
            )));
        }
        let (kind, rest) = text.split_once(':')?;
        if rest.is_empty() {
            return None;
        }
        match kind {
            "address" if is_address(rest) => Some(Self::Exact(text.to_ascii_lowercase())),
            "address" => is_serial(rest).then(|| Self::Exact(text.to_string())),
            "model" | "serial" | "port" => {
                let mut parts = rest.splitn(3, ':');
                let vendor = hex(parts.next()?)?;
                let product = hex(parts.next()?)?;
                // The vendor and product are written in lowercase, as
                // the device crate writes them, so that an id typed in
                // capitals still matches. The serial, port or name after
                // them is the pad's own and is kept as written.
                let exact =
                    |last: &str| Self::Exact(format!("{kind}:{vendor:04x}:{product:04x}:{last}"));
                match (kind, parts.next()) {
                    ("model", None) => Some(Self::Model(vendor, product)),
                    ("model", Some(name)) => Some(exact(name)),
                    (_, Some(last)) if !last.is_empty() => Some(exact(last)),
                    _ => None,
                }
            }
            _ => None,
        }
    }

    /// Returns whether `exact`, a pad's id as [`parse`](Self::parse)
    /// returns it, refers to the pad known as `id`.
    ///
    /// The two must be equal, except that addresses are compared
    /// without regard to case. A serial number typed in different
    /// capitals from the ones the pad's driver gives therefore still
    /// refers to that pad.
    #[must_use]
    pub fn is_same_id(exact: &str, id: &str) -> bool {
        exact == id
            || matches!(
                (exact.strip_prefix("address:"), id.strip_prefix("address:")),
                (Some(written), Some(known)) if written.eq_ignore_ascii_case(known)
            )
    }

    /// Returns whether this reference matches a connected pad, given
    /// the id the pad is known by and its vendor and product.
    #[must_use]
    pub fn matches(&self, id: &str, vendor: u16, product: u16) -> bool {
        match self {
            Self::Exact(exact) => Self::is_same_id(exact, id),
            Self::Model(want_vendor, want_product) => {
                (*want_vendor, *want_product) == (vendor, product)
            }
        }
    }
}

/// What is wrong with a profile, and where.
#[derive(Clone, PartialEq, Eq, Debug)]
#[non_exhaustive]
pub struct ProfileError {
    /// Where the problem is, in the file's own terms, such as
    /// `node.second.inputs[1]`. Empty for a problem with the file as a
    /// whole.
    pub at: String,
    /// What the problem is.
    pub problem: String,
}

impl std::fmt::Display for ProfileError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if self.at.is_empty() {
            f.write_str(&self.problem)
        } else {
            write!(f, "{}: {}", self.at, self.problem)
        }
    }
}

impl std::error::Error for ProfileError {}

fn error<T>(at: impl Into<String>, problem: impl Into<String>) -> Result<T, ProfileError> {
    Err(ProfileError {
        at: at.into(),
        problem: problem.into(),
    })
}

/// A source in a plan.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct PlannedSource {
    /// The source's name in the profile.
    pub name: String,
    /// Which pad the source is.
    pub pad: PadRef,
}

/// A virtual pad in a plan.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct PlannedSink {
    /// The virtual pad's name in the profile.
    pub name: String,
    /// The identity the virtual pad presents.
    pub identity: Identity,
    /// Whether the virtual pad, a DualSense, says it is on Bluetooth.
    pub bluetooth: bool,
    /// Where the actuators of the Bluetooth DualSenses behind it take
    /// their haptics from.
    pub haptics_source: HapticsSource,
}

/// A profile resolved into its graph, with what each numbered source,
/// node and sink in the graph is.
#[derive(Clone, PartialEq, Debug)]
pub struct Plan {
    /// The graph, which is known to build.
    pub graph: GraphSpec,
    /// The pads, by source number.
    pub sources: Vec<PlannedSource>,
    /// The nodes' names, by node number.
    pub nodes: Vec<String>,
    /// The named switches' names, by their index in the graph's
    /// switches.
    pub switches: Vec<String>,
    /// The virtual pads, by sink number.
    pub sinks: Vec<PlannedSink>,
    /// The audio nodes' names, by their index in the graph's audio
    /// nodes.
    pub audio: Vec<String>,
    /// Whether to start the profile without being asked.
    pub managed: bool,
    /// How the profile's pads are kept from games.
    pub hide: HideMode,
}

/// The buttons' names, as profiles write them, with the control each
/// one is. The back buttons are in SDL's order: upper right, upper
/// left, lower right, lower left.
///
/// The capacitive touches aren't included, because a hand resting on a
/// pad isn't a button to press. They can be named only as what hands
/// the motion over; see [`TOUCHES`].
const BUTTONS: [(&str, Control); 20] = [
    ("south", gamepad::SOUTH),
    ("east", gamepad::EAST),
    ("north", gamepad::NORTH),
    ("west", gamepad::WEST),
    ("left-bumper", gamepad::LEFT_BUMPER),
    ("right-bumper", gamepad::RIGHT_BUMPER),
    ("select", gamepad::SELECT),
    ("start", gamepad::START),
    ("mode", gamepad::MODE),
    ("left-thumb", gamepad::LEFT_THUMB),
    ("right-thumb", gamepad::RIGHT_THUMB),
    ("dpad-up", gamepad::DPAD_UP),
    ("dpad-down", gamepad::DPAD_DOWN),
    ("dpad-left", gamepad::DPAD_LEFT),
    ("dpad-right", gamepad::DPAD_RIGHT),
    ("touchpad", gamepad::TOUCHPAD),
    ("paddle-1", gamepad::PADDLE_1),
    ("paddle-2", gamepad::PADDLE_2),
    ("paddle-3", gamepad::PADDLE_3),
    ("paddle-4", gamepad::PADDLE_4),
];

/// The capacitive touches' names, which only `assist-gyro` and a mux's
/// `gyro` accept, with the control each one is.
///
/// A touch is a thumb resting on a stick or a hand resting on a grip,
/// as a Steam Controller senses them. It hands the motion over for as
/// long as it rests there, and is itself output along with the motion.
const TOUCHES: [(&str, Control); 4] = [
    ("left-stick-touch", gamepad::LEFT_STICK_TOUCH),
    ("right-stick-touch", gamepad::RIGHT_STICK_TOUCH),
    ("left-grip-touch", gamepad::LEFT_GRIP_TOUCH),
    ("right-grip-touch", gamepad::RIGHT_GRIP_TOUCH),
];

/// The value of `assist-gyro` that means no button, which is also what
/// leaving the key out means.
pub const NO_BUTTON: &str = "none";

/// The value of `assist-gyro` that gives a game the assist's motion at
/// every step, with no button held.
pub const ALWAYS: &str = "always";

/// Returns the buttons' names, as profiles write them.
pub fn button_names() -> impl Iterator<Item = &'static str> {
    BUTTONS.iter().map(|(name, _)| *name)
}

/// Returns the names of everything that can hand the motion over: every
/// button, then the capacitive touches.
pub fn gyro_button_names() -> impl Iterator<Item = &'static str> {
    BUTTONS.iter().chain(&TOUCHES).map(|(name, _)| *name)
}

/// Returns the control of the button or touch `name`, which hands the
/// motion over.
fn gyro_button(at: &str, name: &str) -> Result<Control, ProfileError> {
    match TOUCHES.iter().find(|(known, _)| *known == name) {
        Some((_, control)) => Ok(*control),
        None => button(at, name).or_else(|_| {
            let known: Vec<&str> = gyro_button_names().collect();
            error(
                at,
                format!(
                    "no button named `{name}`; the buttons are {}",
                    known.join(", ")
                ),
            )
        }),
    }
}

fn button(at: &str, name: &str) -> Result<Control, ProfileError> {
    match BUTTONS.iter().find(|(known, _)| *known == name) {
        Some((_, control)) => Ok(*control),
        None => {
            let known: Vec<&str> = BUTTONS.iter().map(|(name, _)| *name).collect();
            error(
                at,
                format!(
                    "no button named `{name}`; the buttons are {}",
                    known.join(", ")
                ),
            )
        }
    }
}

/// Checks that a source, node or sink may be called `name`: that it can
/// be written as a bare TOML key and can't be mistaken for a node's
/// numbered output.
fn check_name(at: &str, name: &str) -> Result<(), ProfileError> {
    let ok = !name.is_empty()
        && name.len() <= 32
        && name
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-');
    if ok {
        Ok(())
    } else {
        error(
            at,
            "a name is 1 to 32 lowercase letters, digits and hyphens",
        )
    }
}

/// Returns whether `name` can name a profile. The rule is the one for
/// the names of sources, nodes and sinks: 1 to 32 lowercase letters,
/// digits and hyphens. Nothing else is allowed because a profile's name
/// is also used in its file's name and in its key.
#[must_use]
pub fn is_name(name: &str) -> bool {
    check_name("", name).is_ok()
}

impl Profile {
    /// Parses a profile from TOML and resolves it into a [`Plan`], as a
    /// daemon does before it runs one.
    ///
    /// # Errors
    ///
    /// Fails as [`from_toml`](Self::from_toml) and [`plan`](Self::plan)
    /// do.
    pub fn check(text: &str) -> Result<Plan, ProfileError> {
        Self::from_toml(text)?.plan()
    }

    /// Returns the keys of the pads that a preset still needs chosen,
    /// when that is all `text` lacks to be a valid profile. Such a
    /// profile can be kept, and shown with its pads to choose, but not
    /// run.
    ///
    /// Returns an empty list for a profile that lacks nothing, and for
    /// one that is wrong in some other way.
    #[must_use]
    pub fn unchosen_pads(text: &str) -> Vec<String> {
        let Ok(mut table) = text.parse::<toml::Table>() else {
            return Vec::new();
        };
        let Some(preset) = table.get(crate::form::PRESET).and_then(toml::Value::as_str) else {
            return Vec::new();
        };
        let wanted: Vec<String> = crate::form::fields()
            .into_iter()
            .filter(|field| field.kind == crate::form::Kind::Pad && field.applies_to(preset))
            .map(|field| field.key)
            .filter(|key| !table.contains_key(key))
            .collect();
        // The pads are all that is missing if the profile is valid once
        // each key has a stand-in pad of its own.
        for (number, key) in (1_usize..).zip(&wanted) {
            let stand_in = format!("model:0000:{number:04x}");
            table.insert(key.clone(), toml::Value::String(stand_in));
        }
        if wanted.is_empty() || Self::check(&table.to_string()).is_err() {
            return Vec::new();
        }
        wanted
    }

    /// Parses a profile from TOML. What the profile then means is
    /// checked by [`plan`](Self::plan).
    ///
    /// # Errors
    ///
    /// Fails if the text:
    ///
    /// - isn't TOML;
    /// - has a key that isn't in the schema;
    /// - gives a key a value of the wrong type, or a word that isn't
    ///   one of the key's choices;
    /// - has a table without a key that the table requires, such as a
    ///   source without `pad`;
    /// - was written for a newer schema, or for schema 0, the first
    ///   being 1.
    pub fn from_toml(text: &str) -> Result<Self, ProfileError> {
        // The schema is checked first. A file for a newer schema may
        // well have a key that this version doesn't know, and the strict
        // read below would report that key instead of the real reason.
        let newer = text
            .parse::<toml::Table>()
            .ok()
            .and_then(|table| table.get("schema")?.as_integer())
            .filter(|schema| *schema > i64::from(SCHEMA));
        if let Some(schema) = newer {
            return error(
                "schema",
                format!(
                    "this profile is for schema {schema}, and this version reads up to {SCHEMA}"
                ),
            );
        }
        let profile: Self = toml::from_str(text).map_err(|error| {
            // The line number, if the parser knows it. The parser's
            // message already names the key.
            let line = error.span().map(|span| {
                text.as_bytes()
                    .iter()
                    .take(span.start)
                    .filter(|byte| **byte == b'\n')
                    .count()
                    .saturating_add(1)
            });
            ProfileError {
                at: line.map_or(String::new(), |line| format!("line {line}")),
                problem: error.message().to_string(),
            }
        })?;
        if profile.schema == 0 {
            return error("schema", "the schema starts at 1");
        }
        Ok(profile)
    }

    /// Resolves the profile into a graph and a description of its
    /// parts.
    ///
    /// # Errors
    ///
    /// Fails, saying where the problem is, if the profile mixes the two
    /// forms, leaves out something its form needs, names something that
    /// doesn't exist, or describes a graph that can't be built.
    pub fn plan(&self) -> Result<Plan, ProfileError> {
        let full = self.clone().into_expanded()?;
        let layout = Layout::gamepad();
        for (at, count, most, what) in [
            ("source", full.source.len(), MAX_SOURCES, "pads"),
            ("node", full.node.len(), MAX_NODES, "nodes"),
            ("sink", full.sink.len(), MAX_SINKS, "virtual pads"),
            ("audio", full.audio.len(), MAX_AUDIO, "audio nodes"),
        ] {
            if count > most {
                return error(
                    at,
                    format!("a profile has at most {most} {what}, and this one has {count}"),
                );
            }
        }

        let mut sources = Vec::new();
        let mut specs = Vec::new();
        for (name, source) in &full.source {
            let at = format!("source.{name}");
            check_name(&at, name)?;
            let Some(pad) = PadRef::parse(&source.pad) else {
                let bare = source.pad.strip_prefix("address:").unwrap_or(&source.pad);
                if is_bare_mac(bare) {
                    return error(
                        format!("{at}.pad"),
                        format!(
                            "`{}` looks like a MAC address without its colons: write it as 0a:1b:2c:3d:4e:5f",
                            source.pad
                        ),
                    );
                }
                return error(
                    format!("{at}.pad"),
                    format!(
                        "`{}` isn't a pad: write its address, the name `ctrlassist pads` gives it, or `model:<vendor>:<product>`",
                        source.pad
                    ),
                );
            };
            // A setup takes each pad once, so two sources can't be the
            // same pad. Two sources of the same model are accepted,
            // because they are two pads of that model.
            let twice = matches!(pad, PadRef::Exact(_))
                .then(|| {
                    sources
                        .iter()
                        .find(|other: &&PlannedSource| match (&other.pad, &pad) {
                            (PadRef::Exact(one), PadRef::Exact(two)) => {
                                PadRef::is_same_id(one, two)
                            }
                            (one, two) => one == two,
                        })
                })
                .flatten();
            if let Some(other) = twice {
                return error(
                    format!("{at}.pad"),
                    format!(
                        "`{}` is the pad `{}` has; each needs its own",
                        source.pad, other.name
                    ),
                );
            }
            let deadzone = source.deadzone.unwrap_or(DEADZONE);
            // Written as a negated range check so that NaN is refused
            // too.
            if !(0.0..1.0).contains(&deadzone) {
                return error(
                    format!("{at}.deadzone"),
                    "a deadzone is a number from 0 to less than 1: a stick resting inside it reads as untouched, and at 1 one moved short of all the way would too",
                );
            }
            sources.push(PlannedSource {
                name: name.clone(),
                pad,
            });
            specs.push(SourceSpec {
                deadzone,
                layout: layout.clone(),
            });
        }
        let node_names: Vec<String> = full.node.keys().cloned().collect();
        for name in &node_names {
            let at = format!("node.{name}");
            check_name(&at, name)?;
            if full.source.contains_key(name) {
                return error(
                    at,
                    format!(
                        "`{name}` is a source's name too; a reference to it would be ambiguous"
                    ),
                );
            }
        }

        // Returns the graph input that a reference such as `helper` or
        // `share.1` names.
        let resolve = |at: &str, reference: &str| -> Result<Input, ProfileError> {
            let (name, output) = match reference.rsplit_once('.') {
                Some((name, output)) => match output.parse::<usize>() {
                    Ok(output) => (name, Some(output)),
                    Err(_) => {
                        return error(
                            at,
                            format!("`{reference}`: after the dot comes an output's number"),
                        );
                    }
                },
                None => (reference, None),
            };
            if let Some(index) = full.source.keys().position(|source| source == name) {
                return match output {
                    None => Ok(Input::Source(SourceId(index))),
                    Some(_) => error(
                        at,
                        format!("`{name}` is a source, which has no numbered outputs"),
                    ),
                };
            }
            if let Some(index) = node_names.iter().position(|node| node == name)
                && let Some(node) = full.node.get(name)
            {
                let outputs = node.outputs.unwrap_or(1).max(1);
                let output = output.unwrap_or(0);
                return if node.demux.is_some() && output >= outputs {
                    error(
                        at,
                        format!("`{name}` has {outputs} outputs, numbered from 0"),
                    )
                } else if node.demux.is_none() && output > 0 {
                    error(at, format!("`{name}` is a mux, which has one output"))
                } else {
                    Ok(Input::Node(NodeId(index), output))
                };
            }
            error(at, format!("no source or node named `{name}`"))
        };

        // The named switch that a node follows is the one that its
        // `switch` names.
        let switch_names: Vec<&str> = full.switch.keys().map(String::as_str).collect();
        let followed = |node: &Node| match &node.switch {
            Some(SwitchSpec::Button(name)) => switch_names.iter().position(|switch| switch == name),
            _ => None,
        };
        let mut nodes = Vec::new();
        for (name, node) in &full.node {
            let at = format!("node.{name}");
            let follows = followed(node).is_some();
            nodes.push(match (node.mux, node.demux) {
                (Some(mode), None) => {
                    mux(&at, node, mode, &layout, &resolve, follows, &switch_names)?
                }
                (None, Some(_)) if follows => {
                    return error(
                        format!("{at}.switch"),
                        "only a toggle follows a named switch; a demux has a switch of its own, a button's name",
                    );
                }
                (None, Some(mode)) => demux(&at, node, mode, &resolve)?,
                (Some(_), Some(_)) => return error(at, "a node is a mux or a demux, not both"),
                (None, None) => return error(at, "a node needs `mux` or `demux`"),
            });
        }

        let mut sinks = Vec::new();
        let mut follows = Vec::new();
        for (name, sink) in &full.sink {
            let at = format!("sink.{name}");
            check_name(&at, name)?;
            follows.push(resolve(&format!("{at}.input"), &sink.input)?);
            sinks.push(PlannedSink {
                name: name.clone(),
                identity: sink.identity,
                // Another identity passes over it, as a form writes it
                // whatever the identity.
                bluetooth: sink.bluetooth && sink.identity == Identity::DualSense,
                haptics_source: sink.haptics_source,
            });
        }
        if sinks.is_empty() {
            return error("sink", "a profile needs at least one virtual pad");
        }
        if sources.is_empty() {
            return error("source", "a profile needs at least one pad");
        }

        // The audio nodes, which set the pads that each end of a virtual
        // pad's audio is joined to. Like a toggle, an audio node follows
        // the named switch that its `switch` names.
        let mut audio = Vec::new();
        let mut audio_names = Vec::new();
        for (name, table) in &full.audio {
            let at = format!("audio.{name}");
            check_name(&at, name)?;
            if full.node.contains_key(name) {
                return error(
                    at,
                    format!(
                        "`{name}` is a node's name too, and each is asked to select by its name: call one of them something else"
                    ),
                );
            }
            let (end, key, sink) = match (&table.speaker, &table.microphone) {
                (Some(sink), None) => (AudioEnd::Speaker, "speaker", sink),
                (None, Some(sink)) => (AudioEnd::Microphone, "microphone", sink),
                (Some(_), Some(_)) => {
                    return error(
                        at,
                        "an audio node is for a virtual pad's `speaker` or its `microphone`, not both: write two",
                    );
                }
                (None, None) => {
                    return error(
                        at,
                        "an audio node needs `speaker` or `microphone`, naming the virtual pad it is for",
                    );
                }
            };
            let Some(sink) = full.sink.keys().position(|other| other == sink) else {
                return error(format!("{at}.{key}"), format!("no sink named `{sink}`"));
            };
            if table.pads.is_empty() {
                return error(format!("{at}.pads"), "an audio node needs at least one pad");
            }
            if table.pads.len() > MAX_INPUTS {
                return error(
                    format!("{at}.pads"),
                    format!("an audio node has at most {MAX_INPUTS} pads"),
                );
            }
            let mut pads = Vec::new();
            for (index, pad) in table.pads.iter().enumerate() {
                let at = format!("{at}.pads[{index}]");
                let Some(source) = full.source.keys().position(|source| source == pad) else {
                    return if full.node.contains_key(pad) {
                        error(
                            at,
                            format!("`{pad}` is a node, and an audio node's pads are sources"),
                        )
                    } else {
                        error(at, format!("no source named `{pad}`"))
                    };
                };
                if pads.contains(&SourceId(source)) {
                    return error(at, format!("`{pad}` is among these pads already"));
                }
                pads.push(SourceId(source));
            }
            let mode = match (table.mode.unwrap_or_default(), &table.button) {
                (AudioModeName::Held, Some(held)) => {
                    AudioMode::Held(button(&format!("{at}.button"), held)?)
                }
                (AudioModeName::Held, None) => {
                    return error(
                        format!("{at}.button"),
                        "the `held` mode needs the button that is held",
                    );
                }
                (_, Some(_)) => {
                    return error(
                        format!("{at}.button"),
                        "only the `held` mode has a button; a `selected` node's is its `switch`",
                    );
                }
                (AudioModeName::All, None) => AudioMode::All,
                (AudioModeName::Selected, None) => AudioMode::Selected,
                (AudioModeName::Active, None) => AudioMode::Active,
            };
            let switch = match &table.switch {
                None | Some(SwitchSpec::Off(false)) => None,
                Some(_) if mode != AudioMode::Selected => {
                    return error(
                        format!("{at}.switch"),
                        "only a node whose mode is `selected` has a switch: the others join the same pads whatever is pressed",
                    );
                }
                Some(SwitchSpec::Off(true)) => {
                    return error(
                        format!("{at}.switch"),
                        "name the button or the named switch, or write `false` for none",
                    );
                }
                Some(SwitchSpec::Button(named)) => {
                    match switch_names.iter().position(|switch| switch == named) {
                        Some(switch) => Some(AudioSwitch::Named(switch)),
                        None => Some(AudioSwitch::Button {
                            pad: None,
                            button: button(&format!("{at}.switch"), named)?,
                        }),
                    }
                }
                Some(SwitchSpec::On {
                    button: named,
                    input,
                }) => {
                    let Some(pad) = table.pads.iter().position(|pad| pad == input) else {
                        return error(
                            format!("{at}.switch.input"),
                            format!("`{input}` isn't one of this node's pads"),
                        );
                    };
                    Some(AudioSwitch::Button {
                        pad: Some(pad),
                        button: button(&format!("{at}.switch.button"), named)?,
                    })
                }
            };
            audio.push(AudioSpec {
                end,
                sink: SinkId(sink),
                pads,
                mode,
                switch,
            });
            audio_names.push(name.clone());
        }

        // The named switches, and the pads that each takes its button
        // from.
        let mut switches = Vec::new();
        let mut taken: Vec<(SourceId, Control, &str)> = Vec::new();
        for (index, (name, table)) in full.switch.iter().enumerate() {
            let at = format!("switch.{name}");
            check_name(&at, name)?;
            if BUTTONS.iter().any(|(button, _)| button == name) {
                return error(
                    at,
                    format!(
                        "`{name}` is a button's name, which a node's `switch = \"{name}\"` would mean; call the switch something else"
                    ),
                );
            }
            let pressed = match &table.button {
                Some(named) => button(&format!("{at}.button"), named)?,
                None => gamepad::MODE,
            };
            let followers: Vec<(usize, &str)> = full
                .node
                .iter()
                .enumerate()
                .filter(|(_, (_, node))| followed(node) == Some(index))
                .map(|(node, (name, _))| (node, name.as_str()))
                .collect();
            // The audio nodes that follow the switch, which change their
            // selection together with the other followers.
            let voices: Vec<(&AudioSpec, &str)> = audio
                .iter()
                .zip(&audio_names)
                .filter(|(spec, _)| spec.switch == Some(AudioSwitch::Named(index)))
                .map(|(spec, name)| (spec, name.as_str()))
                .collect();
            // Every follower is a mux, because a demux that names a
            // switch was refused when the nodes were built.
            let inputs = |node: usize| match nodes.get(node) {
                Some(NodeSpec::Mux { inputs, .. }) => inputs.as_slice(),
                Some(NodeSpec::Demux { .. }) | None => &[],
            };
            // The number of choices the switch has, taken from its first
            // follower.
            let (choices, first_name, has) = match (followers.first(), voices.first()) {
                (Some(&(first, first_name)), _) => (inputs(first).len(), first_name, "inputs"),
                (None, Some(&(first, first_name))) => (first.pads.len(), first_name, "pads"),
                (None, None) => {
                    return error(
                        at,
                        format!(
                            "nothing follows this switch: give a toggle or an audio node `switch = \"{name}\"`, or take the table out"
                        ),
                    );
                }
            };
            if let Some(&(_, odd)) = followers
                .iter()
                .find(|(node, _)| inputs(*node).len() != choices)
            {
                return error(
                    format!("node.{odd}.inputs"),
                    format!(
                        "what follows `{name}` selects together, so each needs as many inputs as `{first_name}` has{}, which is {choices}",
                        if has == "inputs" { "" } else { " pads" }
                    ),
                );
            }
            if let Some(&(_, odd)) = voices.iter().find(|(spec, _)| spec.pads.len() != choices) {
                return error(
                    format!("audio.{odd}.pads"),
                    format!(
                        "what follows `{name}` selects together, so each needs as many pads as `{first_name}` has{}, which is {choices}",
                        if has == "pads" { "" } else { " inputs" }
                    ),
                );
            }
            let before = taken.len();
            for &(node, _) in &followers {
                for input in inputs(node) {
                    if let Input::Source(source) = *input {
                        taken.push((source, pressed, name));
                    }
                }
            }
            for (spec, _) in &voices {
                for pad in &spec.pads {
                    taken.push((*pad, pressed, name));
                }
            }
            if taken.len() == before {
                return error(
                    at,
                    "none of the nodes that follow this switch has a pad among its inputs, so there is no pad to read its button from",
                );
            }
            switches.push(NamedSwitch {
                button: pressed,
                followers: followers
                    .into_iter()
                    .map(|(node, _)| NodeId(node))
                    .collect(),
            });
        }
        // An audio node takes its own button from the pads in the same
        // way. The button is that of its switch, or the one that is held
        // in the `held` mode, and it is taken from each pad it is read
        // from.
        let mut heard: Vec<(SourceId, Control, &str)> = Vec::new();
        for (spec, name) in audio.iter().zip(&audio_names) {
            let (pressed, pad) = match (spec.mode, spec.switch) {
                (AudioMode::Held(pressed), _) => (pressed, None),
                (_, Some(AudioSwitch::Button { pad, button })) => (button, pad),
                _ => continue,
            };
            for (index, source) in spec.pads.iter().enumerate() {
                if pad.is_none_or(|pad| pad == index) {
                    heard.push((*source, pressed, name));
                }
            }
        }
        // A button that a named switch takes from its pads is missing
        // wherever those pads are read, so a node that uses the same
        // button there would never see it pressed.
        for (node, spec) in node_names.iter().zip(&nodes) {
            let own: Vec<(Input, Control)> = match spec {
                NodeSpec::Mux { inputs, config } => config
                    .switch
                    .into_iter()
                    // A gyro with no button takes nothing from its input.
                    .chain(config.gyro.and_then(|gyro| {
                        Some(Switch {
                            input: Some(gyro.input),
                            button: gyro.button?,
                        })
                    }))
                    .flat_map(|own| {
                        inputs
                            .iter()
                            .enumerate()
                            .filter(move |(index, _)| own.input.is_none_or(|input| input == *index))
                            .map(move |(_, input)| (*input, own.button))
                    })
                    .collect(),
                NodeSpec::Demux { input, config } => config
                    .switch
                    .map(|button| (*input, button))
                    .into_iter()
                    .collect(),
            };
            for (input, pressed) in own {
                let clash = taken.iter().find(|(source, button, _)| {
                    Input::Source(*source) == input && *button == pressed
                });
                if let Some((source, _, switch)) = clash {
                    #[expect(
                        clippy::indexing_slicing,
                        reason = "a source's number is its place among the profile's sources, and `sources` holds one of each"
                    )]
                    let pad = &sources[source.0].name;
                    return error(
                        format!("node.{node}"),
                        format!(
                            "the switch `{switch}` takes this node's button from the pad `{pad}`, so it would never be pressed here: give one of the two another button"
                        ),
                    );
                }
                let clash = heard.iter().find(|(source, button, _)| {
                    Input::Source(*source) == input && *button == pressed
                });
                if let Some((source, _, audio)) = clash {
                    #[expect(
                        clippy::indexing_slicing,
                        reason = "a source's number is its place among the profile's sources, and `sources` holds one of each"
                    )]
                    let pad = &sources[source.0].name;
                    return error(
                        format!("node.{node}"),
                        format!(
                            "the audio node `{audio}` takes this node's button from the pad `{pad}`, so it would never be pressed here: give one of the two another button, or have both follow one named switch"
                        ),
                    );
                }
            }
        }

        let planned_switches = switch_names
            .iter()
            .map(|name| (*name).to_string())
            .collect();
        let graph = GraphSpec {
            audio,
            switches,
            sources: specs,
            nodes,
            sinks: follows,
        };
        // The core has the final say. It refuses cycles, and anything
        // that the checks above missed.
        if let Err(refused) = Graph::build(graph.clone()) {
            return error("", format!("the graph can't be built: {refused}"));
        }
        Ok(Plan {
            graph,
            sources,
            nodes: node_names,
            switches: planned_switches,
            sinks,
            audio: audio_names,
            managed: full.managed,
            hide: full.hide.unwrap_or_default(),
        })
    }

    /// Converts the profile to the full form, writing a preset out as
    /// the sources, node and sinks it stands for.
    ///
    /// # Errors
    ///
    /// Fails if the profile mixes the two forms, has a key or a value
    /// that its form or preset doesn't take, or leaves out a key its
    /// preset needs.
    fn into_expanded(mut self) -> Result<Self, ProfileError> {
        let has_full = !(self.source.is_empty()
            && self.node.is_empty()
            && self.switch.is_empty()
            && self.sink.is_empty()
            && self.audio.is_empty());
        let Some(preset) = self.preset else {
            for (key, present) in [
                ("primary", self.primary.is_some()),
                ("assist", self.assist.is_some()),
                ("pad", self.pad.is_some()),
                ("outputs", self.outputs.is_some()),
                ("identity", self.identity.is_some()),
                ("bluetooth", self.bluetooth.is_some()),
                ("haptics-source", self.haptics_source.is_some()),
                ("rumble", self.rumble.is_some()),
                ("assist-gyro", self.assist_gyro.is_some()),
                ("speaker", self.speaker.is_some()),
                ("microphone", self.microphone.is_some()),
            ] {
                if present {
                    return error(
                        key,
                        "this key belongs to a preset, and the profile names none",
                    );
                }
            }
            return Ok(self);
        };
        if has_full {
            return error(
                "mode",
                "a profile is a preset or names its own sources, nodes, switches, sinks and audio nodes, not both",
            );
        }
        let identity = self.identity.unwrap_or_default();
        let bluetooth = self.bluetooth.unwrap_or_default();
        let haptics_source = self.haptics_source.unwrap_or_default();
        let source = |pad: String| Source {
            pad,
            deadzone: None,
        };
        let sink = |input: String| Sink {
            input,
            identity,
            bluetooth,
            haptics_source,
        };
        let mode = match preset {
            Preset::Priority => Ok(MuxMode::Priority),
            Preset::Average => Ok(MuxMode::Average),
            Preset::Toggle => Ok(MuxMode::Toggle),
            Preset::Unicast => Err(Fanout::Unicast),
            Preset::Multicast => Err(Fanout::Multicast),
            Preset::Disguise => return self.into_disguised(identity, bluetooth, haptics_source),
        };
        match mode {
            Ok(mode) => {
                if self.pad.is_some() {
                    return error("pad", OF_ONE_PAD);
                }
                if self.outputs.is_some() {
                    return error("outputs", OF_A_DEMUX);
                }
                let (Some(primary), Some(assist)) = (self.primary.take(), self.assist.take())
                else {
                    return error("mode", "this preset needs `primary` and `assist`");
                };
                self.source.insert("primary".to_string(), source(primary));
                self.source.insert("assist".to_string(), source(assist));
                let feedback = match self.rumble.take().unwrap_or_default() {
                    // This is a mux's default: feedback goes to whatever
                    // currently reaches the output.
                    Rumble::All => None,
                    Rumble::Primary => Some(Feedback::Inputs(vec!["primary".to_string()])),
                    Rumble::Assist => Some(Feedback::Inputs(vec!["assist".to_string()])),
                    Rumble::None => Some(Feedback::Named(FeedbackName::None)),
                };
                let gyro = match self.assist_gyro.take() {
                    Some(name) if name != NO_BUTTON => {
                        if mode == MuxMode::Toggle {
                            return error(
                                "assist-gyro",
                                "in toggle the motion sensors follow the pad that has control, so there is nothing for the assist to take: leave `assist-gyro` out",
                            );
                        }
                        // Checked here so that an error names the key
                        // that the profile wrote. The check on the node
                        // made from it would name a place that isn't in
                        // the file.
                        let button = if name == ALWAYS {
                            None
                        } else {
                            gyro_button("assist-gyro", &name)?;
                            Some(name)
                        };
                        Some(GyroSpec {
                            button,
                            input: "assist".to_string(),
                        })
                    }
                    _ => None,
                };
                let node = Node {
                    mux: Some(mode),
                    inputs: vec!["primary".to_string(), "assist".to_string()],
                    feedback,
                    gyro,
                    ..Node::default()
                };
                self.node.insert("mux".to_string(), node);
                self.sink
                    .insert("virtual".to_string(), sink("mux".to_string()));
                // Each audio key becomes an audio node of its own, which
                // joins one end of the virtual pad's audio to one or
                // both of the two pads.
                for (key, choice) in [
                    ("speaker", self.speaker.take()),
                    ("microphone", self.microphone.take()),
                ] {
                    let both = vec!["primary".to_string(), "assist".to_string()];
                    let (pads, mode) = match choice.unwrap_or_default() {
                        Audio::None => continue,
                        Audio::All => (both, AudioModeName::All),
                        Audio::Primary => (vec!["primary".to_string()], AudioModeName::All),
                        Audio::Assist => (vec!["assist".to_string()], AudioModeName::All),
                        Audio::Active => (both, AudioModeName::Active),
                    };
                    let end = Some("virtual".to_string());
                    let table = AudioTable {
                        speaker: end.clone().filter(|_| key == "speaker"),
                        microphone: end.filter(|_| key == "microphone"),
                        pads,
                        mode: Some(mode),
                        ..AudioTable::default()
                    };
                    self.audio.insert(key.to_string(), table);
                }
            }
            Err(mode) => {
                for (key, present) in [
                    ("primary", self.primary.is_some()),
                    ("assist", self.assist.is_some()),
                ] {
                    if present {
                        return error(key, OF_TWO_PADS);
                    }
                }
                for (key, present) in [
                    ("rumble", self.rumble.is_some()),
                    ("speaker", self.speaker.is_some()),
                    ("microphone", self.microphone.is_some()),
                    ("haptics-source", self.haptics_source.is_some()),
                ] {
                    if present {
                        return error(
                            key,
                            "this key belongs to the priority, average, toggle and disguise presets",
                        );
                    }
                }
                if self.assist_gyro.is_some() {
                    return error("assist-gyro", OF_MOTION_TAKEN);
                }
                let Some(pad) = self.pad.take() else {
                    return error("mode", "this preset needs `pad`");
                };
                let outputs = self.outputs.take().unwrap_or(2);
                if !(1..=8).contains(&outputs) {
                    return error("outputs", "between 1 and 8 virtual pads");
                }
                // This pad has no other to outrank, so a deadzone would
                // only keep small movements from the games.
                self.source.insert(
                    "pad".to_string(),
                    Source {
                        pad,
                        deadzone: Some(0.0),
                    },
                );
                let node = Node {
                    demux: Some(mode),
                    input: Some("pad".to_string()),
                    outputs: Some(outputs),
                    ..Node::default()
                };
                self.node.insert("demux".to_string(), node);
                for output in 0..outputs {
                    self.sink
                        .insert(format!("virtual-{output}"), sink(format!("demux.{output}")));
                }
            }
        }
        self.preset = None;
        self.identity = None;
        self.bluetooth = None;
        self.haptics_source = None;
        Ok(self)
    }

    /// Converts the disguise preset to the full form: one pad, one
    /// virtual pad, and between them a mux with that pad as its only
    /// input. The mux is there so that the feedback can be switched off
    /// on it.
    ///
    /// # Errors
    ///
    /// Fails if the profile has a key or a value that a disguise
    /// doesn't take, or has no `pad`.
    fn into_disguised(
        mut self,
        identity: Identity,
        bluetooth: bool,
        haptics_source: HapticsSource,
    ) -> Result<Self, ProfileError> {
        const ONE: &str = "a disguise has one pad, so this is `all` or `none`";
        for (key, present) in [
            ("primary", self.primary.is_some()),
            ("assist", self.assist.is_some()),
        ] {
            if present {
                return error(key, OF_TWO_PADS);
            }
        }
        if self.outputs.is_some() {
            return error("outputs", OF_A_DEMUX);
        }
        if self.assist_gyro.is_some() {
            return error("assist-gyro", OF_MOTION_TAKEN);
        }
        let Some(pad) = self.pad.take() else {
            return error("mode", "this preset needs `pad`");
        };
        let feedback = match self.rumble.take().unwrap_or_default() {
            // This is a mux's default: feedback goes to whatever
            // currently reaches the output.
            Rumble::All => None,
            Rumble::None => Some(Feedback::Named(FeedbackName::None)),
            Rumble::Primary | Rumble::Assist => return error("rumble", ONE),
        };
        // This pad has no other to outrank, so a deadzone would only
        // keep small movements from the game.
        self.source.insert(
            "pad".to_string(),
            Source {
                pad,
                deadzone: Some(0.0),
            },
        );
        // A priority mux with one input selects nothing and takes no
        // button.
        let node = Node {
            mux: Some(MuxMode::Priority),
            inputs: vec!["pad".to_string()],
            feedback,
            ..Node::default()
        };
        self.node.insert("mux".to_string(), node);
        self.sink.insert(
            "virtual".to_string(),
            Sink {
                input: "mux".to_string(),
                identity,
                bluetooth,
                haptics_source,
            },
        );
        for (key, choice) in [
            ("speaker", self.speaker.take()),
            ("microphone", self.microphone.take()),
        ] {
            match choice.unwrap_or_default() {
                Audio::None => continue,
                Audio::All => {}
                Audio::Primary | Audio::Assist | Audio::Active => return error(key, ONE),
            }
            let end = Some("virtual".to_string());
            let table = AudioTable {
                speaker: end.clone().filter(|_| key == "speaker"),
                microphone: end.filter(|_| key == "microphone"),
                pads: vec!["pad".to_string()],
                mode: Some(AudioModeName::All),
                ..AudioTable::default()
            };
            self.audio.insert(key.to_string(), table);
        }
        self.preset = None;
        self.identity = None;
        self.bluetooth = None;
        self.haptics_source = None;
        Ok(self)
    }
}

/// The messages that refuse a key the profile's preset doesn't take,
/// each saying which presets the key belongs to.
const OF_TWO_PADS: &str = "this key belongs to the priority, average and toggle presets";
const OF_ONE_PAD: &str = "this key belongs to the unicast, multicast and disguise presets";
const OF_A_DEMUX: &str = "this key belongs to the unicast and multicast presets";
const OF_MOTION_TAKEN: &str = "this key belongs to the priority and average presets";

type Resolve<'a> = &'a dyn Fn(&str, &str) -> Result<Input, ProfileError>;

fn mux(
    at: &str,
    node: &Node,
    mode: MuxMode,
    layout: &Layout,
    resolve: Resolve<'_>,
    follows: bool,
    switches: &[&str],
) -> Result<NodeSpec, ProfileError> {
    for (key, present) in [
        ("input", node.input.is_some()),
        ("outputs", node.outputs.is_some()),
    ] {
        if present {
            return error(format!("{at}.{key}"), "this key belongs to a demux");
        }
    }
    // A node that follows a named switch rests when its selected pad is
    // gone. Only a toggle that hands over everything rests as a whole.
    if follows && !(mode == MuxMode::Toggle && node.rules.is_empty()) {
        return error(
            format!("{at}.switch"),
            "only a toggle that hands over everything follows a named switch: make this `mux = \"toggle\"` and leave `rules` out",
        );
    }
    if node.inputs.is_empty() {
        return error(format!("{at}.inputs"), "a mux needs inputs");
    }
    if node.inputs.len() > MAX_INPUTS {
        return error(
            format!("{at}.inputs"),
            format!("a mux has at most {MAX_INPUTS} inputs"),
        );
    }
    let mut inputs = Vec::new();
    for (index, reference) in node.inputs.iter().enumerate() {
        inputs.push(resolve(&format!("{at}.inputs[{index}]"), reference)?);
    }
    let position = |key: &str, name: &str| match node.inputs.iter().position(|input| input == name)
    {
        Some(position) => Ok(position),
        None => error(
            format!("{at}.{key}"),
            format!("`{name}` isn't one of this mux's inputs"),
        ),
    };

    let mode = match mode {
        MuxMode::Priority => Mode::Priority,
        MuxMode::Average => Mode::Average,
        MuxMode::Toggle => Mode::Toggle,
    };
    let mut config = MuxConfig::new(mode, layout);
    let rule = |kind: Kind| {
        let key = match kind {
            Kind::Stick => GroupKind::Stick,
            Kind::Trigger => GroupKind::Trigger,
            Kind::Button => GroupKind::Button,
            Kind::Hat => GroupKind::Hat,
        };
        node.rules.get(&key).map_or_else(
            || mode.rule(kind),
            |rule| match rule {
                RuleName::Owned => Rule::Owned,
                RuleName::Largest => Rule::Largest,
                RuleName::Blended => Rule::Blended,
                RuleName::Switched => Rule::Switched,
            },
        )
    };
    config.rules = layout
        .groups()
        .iter()
        .map(|(group, kind)| (*group, rule(*kind)))
        .collect();
    config.ungrouped_buttons = rule(Kind::Button);
    config.ungrouped_axes = rule(Kind::Stick);
    if let Some(engage) = node.engage {
        config.engage = engage;
    }
    if let Some(release) = node.release {
        config.release = release;
    }
    check_thresholds(at, node, &config)?;
    config.feedback = match &node.feedback {
        None | Some(Feedback::Named(FeedbackName::Active)) => MuxFeedback::Active,
        Some(Feedback::Named(FeedbackName::None)) => MuxFeedback::None,
        Some(Feedback::Inputs(names)) => {
            let mut mask = 0u32;
            for name in names {
                // An input number beyond the mask's width sets no bit.
                mask |= u32::try_from(position("feedback", name)?)
                    .ok()
                    .and_then(|input| 1u32.checked_shl(input))
                    .unwrap_or(0);
            }
            MuxFeedback::Inputs(mask)
        }
    };
    let selects = config.selects();
    config.switch = match &node.switch {
        // A toggle whose `rules` leave nothing switched doesn't get the
        // toggle's default switch, which would only keep its button from
        // the game.
        None if !selects => None,
        // The switch that this node follows belongs to the graph, so the
        // node has none of its own.
        Some(SwitchSpec::Button(_)) if follows => None,
        // A toggle's default switch is on its second input. A toggle of
        // one input has no second, so the switch is on its only input.
        None if inputs.len() == 1 => config.switch.map(|switch| Switch {
            input: Some(0),
            ..switch
        }),
        None => config.switch,
        Some(SwitchSpec::Off(false)) => None,
        Some(SwitchSpec::Off(true)) => {
            return error(
                format!("{at}.switch"),
                "name the button, or write `false` for none",
            );
        }
        Some(SwitchSpec::Button(name)) => {
            let at = format!("{at}.switch");
            let Ok(button) = button(&at, name) else {
                let buttons: Vec<&str> = button_names().collect();
                return error(
                    at,
                    if switches.is_empty() {
                        format!(
                            "no button named `{name}`; the buttons are {}",
                            buttons.join(", ")
                        )
                    } else {
                        format!(
                            "no button or switch named `{name}`; the buttons are {}, and this profile's switches are {}",
                            buttons.join(", "),
                            switches.join(", ")
                        )
                    },
                );
            };
            Some(Switch {
                input: None,
                button,
            })
        }
        Some(SwitchSpec::On {
            button: name,
            input,
        }) => Some(Switch {
            input: Some(position("switch.input", input)?),
            button: button(&format!("{at}.switch.button"), name)?,
        }),
    };
    if config.switch.is_some() && !selects {
        return error(
            format!("{at}.switch"),
            "this mux never selects an input, since none of its rules is `switched`, so a switch would only keep its button from the game: leave `switch` out, or make a rule `switched`",
        );
    }
    if let Some(gyro) = &node.gyro {
        if selects {
            return error(
                format!("{at}.gyro"),
                "this mux selects an input, and the motion sensors follow the input selected, so there is nothing to hand over: leave `gyro` out",
            );
        }
        let handed = Gyro {
            input: position("gyro.input", &gyro.input)?,
            button: gyro
                .button
                .as_deref()
                .map(|name| gyro_button(&format!("{at}.gyro.button"), name))
                .transpose()?,
        };
        config.gyro = Some(handed);
    }
    Ok(NodeSpec::Mux { inputs, config })
}

/// Checks a mux's thresholds, whether given or defaulted, by the same
/// rules as the core, so that a refusal can say which key is wrong.
fn check_thresholds(at: &str, node: &Node, config: &MuxConfig) -> Result<(), ProfileError> {
    let (engage, release) = (config.engage, config.release);
    // Written as comparisons that NaN fails, so that NaN is refused too.
    let between = |value: f32| value > 0.0 && value <= 1.0;
    if !between(engage) {
        return error(
            format!("{at}.engage"),
            "`engage` is more than 0 and at most 1: how far a control moves, from rest to all the way, before an input takes hold of it",
        );
    }
    if !between(release) {
        return error(
            format!("{at}.release"),
            "`release` is more than 0 and at most 1: at 0, an input that took hold of a control would never let go",
        );
    }
    if release > engage {
        // If the profile sets only one of the two, the error names that
        // one, because the other is the default.
        let key = if node.release.is_some() {
            "release"
        } else {
            "engage"
        };
        return error(
            format!("{at}.{key}"),
            format!(
                "`release` ({release}) is at most `engage` ({engage}): an input lets go below where it took hold"
            ),
        );
    }
    Ok(())
}

fn demux(
    at: &str,
    node: &Node,
    mode: Fanout,
    resolve: Resolve<'_>,
) -> Result<NodeSpec, ProfileError> {
    for (key, present) in [
        ("inputs", !node.inputs.is_empty()),
        ("engage", node.engage.is_some()),
        ("release", node.release.is_some()),
        ("rules", !node.rules.is_empty()),
        ("gyro", node.gyro.is_some()),
    ] {
        if present {
            return error(format!("{at}.{key}"), "this key belongs to a mux");
        }
    }
    let Some(input) = &node.input else {
        return error(format!("{at}.input"), "a demux needs an input");
    };
    let Some(outputs) = node.outputs else {
        return error(
            format!("{at}.outputs"),
            "a demux needs to know how many outputs it has",
        );
    };
    if !(1..=MAX_OUTPUTS).contains(&outputs) {
        return error(
            format!("{at}.outputs"),
            format!("a demux has between 1 and {MAX_OUTPUTS} outputs"),
        );
    }
    let mode = match mode {
        Fanout::Unicast => DemuxMode::Unicast,
        Fanout::Multicast => DemuxMode::Multicast,
    };
    let mut config = DemuxConfig::new(mode, outputs);
    config.feedback = match &node.feedback {
        None | Some(Feedback::Named(FeedbackName::Active)) => DemuxFeedback::Active,
        Some(Feedback::Named(FeedbackName::None)) => DemuxFeedback::None,
        Some(Feedback::Inputs(_)) => {
            return error(
                format!("{at}.feedback"),
                "a demux's feedback is \"active\" or \"none\"",
            );
        }
    };
    config.switch = match &node.switch {
        None => config.switch,
        Some(SwitchSpec::Off(false)) => None,
        Some(SwitchSpec::Off(true)) => {
            return error(
                format!("{at}.switch"),
                "name the button, or write `false` for none",
            );
        }
        Some(SwitchSpec::Button(_) | SwitchSpec::On { .. }) if mode == DemuxMode::Multicast => {
            return error(
                format!("{at}.switch"),
                "a multicast demux sends to every output and never selects one, so a switch would only keep its button from the games",
            );
        }
        Some(SwitchSpec::Button(name)) => Some(button(&format!("{at}.switch"), name)?),
        Some(SwitchSpec::On { .. }) => {
            return error(
                format!("{at}.switch"),
                "a demux has one input, so its switch is just the button's name",
            );
        }
    };
    Ok(NodeSpec::Demux {
        input: resolve(&format!("{at}.input"), input)?,
        config,
    })
}
