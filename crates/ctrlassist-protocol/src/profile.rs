//! The profile: a TOML file that says which pads feed which virtual pads,
//! and how.
//!
//! A profile is either a preset, whose graph is implied by its name, or
//! the full form, which names sources, nodes and sinks. Both become a
//! [`Plan`]: a graph for the core to build, and what each of its sources
//! and sinks is to be.
//!
//! A profile is a user's file and is checked as one. Every problem is
//! reported with where it is, in the file's own terms.

#![warn(
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::string_slice,
    clippy::cast_possible_truncation
)]

use std::collections::BTreeMap;

use ctrlassist_core::{
    AudioEnd, AudioMode, AudioSpec, AudioSwitch, Control, DemuxConfig, DemuxFeedback, DemuxMode,
    Graph, GraphSpec, Input, Kind, Layout, MAX_AUDIO, MAX_INPUTS, MAX_NODES, MAX_OUTPUTS,
    MAX_SINKS, MAX_SOURCES, Mode, MuxConfig, MuxFeedback, NamedSwitch, NodeId, NodeSpec, Rule,
    SinkId, SourceId, SourceSpec, Switch, gamepad,
};
use serde::{Deserialize, Serialize};

/// The schema version this build reads and writes.
pub const SCHEMA: u32 = 1;

/// The deadzone a source has unless it says otherwise.
const DEADZONE: f32 = 0.1;

/// A profile as written.
#[derive(Clone, PartialEq, Debug, Default, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
pub struct Profile {
    /// The schema version the file was written for.
    #[serde(default = "schema")]
    pub schema: u32,
    /// Whether the daemon manages when this profile runs: it starts a
    /// managed one once the daemon is up and its pads are connected.
    /// One that isn't is started by hand.
    #[serde(default)]
    pub managed: bool,

    /// The preset, for a profile in the short form: the mode its pads
    /// and virtual pads are arranged in, which the file writes as `mode`.
    #[serde(default, rename = "mode")]
    pub preset: Option<Preset>,
    /// A mux preset's first pad.
    #[serde(default)]
    pub primary: Option<String>,
    /// A mux preset's second pad, which outranks the first.
    #[serde(default)]
    pub assist: Option<String>,
    /// A demux preset's pad, or a disguise's.
    #[serde(default)]
    pub pad: Option<String>,
    /// How many virtual pads a demux preset makes.
    #[serde(default)]
    pub outputs: Option<usize>,
    /// What a preset's virtual pads present themselves as.
    #[serde(default)]
    pub identity: Option<Identity>,
    /// Who feels what a game rumbles, for a mux preset or a disguise.
    #[serde(default)]
    pub rumble: Option<Rumble>,
    /// The assist's button that hands their motion sensors to the
    /// virtual pad while it is held, for the priority and average
    /// presets: a button's name, or `none`, which leaving it out means
    /// too.
    #[serde(default)]
    pub assist_gyro: Option<String>,
    /// Which pads' speakers the virtual pad of a mux preset or a disguise
    /// sounds from; none if it isn't written, and the virtual pad then
    /// has no sound.
    #[serde(default)]
    pub speaker: Option<Audio>,
    /// Whose microphones the virtual pad of a mux preset or a disguise
    /// hears; none if it isn't written.
    #[serde(default)]
    pub microphone: Option<Audio>,
    /// How the setup's pads are kept from games.
    #[serde(default)]
    pub hide: Option<Hide>,

    /// The pads, by name, for a profile in the full form.
    #[serde(default)]
    pub source: BTreeMap<String, Source>,
    /// The nodes, by name.
    #[serde(default)]
    pub node: BTreeMap<String, Node>,
    /// The named switches: each is followed by the nodes whose `switch`
    /// is its name.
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

/// A switch with a name of its own, in the full form: the toggles that
/// follow it hand over together, at one press of its button on any of
/// their pads, and no virtual pad sees that button.
#[derive(Clone, PartialEq, Eq, Debug, Default, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
pub struct NamedSwitchTable {
    /// The button that raises it: a button's name, and the Mode button
    /// if it isn't written.
    #[serde(default)]
    pub button: Option<String>,
}

/// Which of a preset's pads a virtual pad's sound reaches, or whose
/// microphones it hears. A disguise, of one pad, takes `all` or `none`.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Audio {
    /// No pad: the virtual pad has no such end, as a preset that doesn't
    /// say has none.
    #[default]
    None,
    /// Every pad of the profile.
    All,
    /// The primary alone.
    Primary,
    /// The assist alone.
    Assist,
    /// Whoever a game's rumble reaches: the pad a toggle has handed the
    /// controls to, and both where nobody is selected.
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

    /// The choice as a profile writes it.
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
/// through a profile; this says where it goes.
#[derive(Clone, PartialEq, Eq, Debug, Default, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
pub struct AudioTable {
    /// The virtual pad whose sound this sends out to the pads: what a
    /// game plays, to a pad's speaker or the headphones plugged into it.
    /// A table has this or `microphone`.
    #[serde(default)]
    pub speaker: Option<String>,
    /// The virtual pad that hears the pads through this: a pad's
    /// microphone, or a plugged headset's.
    #[serde(default)]
    pub microphone: Option<String>,
    /// The pads, by their sources' names.
    #[serde(default)]
    pub pads: Vec<String>,
    /// Which of them are joined; all of them if it isn't written.
    #[serde(default)]
    pub mode: Option<AudioModeName>,
    /// The button that joins a pad while that pad holds it, for the
    /// `held` mode. No virtual pad sees it.
    #[serde(default)]
    pub button: Option<String>,
    /// What moves the selection, for the `selected` mode: a button's
    /// name, on any of the pads; a table of `button` and `input`, for one
    /// pad's; the name of one of the profile's named switches, to select
    /// with the toggles that follow it; or `false`, which leaving it out
    /// means too, for a client alone.
    #[serde(default)]
    pub switch: Option<SwitchSpec>,
}

/// Which of its pads an audio node joins.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum AudioModeName {
    /// Every one.
    #[default]
    All,
    /// The one its switch last selected.
    Selected,
    /// The ones the virtual pad's feedback goes to.
    Active,
    /// The ones holding the table's `button`.
    Held,
}

/// Who feels what a game rumbles, in a preset of two pads or of one as
/// one virtual pad, which takes `all` or `none`.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Rumble {
    /// Every pad: whoever reaches the virtual pad.
    #[default]
    All,
    /// The primary alone.
    Primary,
    /// The assist alone.
    Assist,
    /// No pad: what a game rumbles is felt by nobody.
    None,
}

impl Rumble {
    /// Every choice, in the order a menu lists them.
    pub const ALL: [Self; 4] = [Self::All, Self::Primary, Self::Assist, Self::None];

    /// The choice as a profile writes it.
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

/// How a setup's pads are kept from games while it runs, so that a game
/// reads the virtual pad and not the pads behind it.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Hide {
    /// As well as can be: taken away by the hiding service, or grabbed
    /// where that isn't there.
    #[default]
    Full,
    /// Grabbed only, which hides a pad from most games and not from a
    /// program that reads it some other way.
    Grab,
    /// Not at all: games see the pads beside the virtual pad.
    None,
}

impl Hide {
    /// Every choice, in the order a menu lists them.
    pub const ALL: [Self; 3] = [Self::Full, Self::Grab, Self::None];

    /// The choice as a profile writes it.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Full => "full",
            Self::Grab => "grab",
            Self::None => "none",
        }
    }
}

/// The name of the profile a daemon always keeps: made where there is
/// none, never deleted. It is the one the tray is quickest to.
pub const DEFAULT: &str = "default";

/// The default profile as a daemon makes it: the first preset, with its
/// pads still to choose.
pub const DEFAULT_TOML: &str = "mode = \"priority\"\n";

/// The profiles whose graph is implied by a name.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Preset {
    /// Two pads as one; the assist overrides what it touches.
    Priority,
    /// Two pads as one; sticks and triggers blend.
    Average,
    /// Two pads as one, one at a time, handed over by a button.
    Toggle,
    /// One pad as several, one at a time.
    Unicast,
    /// One pad as several, all at once.
    Multicast,
    /// One pad as one virtual pad, which says it is what the profile asks.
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

    /// The preset's name, as a profile writes it.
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
    /// A pad that claims to be nothing else.
    #[default]
    Generic,
    /// An Xbox pad.
    Xbox,
    /// A DualSense, through uhid and the kernel's PlayStation driver.
    #[serde(rename = "dualsense")]
    DualSense,
    /// A Steam Controller (2026), for what reads one as Steam does.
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

    /// The identity's name, as a profile writes it.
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
    /// Which pad; see [`PadRef`].
    pub pad: String,
    /// Sticks resting inside this are read as at rest. At least 0 and
    /// less than 1.
    #[serde(default)]
    pub deadzone: Option<f32>,
}

/// A node in the full form: a mux or a demux, by which key it has.
#[derive(Clone, PartialEq, Debug, Default, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
pub struct Node {
    /// The mode, for a mux.
    #[serde(default)]
    pub mux: Option<MuxMode>,
    /// The mode, for a demux.
    #[serde(default)]
    pub demux: Option<Fanout>,
    /// A mux's inputs. Later inputs outrank earlier ones.
    #[serde(default)]
    pub inputs: Vec<String>,
    /// A demux's input.
    #[serde(default)]
    pub input: Option<String>,
    /// How many outputs a demux has.
    #[serde(default)]
    pub outputs: Option<usize>,
    /// A mux input becomes active on a group at or above this.
    #[serde(default)]
    pub engage: Option<f32>,
    /// An active mux input stops being active on a group below this.
    #[serde(default)]
    pub release: Option<f32>,
    /// A mux's rule for a kind of group, where it differs from its mode's.
    #[serde(default)]
    pub rules: BTreeMap<GroupKind, RuleName>,
    /// Where feedback goes: `"active"`, `"none"`, or for a mux a list of
    /// its inputs.
    #[serde(default)]
    pub feedback: Option<Feedback>,
    /// The button that switches the node: a button's name, or `false` for
    /// none. A mux may say whose button it is with a table. A toggle may
    /// name one of the profile's named switches instead, and follow it.
    #[serde(default)]
    pub switch: Option<SwitchSpec>,
    /// A mux's button that hands motion over: while the input named
    /// holds it, the motion sensors are that input's.
    #[serde(default)]
    pub gyro: Option<GyroSpec>,
}

/// The button that hands a mux's motion to one of its inputs.
#[derive(Clone, PartialEq, Eq, Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
pub struct GyroSpec {
    /// The button.
    pub button: String,
    /// The input whose button it is, and whose motion it hands over.
    pub input: String,
}

/// A mux's modes.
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

/// A demux's modes.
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
    /// `"active"` or `"none"`.
    Named(FeedbackName),
    /// A mux's inputs, by the names they have in `inputs`.
    Inputs(Vec<String>),
}

/// The named feedback settings.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum FeedbackName {
    /// To whatever currently reaches the output.
    Active,
    /// Nowhere.
    None,
}

/// What switches a node.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum SwitchSpec {
    /// `false`: no button; only a client can switch it.
    Off(bool),
    /// A button, on any input.
    Button(String),
    /// A button on one of a mux's inputs.
    On {
        /// The button.
        button: String,
        /// The input whose button it is.
        input: String,
    },
}

// Read by hand, by which form the value has. A derived untagged read
// tries each form in turn and says only that none matched; this one
// names a table's stray key, as every other table's read does.
impl<'de> Deserialize<'de> for SwitchSpec {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        /// The table form.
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
    /// The source or node output it follows.
    pub input: String,
    /// What it presents itself as.
    #[serde(default)]
    pub identity: Identity,
}

/// Which pad a source is.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum PadRef {
    /// One pad, by the name it is known by across reconnects, such as
    /// `address:0a:1b:2c:3d:4e:14`.
    Exact(String),
    /// Any pad of a model, by vendor and product.
    Model(u16, u16),
}

/// Whether `text` is twelve hex digits and nothing else: a MAC address
/// written without its colons, almost always, which no pad's driver gives
/// as its address.
#[must_use]
pub fn is_bare_mac(text: &str) -> bool {
    text.len() == 12 && text.bytes().all(|byte| byte.is_ascii_hexdigit())
}

impl PadRef {
    /// Reads a pad reference: a bare address, one of the `address:`,
    /// `serial:`, `port:` or `model:` names a pad is known by, or
    /// `model:<vendor>:<product>` for any pad of that model. An address
    /// is a MAC address, taken in either case, or else what a pad's driver
    /// gives as its own address, letters and digits kept as written, but
    /// for [twelve hex digits](is_bare_mac), which are refused.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        // Four hex digits; `from_str_radix` alone would take a sign.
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
        // What a pad's driver gives as its own address and is no MAC
        // address: a Steam Controller's is its serial number, the same on
        // every transport. Letters and digits, kept as written.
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
                // The numbers as the device crate writes them, in
                // lowercase, so that one written in capitals matches; the
                // serial, port or name after them is the pad's own, kept
                // as written.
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

    /// Whether `exact`, a pad's name as [`parse`](Self::parse) gives it,
    /// is the pad known as `id`: the same, or for an address the same in
    /// either case, so that a serial typed in other capitals than its
    /// pad's driver gives it is that pad's.
    #[must_use]
    pub fn names(exact: &str, id: &str) -> bool {
        exact == id
            || matches!(
                (exact.strip_prefix("address:"), id.strip_prefix("address:")),
                (Some(written), Some(known)) if written.eq_ignore_ascii_case(known)
            )
    }

    /// Whether a connected pad is the one meant, given the name it is
    /// known by and its vendor and product.
    #[must_use]
    pub fn matches(&self, id: &str, vendor: u16, product: u16) -> bool {
        match self {
            Self::Exact(exact) => Self::names(exact, id),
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
    /// Where, in the file's own terms, such as `node.second.inputs[1]`.
    /// Empty for a problem with the file as a whole.
    pub at: String,
    /// What.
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
    /// Its name in the profile.
    pub name: String,
    /// Which pad it is.
    pub pad: PadRef,
}

/// A virtual pad in a plan.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct PlannedSink {
    /// Its name in the profile.
    pub name: String,
    /// What it presents itself as.
    pub identity: Identity,
}

/// A profile worked out: the graph, and what each numbered source, node
/// and sink in it is.
#[derive(Clone, PartialEq, Debug)]
pub struct Plan {
    /// The graph, which is known to build.
    pub graph: GraphSpec,
    /// The pads, by source number.
    pub sources: Vec<PlannedSource>,
    /// The nodes' names, by node number.
    pub nodes: Vec<String>,
    /// The named switches' names, by their place in the graph's.
    pub switches: Vec<String>,
    /// The virtual pads, by sink number.
    pub sinks: Vec<PlannedSink>,
    /// The audio nodes' names, by their place in the graph's.
    pub audio: Vec<String>,
    /// Whether to start it without being asked.
    pub managed: bool,
    /// How its pads are kept from games.
    pub hide: Hide,
}

/// Button names, as profiles write them. The back buttons are in SDL's
/// order: upper right, upper left, lower right, lower left. Capacitive
/// touch is none of them: a hand resting on a pad is no button to press,
/// and is named only for what hands the motion over ([`TOUCHES`]).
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
/// `gyro` take: a thumb resting on a stick or a hand on a grip, as a
/// Steam Controller senses them, hands the motion over while it rests
/// there, and goes out with it.
const TOUCHES: [(&str, Control); 4] = [
    ("left-stick-touch", gamepad::LEFT_STICK_TOUCH),
    ("right-stick-touch", gamepad::RIGHT_STICK_TOUCH),
    ("left-grip-touch", gamepad::LEFT_GRIP_TOUCH),
    ("right-grip-touch", gamepad::RIGHT_GRIP_TOUCH),
];

/// What `assist-gyro` says for no button, as leaving it out does.
pub const NO_BUTTON: &str = "none";

/// The buttons' names, as profiles write them.
pub fn button_names() -> impl Iterator<Item = &'static str> {
    BUTTONS.iter().map(|(name, _)| *name)
}

/// The names of what can hand the motion over: every button, then the
/// capacitive touches.
pub fn gyro_button_names() -> impl Iterator<Item = &'static str> {
    BUTTONS.iter().chain(&TOUCHES).map(|(name, _)| *name)
}

/// The button or touch `name` that hands the motion over.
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

/// A name a source, node or sink may have: what can be written as a bare
/// TOML key and can't be mistaken for a node's numbered output.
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

/// Whether `name` can name a profile: what a source, node or sink may be
/// called, so 1 to 32 lowercase letters, digits and hyphens. A profile's
/// name is its file's and its key's, so nothing else is let through.
#[must_use]
pub fn is_name(name: &str) -> bool {
    check_name("", name).is_ok()
}

impl Profile {
    /// Reads a profile from TOML and works it out, as a daemon does
    /// before it keeps one.
    ///
    /// # Errors
    ///
    /// Fails as [`from_toml`](Self::from_toml) and [`plan`](Self::plan)
    /// do.
    pub fn check(text: &str) -> Result<Plan, ProfileError> {
        Self::from_toml(text)?.plan()
    }

    /// The pads a preset still wants chosen, by their keys, where that
    /// is all `text` lacks to be a profile: it can be kept, and shown
    /// with its pads to choose, but not run. Empty for a profile that
    /// lacks nothing, and for one that is wrong some other way.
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
        // With a pad of its own in each place, is it a profile?
        for (number, key) in (1_usize..).zip(&wanted) {
            let stand_in = format!("model:0000:{number:04x}");
            table.insert(key.clone(), toml::Value::String(stand_in));
        }
        if wanted.is_empty() || Self::check(&table.to_string()).is_err() {
            return Vec::new();
        }
        wanted
    }

    /// Reads a profile from TOML.
    ///
    /// # Errors
    ///
    /// Fails if the text isn't TOML, has a key the schema doesn't, or was
    /// written for a newer schema. What the profile then means is checked
    /// by [`plan`](Self::plan).
    pub fn from_toml(text: &str) -> Result<Self, ProfileError> {
        // The schema first: a file for a newer one may well have a key
        // this version doesn't know, which the strict read below would
        // name in place of the reason.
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
            // The line, where the parser knows it; its message already
            // names the key.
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

    /// Works the profile out into a graph and what its parts are.
    ///
    /// # Errors
    ///
    /// Fails, saying where, if the profile mixes the two forms, leaves
    /// out something its form needs, names something that isn't there, or
    /// describes a graph that can't be built.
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
            // One pad is one source: a setup takes each pad once. Two
            // sources of one model are two pads of it.
            let twice = matches!(pad, PadRef::Exact(_))
                .then(|| {
                    sources
                        .iter()
                        .find(|other: &&PlannedSource| match (&other.pad, &pad) {
                            (PadRef::Exact(one), PadRef::Exact(two)) => PadRef::names(one, two),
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
            // Written so that a value that isn't a number fails.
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

        // What a reference such as `helper` or `share.1` means.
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

        // The named switch a node follows: the one its `switch` names.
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
            });
        }
        if sinks.is_empty() {
            return error("sink", "a profile needs at least one virtual pad");
        }
        if sources.is_empty() {
            return error("source", "a profile needs at least one pad");
        }

        // The audio nodes: which pads each end of a virtual pad's audio
        // is joined to. The named switch one follows is the one its
        // `switch` names, as a toggle's is.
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

        // The named switches, and the buttons each takes from which pads.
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
            // The audio nodes that follow it, which select with the rest.
            let voices: Vec<(&AudioSpec, &str)> = audio
                .iter()
                .zip(&audio_names)
                .filter(|(spec, _)| spec.switch == Some(AudioSwitch::Named(index)))
                .map(|(spec, name)| (spec, name.as_str()))
                .collect();
            // A follower is a mux: a demux that named a switch was
            // refused as the nodes were made.
            let inputs = |node: usize| match nodes.get(node) {
                Some(NodeSpec::Mux { inputs, .. }) => inputs.as_slice(),
                Some(NodeSpec::Demux { .. }) | None => &[],
            };
            // How many choices the switch has, by its first follower.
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
        // An audio node's own button is taken the same way: its switch's,
        // or the one held, from each pad it is read from.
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
        // A named switch's button is taken from its pads wherever they
        // are read, so a node's own button there would never be pressed.
        for (node, spec) in node_names.iter().zip(&nodes) {
            let own: Vec<(Input, Control)> = match spec {
                NodeSpec::Mux { inputs, config } => config
                    .switch
                    .iter()
                    .chain(&config.gyro)
                    .flat_map(|own| {
                        inputs
                            .iter()
                            .enumerate()
                            .filter(|(index, _)| own.input.is_none_or(|input| input == *index))
                            .map(|(_, input)| (*input, own.button))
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
        // The core has the last word: cycles, and anything missed above.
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

    /// The profile in the full form: a preset written out as the sources,
    /// node and sinks it stands for.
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
        let source = |pad: String| Source {
            pad,
            deadzone: None,
        };
        let sink = |input: String| Sink { input, identity };
        let mode = match preset {
            Preset::Priority => Ok(MuxMode::Priority),
            Preset::Average => Ok(MuxMode::Average),
            Preset::Toggle => Ok(MuxMode::Toggle),
            Preset::Unicast => Err(Fanout::Unicast),
            Preset::Multicast => Err(Fanout::Multicast),
            Preset::Disguise => return self.into_disguised(identity),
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
                    // A mux's own default: whoever reaches the output.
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
                        // Where the profile wrote it, before the node it
                        // becomes says where it never was.
                        gyro_button("assist-gyro", &name)?;
                        Some(GyroSpec {
                            button: name,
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
                // The audio, each key a node of its own: the virtual
                // pad's end, and which of the two pads it is joined to.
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
                // With nobody to outrank, a deadzone would only keep small
                // movements from the games.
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
        Ok(self)
    }

    /// The disguise preset as the full form: one pad, a mux of that one
    /// input, there for the feedback to be switched off on, and one
    /// virtual pad.
    fn into_disguised(mut self, identity: Identity) -> Result<Self, ProfileError> {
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
            // A mux's own default: whoever reaches the output.
            Rumble::All => None,
            Rumble::None => Some(Feedback::Named(FeedbackName::None)),
            Rumble::Primary | Rumble::Assist => return error("rumble", ONE),
        };
        // With nobody to outrank, a deadzone would only keep small
        // movements from the game.
        self.source.insert(
            "pad".to_string(),
            Source {
                pad,
                deadzone: Some(0.0),
            },
        );
        // A priority of one input selects nothing and takes no button.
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
        Ok(self)
    }
}

/// Where a key that isn't a preset's belongs, as its refusal says.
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
    // With its selected pad gone, a node that follows a named switch
    // rests, which only a toggle that hands over everything does whole.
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
    thresholds(at, node, &config)?;
    config.feedback = match &node.feedback {
        None | Some(Feedback::Named(FeedbackName::Active)) => MuxFeedback::Active,
        Some(Feedback::Named(FeedbackName::None)) => MuxFeedback::None,
        Some(Feedback::Inputs(names)) => {
            let mut mask = 0u32;
            for name in names {
                // An input past a mask's bits is no bit of it.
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
        // A toggle whose `rules` leave nothing switched doesn't take
        // the toggle's own switch: it would only keep the button from
        // the game.
        None if !selects => None,
        // The switch it follows is the graph's, and it has none itself.
        Some(SwitchSpec::Button(_)) if follows => None,
        // A toggle's own switch is on its second input, and a toggle of
        // one input has none: its only input's, then.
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
                "this mux selects an input, and the motion sensors follow the input selected, so there is nothing for a button to hand over: leave `gyro` out",
            );
        }
        let handed = Switch {
            input: Some(position("gyro.input", &gyro.input)?),
            button: gyro_button(&format!("{at}.gyro.button"), &gyro.button)?,
        };
        config.gyro = Some(handed);
    }
    Ok(NodeSpec::Mux { inputs, config })
}

/// Checks a mux's thresholds, as given or as defaulted, as the core
/// would, so that a refusal says which key is wrong.
fn thresholds(at: &str, node: &Node, config: &MuxConfig) -> Result<(), ProfileError> {
    let (engage, release) = (config.engage, config.release);
    // Written so that a value that isn't a number fails.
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
        // The one written, where only one is: the other is the default.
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
