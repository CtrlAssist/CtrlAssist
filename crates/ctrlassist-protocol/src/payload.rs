//! What the daemon publishes as state.

use ctrlassist_core::{Control, PadState, gamepad};
use serde::{Deserialize, Serialize};

/// The daemon's own state, published on [`keys::daemon`](crate::keys::daemon).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Daemon {
    /// The daemon's release.
    pub version: String,
    /// Whether the kernel granted the input thread real-time scheduling.
    /// Without it, latency under load is not dependable.
    pub realtime: bool,
    /// How the pads of a running setup are kept from games.
    pub hiding: Hiding,
    /// The directory it keeps the user's files in, the profiles among
    /// them, for a client that offers to show it. Empty from a daemon
    /// that doesn't say.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub config: String,
    /// The hiding service's release, while the daemon finds it there,
    /// asked on every connection: the daemon is its only client, so only
    /// the daemon can say. None while it isn't there.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hider_version: Option<String>,
    /// How the audio of the setups is.
    pub audio: Audio,
}

/// How the audio of the running setups is: their virtual pads' speakers
/// and microphones, which are PipeWire's to carry.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "kebab-case", tag = "state")]
#[non_exhaustive]
pub enum Audio {
    /// No setup wants any, so none is looked for.
    Idle,
    /// PipeWire carries it.
    On,
    /// There is none. The setups run without: their controls never wait on
    /// sound.
    Off {
        /// Why.
        reason: String,
    },
}

/// How the pads of a running setup are kept from games.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
#[non_exhaustive]
pub enum Hiding {
    /// The hiding service makes them absent: nothing but the daemon can
    /// open them.
    Service,
    /// The hiding service isn't there, so each is grabbed: programs that
    /// read its event or joystick node hear nothing, but one that reads
    /// it some other way, as Steam reads a PlayStation pad or a Steam
    /// Controller, still sees it. A Steam Controller in a setup is held
    /// by its raw node whichever this is, and the hiding service takes it
    /// only on its cable.
    Grab,
    /// The daemon has just started and is still finding out whether the
    /// hiding service is there, which it does without holding up its
    /// start. A setup that starts meanwhile waits, as it starts, for the
    /// answer, and is then hidden or grabbed as for either of the others.
    Looking,
}

impl Hiding {
    /// The mechanism as it travels on the wire, and as it is shown.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Service => "service",
            Self::Grab => "grab",
            Self::Looking => "looking",
        }
    }
}

/// What a client says it is, in its liveliness token.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum ClientKind {
    /// The system tray.
    Tray,
    /// The settings window.
    Gui,
    /// The terminal interface.
    Tui,
}

impl ClientKind {
    /// The kind's word, as its token's key has it.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Tray => "tray",
            Self::Gui => "gui",
            Self::Tui => "tui",
        }
    }
}

/// A running client, as its liveliness token says it: its key is
/// [`keys::client_alive`](crate::keys::client_alive) of these.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Client {
    /// What it is: a [`ClientKind`]'s word, or one a later release has.
    pub kind: String,
    /// Which one of that kind: the id of its session on the daemon's
    /// socket, another for each daemon it has seen.
    pub instance: String,
    /// The version it runs.
    pub version: String,
}

impl Client {
    /// The client whose token `key` is, if it is one's.
    #[must_use]
    pub fn from_key(key: &str) -> Option<Self> {
        let (kind, instance, version) = crate::keys::parse_client_alive(key)?;
        Some(Self {
            kind: kind.to_string(),
            instance: instance.to_string(),
            version: version.to_string(),
        })
    }
}

impl Audio {
    /// The word for it on the wire, and as it is shown.
    #[must_use]
    pub const fn as_str(&self) -> &'static str {
        match self {
            Self::Idle => "idle",
            Self::On => "on",
            Self::Off { .. } => "off",
        }
    }
}

/// A pad the daemon knows: one connected now, or one it remembers. Its
/// key is [`keys::pad`](crate::keys::pad) of
/// [`keys::pad_id`](crate::keys::pad_id) of `id`.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Pad {
    /// What the pad is known by across reconnects, as a profile names
    /// it: `address:…`, `serial:…`, `port:…` or `model:…`.
    pub id: String,
    /// The pad's own name.
    pub name: String,
    /// Its vendor number.
    pub vendor: u16,
    /// Its product number.
    pub product: u16,
    /// Whether it is connected now.
    pub connected: bool,
    /// Whether it is hidden from games.
    pub hidden: bool,
    /// Whether it is connected and closed to the daemon's user: another
    /// user's, a stream's of theirs among them. No setup can use it, and
    /// a profile that starts by itself doesn't start for it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub closed: bool,
    /// The setup that uses it, if one does.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub setup: Option<String>,
    /// Whether it can rumble now, and so be buzzed by `identify`; absent
    /// when the daemon couldn't tell. A [Steam
    /// Controller](Self::is_steam_controller) is rumbled through its raw
    /// node while a setup holds it, and so can then, whatever its kernel
    /// driver has; free, it can only where its driver has force feedback.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rumble: Option<bool>,
    /// Whether `identify` has anything to tell it by now: its buzz, its
    /// lights or its speaker.
    pub identify: bool,
    /// The bus it is connected on now, as the kernel numbers them: 3 is
    /// USB, 5 Bluetooth. Absent while it isn't connected.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bus: Option<u16>,
    /// Its battery, as the kernel's driver last said it: nothing for a
    /// pad that has none, that isn't connected, or whose driver hasn't
    /// read it yet.
    pub battery: Option<Battery>,
}

/// A pad's battery.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub struct Battery {
    /// How full it is, 0 to 100. A driver may say it coarsely: a
    /// DualSense's goes in tens.
    pub percent: u8,
    /// What it is doing.
    pub state: BatteryState,
}

impl Battery {
    /// The level a battery icon shows it by, a ten from 0 to 100, as KDE
    /// Plasma picks one (`BatteryIcon.qml` in plasma-workspace): the
    /// nearest ten, a half going up, but for 5 and under, which is the
    /// empty one. A DualSense says its level as a ten and five more, so
    /// its 15 is shown as 20 and its 95 as full.
    #[must_use]
    pub fn icon_level(&self) -> u8 {
        match self.percent {
            0..=5 => 0,
            95.. => 100,
            percent => (percent.saturating_add(5) / 10).saturating_mul(10),
        }
    }

    /// Whether its icon carries the mark of a charger: charging, or full
    /// on one.
    #[must_use]
    pub fn icon_charging(&self) -> bool {
        matches!(self.state, BatteryState::Charging | BatteryState::Full)
    }
}

/// A battery in words, as the command and the terminal interface say
/// one: its level, and what it is doing where it is on a charger; "65%",
/// "25%, charging", "100%, full", "60%, not charging". The window says
/// the same in whatever language it is in.
impl std::fmt::Display for Battery {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}%", self.percent)?;
        match self.state {
            BatteryState::Charging => f.write_str(", charging"),
            BatteryState::Full => f.write_str(", full"),
            BatteryState::NotCharging => f.write_str(", not charging"),
            BatteryState::Discharging => Ok(()),
        }
    }
}

/// What a pad's battery is doing.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
#[non_exhaustive]
pub enum BatteryState {
    /// The pad runs on it.
    Discharging,
    /// It is being charged.
    Charging,
    /// It is full, and the pad is on a charger.
    Full,
    /// The pad is on a charger that isn't charging it: too hot or too
    /// cold, or the charger gives too little.
    NotCharging,
}

impl Pad {
    /// Whether it is a Steam Controller (2026), on any of its transports:
    /// a pad the daemon reads through its raw node, holds rather than
    /// hides, and can't leave visible to games in a setup.
    #[must_use]
    pub const fn is_steam_controller(&self) -> bool {
        is_steam_controller(self.vendor, self.product)
    }
}

/// Whether `vendor` and `product` are a Steam Controller's (2026): on a
/// cable, over Bluetooth, behind the Puck, or behind a Steam Machine's
/// receiver. The device crate has the same list, which the daemon's
/// tests hold this one to.
#[must_use]
pub const fn is_steam_controller(vendor: u16, product: u16) -> bool {
    vendor == 0x28de && matches!(product, 0x1302..=0x1305)
}

/// Whether `vendor` and `product` are a PlayStation pad's, shaped as
/// one and drawn as one by the window: a DualSense or a DualSense Edge,
/// either model of the DualShock 4, or Sony's USB wireless adapter for
/// a DualShock 4. The device crate reads and writes the raw node of only
/// some of these, by a list of its own that the daemon's tests hold to
/// be a part of this one.
#[must_use]
pub const fn is_playstation(vendor: u16, product: u16) -> bool {
    vendor == 0x054c && matches!(product, 0x0ce6 | 0x0df2 | 0x05c4 | 0x09cc | 0x0ba0)
}

/// A profile the daemon keeps. Its key is
/// [`keys::profile`](crate::keys::profile) of `name`.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Profile {
    /// The profile's name.
    pub name: String,
    /// The profile, as the TOML it was written as.
    pub toml: String,
    /// What is wrong with it, if anything: a profile the daemon accepted
    /// has nothing wrong, but a file on disk may have been changed since,
    /// or written for a later release.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub problem: Option<Problem>,
    /// The pads it still wants chosen, by their keys, where that is all
    /// it lacks: it isn't wrong, and it can't run yet.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unset: Vec<String>,
}

/// What is wrong with a profile, and where.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Problem {
    /// Where, in the file's own terms, such as `node.second.inputs[1]`
    /// or `line 3`. Empty for a problem with the file as a whole.
    pub at: String,
    /// What.
    pub message: String,
}

impl From<crate::profile::ProfileError> for Problem {
    fn from(error: crate::profile::ProfileError) -> Self {
        Self {
            at: error.at,
            message: error.problem,
        }
    }
}

impl std::fmt::Display for Problem {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if self.at.is_empty() {
            f.write_str(&self.message)
        } else {
            write!(f, "{}: {}", self.at, self.message)
        }
    }
}

/// A setup: a profile being run. Its key is
/// [`keys::setup`](crate::keys::setup) of `name`, published from when it
/// is asked for until it is stopped.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Setup {
    /// The setup's name: the profile it runs.
    pub name: String,
    /// Which of the daemon's starts this is: a number the daemon gives
    /// each setup it starts afresh, never twice while it runs, and that
    /// stays the same through a change the setup takes as it runs. A
    /// setup seen with another number than the last seen under its name
    /// was stopped and started again since, and has new virtual pads. 0
    /// from a daemon too old to say.
    #[serde(default)]
    pub start: u32,
    /// Where it is in its life.
    pub phase: Phase,
    /// Why it failed, for a person to read; or, while it is held, why a
    /// pad of it was refused as it came back. Absent otherwise.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    /// Its pads, in the order of their names in the profile.
    pub sources: Vec<SetupSource>,
    /// Its virtual pads, in the order of their names in the profile.
    pub sinks: Vec<SetupSink>,
    /// Its nodes that select one input or one output, and which each has
    /// selected. A node that blends its inputs, or sends to every output,
    /// isn't listed.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub nodes: Vec<SetupNode>,
    /// Whether the profile as it is kept now is another than the one
    /// this setup runs, or is gone: an `update` would change something,
    /// or be refused for want of a profile.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub stale: bool,
}

impl Setup {
    /// Whether any of its virtual pads has its audio joined to a pad now,
    /// whether or not there is anything to carry it.
    #[must_use]
    pub fn has_audio(&self) -> bool {
        self.sinks.iter().any(|sink| {
            !(sink.speakers.is_empty() && sink.microphones.is_empty() && sink.haptics.is_empty())
        })
    }

    /// The setup's parts whose pad, one of `pads`, a game may see beside a
    /// virtual pad: a PlayStation pad that is there and not hidden, where
    /// a virtual pad is a DualSense. A game that speaks to a DualSense by
    /// its raw node, which a grab doesn't close, then has each press from
    /// both, and can stall at it. None until the setup runs, when its pads
    /// have been hidden or not.
    pub fn sources_seen_twice<'a>(
        &'a self,
        pads: &'a [Pad],
    ) -> impl Iterator<Item = &'a SetupSource> {
        const SONY: u16 = 0x054c;
        let doubled = matches!(self.phase, Phase::Running | Phase::Held)
            && self
                .sinks
                .iter()
                .any(|sink| sink.identity == crate::profile::Identity::DualSense.as_str());
        self.sources.iter().filter(move |source| {
            doubled
                && source.present
                && pads.iter().any(|pad| {
                    source.pad.as_ref() == Some(&pad.id) && pad.vendor == SONY && !pad.hidden
                })
        })
    }
}

/// A node of a setup that selects: a mux that follows its switch, or a
/// demux that sends to one output at a time.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct SetupNode {
    /// Its name in the profile.
    pub name: String,
    /// What it selects between, in order: a mux's inputs by the names the
    /// profile gives them, a demux's outputs by number.
    pub choices: Vec<String>,
    /// Which of them is selected, as a place in `choices`.
    pub selected: usize,
}

/// Where a setup is in its life.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
#[non_exhaustive]
pub enum Phase {
    /// Its pads are being opened and its virtual pads made.
    Starting,
    /// Every pad it needs is there.
    Running,
    /// A pad it needs is missing: the virtual pads stay, the missing pad
    /// reads as at rest, and the rest carries on.
    Held,
    /// It couldn't start, or stopped working; `reason` says why. Its
    /// virtual pads are gone. It stays listed until it is stopped.
    Failed,
}

impl Phase {
    /// The phase as it travels on the wire, and as it is shown.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Starting => "starting",
            Self::Running => "running",
            Self::Held => "held",
            Self::Failed => "failed",
        }
    }
}

/// One of a setup's pads.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct SetupSource {
    /// Its name in the profile.
    pub name: String,
    /// The pad it is, by the id the pad is known by; absent while no pad
    /// that fits the profile has been found.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pad: Option<String>,
    /// Whether that pad is there now.
    pub present: bool,
    /// Whether the profile has audio for this pad, and the pad, there, has
    /// no way to carry it: a pad with no speaker, or a DualSense on
    /// Bluetooth that is only grabbed. False while the
    /// [audio](Daemon::audio) is off, when that isn't known.
    pub no_card: bool,
}

/// One of a setup's virtual pads.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct SetupSink {
    /// Its name in the profile.
    pub name: String,
    /// The identity it presents, by name.
    pub identity: String,
    /// Its event node, once it is made.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub node: Option<String>,
    /// The pads whose speakers its sound reaches now, by their names in
    /// the profile: none for a virtual pad with no audio.
    pub speakers: Vec<String>,
    /// The pads whose microphones it hears now, the same way.
    pub microphones: Vec<String>,
    /// The pads whose actuators a game's sound for them drives now, the
    /// same way: the ones a rumble of it would reach.
    pub haptics: Vec<String>,
    /// The battery it says it has, to a game and to the desktop: the
    /// lowest of the batteries of the setup's pads. Nothing for a virtual
    /// pad of an identity that has no battery to say anything of, or
    /// where no pad of the setup has one.
    pub battery: Option<Battery>,
}

/// What a virtual pad can present itself as. Its key is
/// [`keys::identity`](crate::keys::identity) of `id`.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Identity {
    /// The identity's name, as a profile writes it.
    pub id: String,
    /// The name a game sees.
    pub name: String,
    /// The vendor number a game sees.
    pub vendor: u16,
    /// The product number a game sees.
    pub product: u16,
    /// Whether a virtual pad with this identity can be made now.
    pub available: bool,
}

/// What a pad holds at one moment, for a client to draw: the mirror of a
/// pad a running setup has, or of one of a setup's virtual pads, which
/// is what a game is given. Its key is
/// [`keys::mirror`](crate::keys::mirror) of
/// [`keys::pad_id`](crate::keys::pad_id) of the pad's id, a virtual
/// pad's being `virtual:<setup>/<name>`.
///
/// It is a stream and not state: published while something subscribes
/// its key and not otherwise, at the rate a display draws, from no
/// cache. Each sample is the whole of what the pad holds, so a client
/// draws the newest it has and may drop the rest.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Mirror {
    /// The left stick: across, from -1 at the left to 1 at the right,
    /// then along, from -1 pushed away to 1 pulled back.
    pub left: [f32; 2],
    /// The right stick, as the left.
    pub right: [f32; 2],
    /// The left and the right trigger, from 0 at rest to 1 pulled.
    pub triggers: [f32; 2],
    /// The buttons held down, in the order of [`MirrorButton`].
    pub buttons: Vec<MirrorButton>,
    /// Where a hand rests without pressing, in the order of
    /// [`MirrorTouch`]: only a pad that senses touch, as a Steam
    /// Controller does, has any.
    pub touched: Vec<MirrorTouch>,
    /// What the motion sensors read. Absent for a pad whose sensors
    /// aren't read, or that has none, and for a virtual pad that carries
    /// none to a game.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub motion: Option<MirrorMotion>,
    /// The touchpad's two contacts: a Steam Controller's right trackpad.
    /// Absent as `motion` is.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub touchpad: Option<[MirrorContact; 2]>,
    /// The second touchpad's two contacts: a Steam Controller's left
    /// trackpad. Absent for a pad with one touchpad or none, and as
    /// `motion` is.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub second_touchpad: Option<[MirrorContact; 2]>,
}

/// A button of a [`Mirror`], named by where it sits.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "kebab-case")]
#[non_exhaustive]
pub enum MirrorButton {
    /// The lower face button.
    South,
    /// The right face button.
    East,
    /// The upper face button.
    North,
    /// The left face button.
    West,
    /// The left shoulder button.
    LeftBumper,
    /// The right shoulder button.
    RightBumper,
    /// The left of the two middle buttons.
    Select,
    /// The right of the two middle buttons.
    Start,
    /// The maker's button.
    Mode,
    /// The left stick, pressed.
    LeftThumb,
    /// The right stick, pressed.
    RightThumb,
    /// The directional pad, up.
    DpadUp,
    /// The directional pad, down.
    DpadDown,
    /// The directional pad, left.
    DpadLeft,
    /// The directional pad, right.
    DpadRight,
    /// The touchpad, pressed: a Steam Controller's right trackpad.
    Touchpad,
    /// The upper right back button: a Steam Controller's R4.
    UpperRightBack,
    /// The upper left back button: a Steam Controller's L4.
    UpperLeftBack,
    /// The lower right back button: a Steam Controller's R5.
    LowerRightBack,
    /// The lower left back button: a Steam Controller's L5.
    LowerLeftBack,
    /// The second touchpad, pressed: a Steam Controller's left trackpad.
    SecondTouchpad,
}

/// Where a [`Mirror`]'s pad senses a hand resting on it, without moving
/// or pressing anything.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "kebab-case")]
#[non_exhaustive]
pub enum MirrorTouch {
    /// A thumb on the left stick.
    LeftStick,
    /// A thumb on the right stick.
    RightStick,
    /// A hand on the left grip.
    LeftGrip,
    /// A hand on the right grip.
    RightGrip,
}

impl MirrorTouch {
    /// Every touch, in order, with the control it is in a pad state.
    pub const ALL: [(Self, Control); 4] = [
        (Self::LeftStick, gamepad::LEFT_STICK_TOUCH),
        (Self::RightStick, gamepad::RIGHT_STICK_TOUCH),
        (Self::LeftGrip, gamepad::LEFT_GRIP_TOUCH),
        (Self::RightGrip, gamepad::RIGHT_GRIP_TOUCH),
    ];
}

impl MirrorButton {
    /// Every button, in order, with the control it is in a pad state.
    pub const ALL: [(Self, Control); 21] = [
        (Self::South, gamepad::SOUTH),
        (Self::East, gamepad::EAST),
        (Self::North, gamepad::NORTH),
        (Self::West, gamepad::WEST),
        (Self::LeftBumper, gamepad::LEFT_BUMPER),
        (Self::RightBumper, gamepad::RIGHT_BUMPER),
        (Self::Select, gamepad::SELECT),
        (Self::Start, gamepad::START),
        (Self::Mode, gamepad::MODE),
        (Self::LeftThumb, gamepad::LEFT_THUMB),
        (Self::RightThumb, gamepad::RIGHT_THUMB),
        (Self::DpadUp, gamepad::DPAD_UP),
        (Self::DpadDown, gamepad::DPAD_DOWN),
        (Self::DpadLeft, gamepad::DPAD_LEFT),
        (Self::DpadRight, gamepad::DPAD_RIGHT),
        (Self::Touchpad, gamepad::TOUCHPAD),
        (Self::UpperRightBack, gamepad::PADDLE_1),
        (Self::UpperLeftBack, gamepad::PADDLE_2),
        (Self::LowerRightBack, gamepad::PADDLE_3),
        (Self::LowerLeftBack, gamepad::PADDLE_4),
        (Self::SecondTouchpad, gamepad::SECOND_TOUCHPAD),
    ];
}

/// What a pad's motion sensors read, in the pad's own axes: held in
/// front of the player, x to their right, y up and z toward them.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq)]
pub struct MirrorMotion {
    /// How fast the pad turns about x, y and z, in degrees a second.
    pub gyro: [f32; 3],
    /// The acceleration along x, y and z, in g, gravity included: a pad
    /// lying flat and still reads 1 on y.
    pub accel: [f32; 3],
}

/// One finger's place on a touchpad.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq)]
pub struct MirrorContact {
    /// Whether the finger is down.
    pub down: bool,
    /// How far across, from 0 at the left to 1 at the right: where the
    /// finger is, or where it left.
    pub x: f32,
    /// How far down, from 0 at the top to 1 at the bottom.
    pub y: f32,
}

impl Mirror {
    /// What `state` holds, with its motion if `motion` says the state's
    /// is a reading of sensors, its touchpad likewise, and its second
    /// touchpad if `second_touchpad` says the pad has one that is read.
    #[must_use]
    pub fn from_state(
        state: &PadState,
        motion: bool,
        touchpad: bool,
        second_touchpad: bool,
    ) -> Self {
        let pair = |x, y| [state.get(x), state.get(y)];
        let contacts = |touchpad: ctrlassist_core::Touchpad| {
            touchpad.contacts().map(|contact| MirrorContact {
                down: contact.down(),
                x: contact.x(),
                y: contact.y(),
            })
        };
        Self {
            left: pair(gamepad::LEFT_X, gamepad::LEFT_Y),
            right: pair(gamepad::RIGHT_X, gamepad::RIGHT_Y),
            triggers: pair(gamepad::LEFT_TRIGGER, gamepad::RIGHT_TRIGGER),
            buttons: MirrorButton::ALL
                .iter()
                .filter(|(_, control)| state.get(*control) > 0.0)
                .map(|(button, _)| *button)
                .collect(),
            touched: MirrorTouch::ALL
                .iter()
                .filter(|(_, control)| state.get(*control) > 0.0)
                .map(|(touch, _)| *touch)
                .collect(),
            motion: motion.then(|| MirrorMotion {
                gyro: state.motion().gyro(),
                accel: state.motion().accel(),
            }),
            touchpad: touchpad.then(|| contacts(state.touchpad())),
            second_touchpad: second_touchpad.then(|| contacts(state.second_touchpad())),
        }
    }

    /// Whether `button` is held.
    #[must_use]
    pub fn is_held(&self, button: MirrorButton) -> bool {
        self.buttons.contains(&button)
    }

    /// Whether a hand rests on `touch`.
    #[must_use]
    pub fn is_touched(&self, touch: MirrorTouch) -> bool {
        self.touched.contains(&touch)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::profile::Profile as Schema;

    #[test]
    fn a_hiding_mechanism_travels_as_the_word_it_is_shown_as() {
        for hiding in [Hiding::Service, Hiding::Grab, Hiding::Looking] {
            assert_eq!(serde_json::to_value(hiding).unwrap(), hiding.as_str());
        }
    }

    #[test]
    fn a_phase_travels_as_the_word_it_is_shown_as() {
        for phase in [Phase::Starting, Phase::Running, Phase::Held, Phase::Failed] {
            assert_eq!(serde_json::to_value(phase).unwrap(), phase.as_str());
        }
    }

    #[test]
    fn a_pad_from_a_daemon_that_does_not_say_whether_it_is_closed_reads_as_open() {
        let older = r#"{"id":"address:aa","name":"Pad","vendor":1356,"product":3302,"connected":true,"hidden":false,"identify":true}"#;
        let pad: Pad = serde_json::from_str(older).unwrap();
        assert!(!pad.closed);
        // An open pad says nothing of it, as before; its battery is said
        // always, a pad with none saying so.
        assert_eq!(
            serde_json::to_string(&pad).unwrap(),
            older.replace('}', r#","battery":null}"#)
        );
        let closed = Pad {
            closed: true,
            ..pad
        };
        let text = serde_json::to_string(&closed).unwrap();
        assert!(text.contains(r#""closed":true"#), "{text}");
        assert_eq!(serde_json::from_str::<Pad>(&text).unwrap(), closed);
    }

    /// The icon's level is Plasma's: each of its thresholds, read from
    /// its applet.
    #[test]
    fn a_battery_s_icon_level_is_the_nearest_ten_as_plasma_picks_it() {
        let level = |percent| {
            Battery {
                percent,
                state: BatteryState::Discharging,
            }
            .icon_level()
        };
        for (percent, shown) in [
            (0, 0),
            (5, 0),
            (6, 10),
            (14, 10),
            (15, 20),
            (24, 20),
            (25, 30),
            (55, 60),
            (84, 80),
            (85, 90),
            (94, 90),
            (95, 100),
            (100, 100),
            (255, 100),
        ] {
            assert_eq!(level(percent), shown, "{percent}");
        }
        let said = |percent, state| Battery { percent, state }.to_string();
        assert_eq!(said(65, BatteryState::Discharging), "65%");
        assert_eq!(said(25, BatteryState::Charging), "25%, charging");
        assert_eq!(said(100, BatteryState::Full), "100%, full");
        assert_eq!(said(60, BatteryState::NotCharging), "60%, not charging");
        let marked = |state| Battery { percent: 50, state }.icon_charging();
        assert!(marked(BatteryState::Charging) && marked(BatteryState::Full));
        assert!(!marked(BatteryState::Discharging) && !marked(BatteryState::NotCharging));
    }

    #[test]
    fn a_pads_battery_is_said_as_a_level_and_a_state() {
        let pad: Pad = serde_json::from_str(
            r#"{"id":"address:aa","name":"Pad","vendor":1356,"product":3302,"connected":true,"hidden":false,"identify":true,"battery":{"percent":15,"state":"not-charging"}}"#,
        )
        .unwrap();
        assert_eq!(
            pad.battery,
            Some(Battery {
                percent: 15,
                state: BatteryState::NotCharging
            })
        );
        let text = serde_json::to_string(&pad).unwrap();
        assert!(
            text.contains(r#""battery":{"percent":15,"state":"not-charging"}"#),
            "{text}"
        );
    }

    #[test]
    fn a_setup_from_a_daemon_that_does_not_number_its_starts_reads_as_start_0() {
        let older = r#"{"name":"couch","phase":"running","sources":[],"sinks":[]}"#;
        let setup: Setup = serde_json::from_str(older).unwrap();
        assert_eq!(setup.start, 0);
        let numbered = Setup { start: 7, ..setup };
        let text = serde_json::to_string(&numbered).unwrap();
        assert!(text.contains(r#""start":7"#), "{text}");
        assert_eq!(serde_json::from_str::<Setup>(&text).unwrap(), numbered);
    }

    #[test]
    fn a_problem_reads_as_where_then_what() {
        let nowhere = Problem {
            at: String::new(),
            message: "a preset and a full form don't mix".to_string(),
        };
        assert_eq!(nowhere.to_string(), "a preset and a full form don't mix");
        let located: Problem = Schema::check("preset = 1").unwrap_err().into();
        assert_eq!(located.at, "line 1");
        assert!(located.to_string().starts_with("line 1: "), "{located}");
    }
}

#[cfg(test)]
mod mirror_tests {
    use ctrlassist_core::{Contact, Motion, Touchpad};

    use super::*;

    fn busy() -> PadState {
        PadState::NEUTRAL
            .with(gamepad::LEFT_X, -0.5)
            .with(gamepad::LEFT_Y, 0.25)
            .with(gamepad::RIGHT_Y, 1.0)
            .with(gamepad::RIGHT_TRIGGER, 0.75)
            .with(gamepad::SOUTH, 1.0)
            .with(gamepad::DPAD_LEFT, 1.0)
            .with(gamepad::TOUCHPAD, 1.0)
            .with_motion(Motion::new([1.5, -2.0, 0.25], [0.0, 1.0, 0.5], 7, 4000))
            .with_touchpad(Touchpad::new([Contact::new(true, 0.25, 0.75), Contact::UP]))
    }

    /// A Steam Controller in someone's hands: a thumb on the left
    /// trackpad, pressing it, an upper back button held, and a hand on
    /// the right grip.
    fn steam() -> PadState {
        busy()
            .with(gamepad::SECOND_TOUCHPAD, 1.0)
            .with(gamepad::PADDLE_2, 1.0)
            .with(gamepad::RIGHT_GRIP_TOUCH, 1.0)
            .with_second_touchpad(Touchpad::new([Contact::new(true, 0.5, 0.125), Contact::UP]))
    }

    #[test]
    fn a_mirror_comes_back_off_the_wire_as_it_went() {
        for (motion, touchpad, second) in [
            (true, true, true),
            (true, true, false),
            (false, false, false),
            (true, false, false),
        ] {
            let mirror = Mirror::from_state(&steam(), motion, touchpad, second);
            let text = serde_json::to_string(&mirror).unwrap();
            assert_eq!(serde_json::from_str::<Mirror>(&text).unwrap(), mirror);
        }
    }

    #[test]
    fn a_mirror_is_what_the_pad_holds_by_name() {
        let mirror = Mirror::from_state(&busy(), true, true, false);
        assert_eq!(
            serde_json::to_value(&mirror).unwrap(),
            serde_json::json!({
                "left": [-0.5, 0.25],
                "right": [0.0, 1.0],
                "triggers": [0.0, 0.75],
                "buttons": ["south", "dpad-left", "touchpad"],
                "touched": [],
                "motion": {"gyro": [1.5, -2.0, 0.25], "accel": [0.0, 1.0, 0.5]},
                "touchpad": [
                    {"down": true, "x": 0.25, "y": 0.75},
                    {"down": false, "x": 0.0, "y": 0.0},
                ],
            })
        );
        assert!(mirror.is_held(MirrorButton::South) && !mirror.is_held(MirrorButton::East));
    }

    #[test]
    fn a_steam_controller_s_mirror_has_its_left_trackpad_back_buttons_and_touch() {
        let mirror = Mirror::from_state(&steam(), true, true, true);
        let value = serde_json::to_value(&mirror).unwrap();
        assert_eq!(
            value["buttons"],
            serde_json::json!([
                "south",
                "dpad-left",
                "touchpad",
                "upper-left-back",
                "second-touchpad"
            ])
        );
        assert_eq!(value["touched"], serde_json::json!(["right-grip"]));
        assert_eq!(
            value["second_touchpad"],
            serde_json::json!([
                {"down": true, "x": 0.5, "y": 0.125},
                {"down": false, "x": 0.0, "y": 0.0},
            ])
        );
        assert!(
            mirror.is_held(MirrorButton::UpperLeftBack)
                && !mirror.is_held(MirrorButton::LowerLeftBack)
        );
        assert!(
            mirror.is_touched(MirrorTouch::RightGrip) && !mirror.is_touched(MirrorTouch::LeftStick)
        );
    }

    #[test]
    fn a_pad_without_sensors_or_a_touchpad_says_nothing_of_them() {
        let mirror = Mirror::from_state(&steam(), false, false, false);
        let value = serde_json::to_value(&mirror).unwrap();
        for absent in ["motion", "touchpad", "second_touchpad"] {
            assert!(value.get(absent).is_none(), "{absent}: {value}");
        }
        assert_eq!(
            (mirror.motion, mirror.touchpad, mirror.second_touchpad),
            (None, None, None)
        );
    }

    #[test]
    fn a_mirror_without_its_touches_is_refused() {
        let mut value =
            serde_json::to_value(Mirror::from_state(&busy(), false, false, false)).unwrap();
        value.as_object_mut().unwrap().remove("touched");
        assert!(serde_json::from_value::<Mirror>(value).is_err());
    }

    #[test]
    fn every_button_and_touch_is_listed_once_in_its_order() {
        let mut all = PadState::NEUTRAL;
        let buttons = MirrorButton::ALL.map(|(_, control)| control);
        let touches = MirrorTouch::ALL.map(|(_, control)| control);
        for control in buttons.into_iter().chain(touches) {
            all.set(control, 1.0);
        }
        let mirror = Mirror::from_state(&all, false, false, false);
        assert_eq!(mirror.buttons.len(), MirrorButton::ALL.len());
        assert!(mirror.buttons.is_sorted());
        assert!(mirror.buttons.windows(2).all(|pair| pair[0] != pair[1]));
        assert_eq!(mirror.touched.len(), MirrorTouch::ALL.len());
        assert!(mirror.touched.is_sorted());
        assert!(mirror.touched.windows(2).all(|pair| pair[0] != pair[1]));
    }
}
