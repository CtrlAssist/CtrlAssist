//! The state the daemon publishes.

use ctrlassist_core::{Control, PadState, gamepad};
use serde::{Deserialize, Serialize};

/// The daemon's own state, published on
/// [`keys::daemon`](crate::keys::daemon).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Daemon {
    /// The daemon's version.
    pub version: String,
    /// Whether the kernel granted the input thread real-time
    /// scheduling. Without it, latency under load is not dependable.
    pub realtime: bool,
    /// How the pads of a running setup are kept from games.
    pub hiding: Hiding,
    /// The directory the daemon keeps the user's files in, including
    /// the profiles, for a client that offers to show it. Empty from a
    /// daemon that doesn't report it.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub config: String,
    /// The version the hiding service last gave the daemon. `None`
    /// while the daemon is still looking for the service, if the
    /// service couldn't be reached or its connection broke when the
    /// daemon last used it, or if it has refused the daemon and had
    /// given no version before. A refusal after that leaves the version
    /// as it was.
    ///
    /// The daemon asks for it on every connection to the service. Only
    /// the daemon can report it, because the daemon is the service's
    /// only client.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hider_version: Option<String>,
    /// The socket the daemon reaches the hiding service by, whether or
    /// not the service is there: the default, or the one the daemon was
    /// started with. Only the daemon opens it; a client has it to show.
    pub hider_socket: String,
    /// The state of the setups' audio.
    pub audio: Audio,
}

/// The state of the running setups' audio: the speakers and microphones
/// of their virtual pads, which PipeWire carries.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "kebab-case", tag = "state")]
#[non_exhaustive]
pub enum Audio {
    /// No setup wants audio, so the daemon isn't looking for any.
    Idle,
    /// PipeWire carries the audio.
    On,
    /// There is no audio. The setups run without it: their controls
    /// never wait on sound.
    Off {
        /// Why there is no audio.
        reason: String,
    },
}

/// How the pads of a running setup are kept from games.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
#[non_exhaustive]
pub enum Hiding {
    /// The hiding service makes the pads absent: nothing but the daemon
    /// can open them.
    Service,
    /// The daemon can't use the hiding service, which isn't running,
    /// can't be reached or refused the daemon, so each pad is grabbed.
    ///
    /// Programs that read a grabbed pad's event or joystick node
    /// receive nothing from it. A program that reads the pad some other
    /// way, as Steam reads a PlayStation pad or a Steam Controller,
    /// still sees it.
    ///
    /// A setup holds a Steam Controller by its raw node whichever
    /// variant this is, and the hiding service hides one only when it
    /// is connected by cable.
    Grab,
    /// The daemon has just started and is still finding out whether the
    /// hiding service is running, which it does without delaying its
    /// own start.
    ///
    /// A setup that starts meanwhile waits for the answer as part of
    /// its start. Its pads are then hidden or grabbed, as for the other
    /// two variants.
    Looking,
}

impl Hiding {
    /// Returns the mechanism's name, as it is sent on the wire and as
    /// it is shown.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Service => "service",
            Self::Grab => "grab",
            Self::Looking => "looking",
        }
    }
}

/// The kind of client that a client declares itself to be in its
/// liveliness token.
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
    /// Returns the kind's name, as it appears in the token's key.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Tray => "tray",
            Self::Gui => "gui",
            Self::Tui => "tui",
        }
    }
}

/// A running client, as described by its liveliness token. The token's
/// key is [`keys::client_alive`](crate::keys::client_alive) of these
/// fields.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Client {
    /// The kind of client: the name of a [`ClientKind`], or one that a
    /// later release added.
    pub kind: String,
    /// Which client of that kind this is: the id of its session on the
    /// daemon's socket. A client has a different one for each daemon it
    /// has connected to.
    pub instance: String,
    /// The version the client runs.
    pub version: String,
}

impl Client {
    /// Parses the client from its liveliness token's `key`. Returns
    /// `None` if the key isn't a client's.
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
    /// Returns the state's name, as it is sent on the wire and as it is
    /// shown.
    #[must_use]
    pub const fn as_str(&self) -> &'static str {
        match self {
            Self::Idle => "idle",
            Self::On => "on",
            Self::Off { .. } => "off",
        }
    }
}

/// A pad the daemon knows: one that is connected now, or one it
/// remembers. Its key is [`keys::pad`](crate::keys::pad) of
/// [`keys::pad_id`](crate::keys::pad_id) of `id`.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Pad {
    /// The id the pad is known by across reconnects, as a profile names
    /// it: `address:…`, `serial:…`, `port:…` or `model:…`.
    pub id: String,
    /// The pad's own name.
    pub name: String,
    /// The pad's vendor number.
    pub vendor: u16,
    /// The pad's product number.
    pub product: u16,
    /// Whether the pad is connected now.
    pub connected: bool,
    /// Whether the pad is hidden from games.
    pub hidden: bool,
    /// Whether the pad is connected but closed to the daemon's user,
    /// because it belongs to another user. That includes a pad made for
    /// another user's game stream. Reported only for a pad that no setup
    /// uses and that isn't hidden: `false` for any other.
    ///
    /// No setup can use such a pad, and a profile that starts by itself
    /// doesn't start for it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub closed: bool,
    /// The setup that uses the pad, if one does.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub setup: Option<String>,
    /// Whether the pad can rumble now, and so be buzzed by `identify`.
    /// Absent when the daemon couldn't tell.
    ///
    /// While a setup holds a [Steam
    /// Controller](Self::is_steam_controller), the pad is rumbled
    /// through its raw node, so it can rumble whatever its kernel
    /// driver supports. While no setup holds it, it can rumble only if
    /// its driver has force feedback.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rumble: Option<bool>,
    /// Whether `identify` has any way to point out the pad now: its
    /// rumble, its lights or its speaker.
    pub identify: bool,
    /// The bus the pad is connected on now, by the kernel's numbering:
    /// 3 is USB, 5 is Bluetooth. Absent while the pad isn't connected.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bus: Option<u16>,
    /// Where the pad stands among the connected pads, in the order they
    /// connected: lower connected earlier. A part of a profile that
    /// names a model takes the earliest free pad of it, so a client
    /// that goes by this names the pad a start takes. The number itself
    /// means nothing, and a pad that connects again has a new one.
    /// Absent while the pad isn't connected.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub connection: Option<u64>,
    /// The pad's battery, as the kernel's driver last reported it, or
    /// as the pad itself did for a Steam Controller that a setup holds.
    /// `None` for a pad that has no battery or isn't connected, or
    /// while its battery isn't known.
    pub battery: Option<Battery>,
}

/// The state of a pad's battery.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub struct Battery {
    /// The charge level, from 0 to 100. A driver may report it
    /// coarsely: a DualSense's goes in steps of ten.
    pub percent: u8,
    /// What the battery is doing.
    pub state: BatteryState,
}

impl Battery {
    /// Returns the level a battery icon shows for this battery: a
    /// multiple of ten from 0 to 100, chosen as KDE Plasma chooses it
    /// (`BatteryIcon.qml` in plasma-workspace).
    ///
    /// The level is the nearest multiple of ten, with halves rounded
    /// up, except that 5 and under give 0, the empty icon. A DualSense
    /// reports its level as a multiple of ten plus five, so its 15 is
    /// shown as 20 and its 95 as full.
    #[must_use]
    pub fn icon_level(&self) -> u8 {
        match self.percent {
            0..=5 => 0,
            95.. => 100,
            percent => (percent.saturating_add(5) / 10).saturating_mul(10),
        }
    }

    /// Returns whether the battery's icon carries the charger mark,
    /// which it does when the battery is charging, or is full and on a
    /// charger.
    #[must_use]
    pub fn has_charging_icon(&self) -> bool {
        matches!(self.state, BatteryState::Charging | BatteryState::Full)
    }
}

/// Formats the battery in words, as the command and the terminal
/// interface show it: its level, followed by what it is doing if the
/// pad is on a charger. Examples are "65%", "25%, charging", "100%,
/// full" and "60%, not charging". The settings window says the same in
/// its own language.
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
    /// The pad is running on the battery.
    Discharging,
    /// The battery is being charged.
    Charging,
    /// The battery is full, and the pad is on a charger.
    Full,
    /// The pad is on a charger that isn't charging the battery, because
    /// it is too hot or too cold, or because the charger supplies too
    /// little power.
    NotCharging,
}

impl Pad {
    /// Returns a few characters that tell the pad known by `id` from
    /// another of its model: the last five of what it is known by, when
    /// that is the pad's own (an address, a serial number, a port).
    /// Empty for a pad known only by its model.
    #[must_use]
    pub fn tag_of(id: &str) -> &str {
        if id.starts_with("model:") {
            return "";
        }
        let own = id.split_once(':').map_or(id, |(_, own)| own);
        let start = own
            .char_indices()
            .rev()
            .nth(4)
            .map_or(0, |(index, _)| index);
        &own[start..]
    }

    /// Returns the pad's tag, as [`Self::tag_of`] gives it for the
    /// pad's id.
    #[must_use]
    pub fn tag(&self) -> &str {
        Self::tag_of(&self.id)
    }

    /// Returns whether the pad is a Steam Controller (2026), on any of
    /// its transports. A setup reads such a pad through its raw node,
    /// whether or not the hiding service has hidden it, and so can't
    /// leave it visible to games.
    #[must_use]
    pub const fn is_steam_controller(&self) -> bool {
        is_steam_controller(self.vendor, self.product)
    }
}

/// Returns whether `vendor` and `product` are those of a Steam
/// Controller (2026): on a cable, over Bluetooth, behind the Puck, or
/// behind a Steam Machine's receiver.
///
/// The device crate has the same list, and the daemon's tests check
/// that the two agree.
#[must_use]
pub const fn is_steam_controller(vendor: u16, product: u16) -> bool {
    vendor == 0x28de && matches!(product, 0x1302..=0x1305)
}

/// Returns whether `vendor` and `product` are those of a PlayStation
/// pad, which the settings window draws with a PlayStation pad's
/// shape: a DualSense or a DualSense Edge, either model of the DualShock
/// 4, or Sony's USB wireless adapter for a DualShock 4.
///
/// The device crate reads and writes the raw node of only some of
/// these. It has its own list of them, and the daemon's tests check
/// that it is a subset of this one.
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
    /// The profile's text, as the TOML it was written as.
    pub toml: String,
    /// What is wrong with the profile, if anything. A profile the
    /// daemon accepted has nothing wrong with it, but a file on disk
    /// may have been changed since, or written for a later release.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub problem: Option<Problem>,
    /// The keys of the pads that still have to be chosen, when that is
    /// all the profile lacks. Such a profile isn't wrong, but it can't
    /// run yet.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unset: Vec<String>,
}

/// What is wrong with a profile, and where.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Problem {
    /// Where the problem is, in the file's own terms, such as
    /// `node.second.inputs[1]` or `line 3`. Empty for a problem with
    /// the file as a whole.
    pub at: String,
    /// What the problem is.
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
/// [`keys::setup`](crate::keys::setup) of `name`. It is published from
/// when the setup is requested until it is stopped, or until its start
/// fails.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Setup {
    /// The setup's name, which is the name of the profile it runs.
    pub name: String,
    /// The number of this start of the setup. The daemon gives one to
    /// each setup it starts afresh and never reuses one while it runs.
    /// The number stays the same through a change that the setup takes
    /// while running.
    ///
    /// If a setup's number differs from the one last seen under its
    /// name, the setup has been stopped and started again since, and
    /// has new virtual pads. The number is 0 from a daemon too old to
    /// report it.
    #[serde(default)]
    pub start: u32,
    /// The setup's current phase.
    pub phase: Phase,
    /// Why the setup failed, as text for a person to read; or, while
    /// the setup is held, why one of its pads was refused when it came
    /// back. Absent otherwise.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    /// The setup's pads, in the order of their names in the profile.
    pub sources: Vec<SetupSource>,
    /// The setup's virtual pads, in the order of their names in the
    /// profile.
    pub sinks: Vec<SetupSink>,
    /// The setup's nodes that select one input or one output, with the
    /// current selection of each. A node that blends its inputs, or
    /// that sends to every output, isn't listed.
    ///
    /// Nor is an audio node, though one in the `selected` mode takes a
    /// `select` too. Its choices are the
    /// [`pads`](crate::profile::AudioTable::pads) of its table in the
    /// profile, and the pads it joins now are among the
    /// [`speakers`](SetupSink::speakers) or the
    /// [`microphones`](SetupSink::microphones) of its virtual pad.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub nodes: Vec<SetupNode>,
    /// Whether the profile the daemon keeps now differs from the one
    /// this setup runs, or is gone. An `update` would then change
    /// something, or be refused because the profile is gone or can't
    /// run.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub stale: bool,
    /// Why the setup runs another text than the daemon keeps, for as
    /// long as it does: the profile is gone or kept short of its pads,
    /// the setup is on its way to something else and takes the change
    /// once it has, or it couldn't take the change, in the words it was
    /// refused with. Absent while it runs what is kept.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub behind: Option<String>,
}

impl Setup {
    /// Returns whether any of the setup's virtual pads has its audio
    /// joined to a pad now, whether or not anything is available to
    /// carry the audio.
    #[must_use]
    pub fn has_audio(&self) -> bool {
        self.sinks.iter().any(|sink| {
            !(sink.speakers.is_empty() && sink.microphones.is_empty() && sink.haptics.is_empty())
        })
    }

    /// Returns the setup's sources whose pad, looked up in `pads`, a
    /// game may see beside a virtual pad: a pad with Sony's vendor
    /// number that is present and not hidden, in a setup where a virtual
    /// pad is a DualSense.
    ///
    /// A game that talks to a DualSense through its raw node, which a
    /// grab doesn't close, then receives each press from both pads, and
    /// can stall because of it.
    ///
    /// Returns none until the setup runs, because only then have its
    /// pads been hidden or not.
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
    /// The node's name in the profile.
    pub name: String,
    /// What the node selects between, in order: a mux's inputs by the
    /// names the profile gives them, or a demux's outputs by number.
    pub choices: Vec<String>,
    /// The current selection, as an index into `choices`.
    pub selected: usize,
}

/// The phase a setup is in.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
#[non_exhaustive]
pub enum Phase {
    /// The setup's pads are being opened and its virtual pads made.
    Starting,
    /// Every pad the setup needs is present.
    Running,
    /// A pad the setup needs is missing. The virtual pads stay, the
    /// missing pad reads as at rest, and everything else carries on.
    Held,
    /// The setup stopped working after it had started; `reason` says
    /// why. Its virtual pads are gone. It stays listed until it is
    /// stopped, or an update starts it afresh. A setup that couldn't start isn't listed: its start is
    /// refused.
    Failed,
}

impl Phase {
    /// Returns the phase's name, as it is sent on the wire and as it is
    /// shown.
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
    /// The source's name in the profile.
    pub name: String,
    /// The id of the pad that fills this source. Absent while no pad
    /// that fits the profile has been found.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pad: Option<String>,
    /// Whether that pad is present now.
    pub present: bool,
    /// Whether the profile has audio for this pad, but the pad, which
    /// is present, has no way to carry it: a pad with no speaker, or a
    /// DualSense on Bluetooth that is only grabbed. False while the
    /// [audio](Daemon::audio) is off, because it isn't known then.
    pub no_card: bool,
}

/// One of a setup's virtual pads.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct SetupSink {
    /// The virtual pad's name in the profile.
    pub name: String,
    /// The name of the identity the virtual pad presents.
    pub identity: String,
    /// Whether the virtual pad, a DualSense, says it is on Bluetooth and
    /// not on a USB cable.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub bluetooth: bool,
    /// The node a game opens to read the virtual pad: its event node,
    /// or for a virtual Steam Controller its raw node. Absent until the
    /// virtual pad has been made, and once the setup has failed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub node: Option<String>,
    /// The pads whose speakers the virtual pad's sound reaches now, by
    /// their names in the profile. Empty for a virtual pad with no
    /// audio.
    pub speakers: Vec<String>,
    /// The pads whose microphones the virtual pad hears now, by their
    /// names in the profile.
    pub microphones: Vec<String>,
    /// The pads whose actuators are driven now by the sound a game
    /// plays for them, by their names in the profile. For a virtual pad
    /// with audio, these are the connected pads that its rumble would
    /// reach; for one without, there are none. Once the setup has
    /// failed, the names are those from before it did.
    pub haptics: Vec<String>,
    /// The battery the virtual pad reports to a game and to the
    /// desktop: the lowest of the batteries of the setup's pads. `None`
    /// for a virtual pad whose identity has no battery to report, or
    /// where no pad of the setup has a battery.
    pub battery: Option<Battery>,
}

/// An identity that a virtual pad can present. Its key is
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

/// The state of a pad at one moment, for a client to draw: a pad that a
/// running setup has, or one of a setup's virtual pads, whose snapshot is
/// what a game is given.
///
/// Its key is [`keys::mirror`](crate::keys::mirror) of
/// [`keys::pad_id`](crate::keys::pad_id) of the pad's id. A virtual
/// pad's id is `virtual:<setup>/<name>`.
///
/// Snapshots are a stream rather than published state. The daemon
/// publishes them only while something subscribes to the key, at the
/// rate a display draws, and from no cache. Each sample is the pad's
/// complete state, so a client draws the newest it has and may drop the
/// rest.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct PadSnapshot {
    /// The left stick's position: first the horizontal axis, from -1 at
    /// the left to 1 at the right, then the vertical axis, from -1
    /// pushed away to 1 pulled back.
    pub left: [f32; 2],
    /// The right stick's position, in the same form as `left`.
    pub right: [f32; 2],
    /// The left and the right trigger, from 0 at rest to 1 fully
    /// pulled.
    pub triggers: [f32; 2],
    /// The buttons held down, in the order of [`SnapshotButton`].
    pub buttons: Vec<SnapshotButton>,
    /// Where a hand rests on the pad without pressing, in the order of
    /// [`SnapshotTouch`]. Only a pad that senses touch, as a Steam
    /// Controller does, has any.
    pub touched: Vec<SnapshotTouch>,
    /// The motion sensors' reading. Absent for a pad that has no
    /// sensors or whose sensors aren't read, and for a virtual pad that
    /// carries no motion to a game.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub motion: Option<SnapshotMotion>,
    /// The touchpad's two contacts. On a Steam Controller this is the
    /// right trackpad. Absent in the same cases as `motion`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub touchpad: Option<[SnapshotContact; 2]>,
    /// The second touchpad's two contacts. On a Steam Controller this
    /// is the left trackpad. Absent for a pad with one touchpad or
    /// none, and in the same cases as `motion`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub second_touchpad: Option<[SnapshotContact; 2]>,
}

/// A button of a [`PadSnapshot`], named by its position on the pad.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "kebab-case")]
#[non_exhaustive]
pub enum SnapshotButton {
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
    /// The touchpad, pressed. On a Steam Controller this is the right
    /// trackpad.
    Touchpad,
    /// The upper right back button: a Steam Controller's R4.
    UpperRightBack,
    /// The upper left back button: a Steam Controller's L4.
    UpperLeftBack,
    /// The lower right back button: a Steam Controller's R5.
    LowerRightBack,
    /// The lower left back button: a Steam Controller's L5.
    LowerLeftBack,
    /// The second touchpad, pressed. On a Steam Controller this is the
    /// left trackpad.
    SecondTouchpad,
}

/// A place where a [`PadSnapshot`]'s pad senses a hand resting on it,
/// without the hand moving or pressing anything.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "kebab-case")]
#[non_exhaustive]
pub enum SnapshotTouch {
    /// A thumb on the left stick.
    LeftStick,
    /// A thumb on the right stick.
    RightStick,
    /// A hand on the left grip.
    LeftGrip,
    /// A hand on the right grip.
    RightGrip,
}

impl SnapshotTouch {
    /// Every touch, in order, with the control that represents it in a
    /// [`PadState`].
    pub const ALL: [(Self, Control); 4] = [
        (Self::LeftStick, gamepad::LEFT_STICK_TOUCH),
        (Self::RightStick, gamepad::RIGHT_STICK_TOUCH),
        (Self::LeftGrip, gamepad::LEFT_GRIP_TOUCH),
        (Self::RightGrip, gamepad::RIGHT_GRIP_TOUCH),
    ];
}

impl SnapshotButton {
    /// Every button, in order, with the control that represents it in a
    /// [`PadState`].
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

/// The reading of a pad's motion sensors, in the pad's own axes. With
/// the pad held in front of the player, x points to the player's right,
/// y up and z toward the player.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq)]
pub struct SnapshotMotion {
    /// The pad's rate of turn about x, y and z, in degrees per second.
    pub gyro: [f32; 3],
    /// The acceleration along x, y and z, in g, including gravity: a
    /// pad lying flat and still reads 1 on y.
    pub accel: [f32; 3],
}

/// The position of one finger on a touchpad.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq)]
pub struct SnapshotContact {
    /// Whether the finger is down.
    pub down: bool,
    /// The horizontal position, from 0 at the left to 1 at the right:
    /// where the finger is, or where it was lifted.
    pub x: f32,
    /// The vertical position, from 0 at the top to 1 at the bottom.
    pub y: f32,
}

impl PadSnapshot {
    /// Creates the snapshot of `state`.
    ///
    /// `motion` says whether the state's motion is a reading of
    /// sensors, and `touchpad` the same for its touchpad.
    /// `second_touchpad` says whether the pad has a second touchpad
    /// that is read. Each of the three is left out of the snapshot when
    /// its argument is false.
    #[must_use]
    pub fn from_state(
        state: &PadState,
        motion: bool,
        touchpad: bool,
        second_touchpad: bool,
    ) -> Self {
        let pair = |x, y| [state.get(x), state.get(y)];
        let contacts = |touchpad: ctrlassist_core::Touchpad| {
            touchpad.contacts().map(|contact| SnapshotContact {
                down: contact.down(),
                x: contact.x(),
                y: contact.y(),
            })
        };
        Self {
            left: pair(gamepad::LEFT_X, gamepad::LEFT_Y),
            right: pair(gamepad::RIGHT_X, gamepad::RIGHT_Y),
            triggers: pair(gamepad::LEFT_TRIGGER, gamepad::RIGHT_TRIGGER),
            buttons: SnapshotButton::ALL
                .iter()
                .filter(|(_, control)| state.get(*control) > 0.0)
                .map(|(button, _)| *button)
                .collect(),
            touched: SnapshotTouch::ALL
                .iter()
                .filter(|(_, control)| state.get(*control) > 0.0)
                .map(|(touch, _)| *touch)
                .collect(),
            motion: motion.then(|| SnapshotMotion {
                gyro: state.motion().gyro(),
                accel: state.motion().accel(),
            }),
            touchpad: touchpad.then(|| contacts(state.touchpad())),
            second_touchpad: second_touchpad.then(|| contacts(state.second_touchpad())),
        }
    }

    /// Returns whether `button` is held down.
    #[must_use]
    pub fn is_held(&self, button: SnapshotButton) -> bool {
        self.buttons.contains(&button)
    }

    /// Returns whether a hand rests on `touch`.
    #[must_use]
    pub fn is_touched(&self, touch: SnapshotTouch) -> bool {
        self.touched.contains(&touch)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Checks that a pad's tag is the end of what is its own, and
    /// empty for a pad known only by its model.
    #[test]
    fn a_pad_s_tag_is_the_end_of_what_is_its_own() {
        assert_eq!(Pad::tag_of("address:0a:1b:2c:3d:4e:14"), "4e:14");
        assert_eq!(Pad::tag_of("serial:045e:0b12:3033363030303435"), "03435");
        assert_eq!(
            Pad::tag_of("port:1209:8501:usb-0000:00:14.0-2/input0"),
            "nput0"
        );
        assert_eq!(Pad::tag_of("model:054c:0ce6"), "");
        // Shorter than a tag, and whole characters.
        assert_eq!(Pad::tag_of("address:ab"), "ab");
        assert_eq!(
            Pad::tag_of("address:\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}"),
            "\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}"
        );
        assert_eq!(Pad::tag_of("0a:1b"), "1b");
    }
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
        // An open pad's JSON leaves out `closed`, as before. Its
        // battery is always there, as null for a pad that has none.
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

    /// Checks that the icon's level matches Plasma's at each of the
    /// thresholds read from Plasma's applet.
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
        let marked = |state| Battery { percent: 50, state }.has_charging_icon();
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
mod snapshot_tests {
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

    /// Returns the state of a Steam Controller that someone is holding:
    /// a thumb is touching and pressing the left trackpad, an upper back
    /// button is held, and a hand is on the right grip.
    fn steam() -> PadState {
        busy()
            .with(gamepad::SECOND_TOUCHPAD, 1.0)
            .with(gamepad::PADDLE_2, 1.0)
            .with(gamepad::RIGHT_GRIP_TOUCH, 1.0)
            .with_second_touchpad(Touchpad::new([Contact::new(true, 0.5, 0.125), Contact::UP]))
    }

    #[test]
    fn a_snapshot_comes_back_off_the_wire_as_it_went() {
        for (motion, touchpad, second) in [
            (true, true, true),
            (true, true, false),
            (false, false, false),
            (true, false, false),
        ] {
            let snapshot = PadSnapshot::from_state(&steam(), motion, touchpad, second);
            let text = serde_json::to_string(&snapshot).unwrap();
            assert_eq!(
                serde_json::from_str::<PadSnapshot>(&text).unwrap(),
                snapshot
            );
        }
    }

    #[test]
    fn a_snapshot_is_what_the_pad_holds_by_name() {
        let snapshot = PadSnapshot::from_state(&busy(), true, true, false);
        assert_eq!(
            serde_json::to_value(&snapshot).unwrap(),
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
        assert!(snapshot.is_held(SnapshotButton::South) && !snapshot.is_held(SnapshotButton::East));
    }

    #[test]
    fn a_steam_controller_s_snapshot_has_its_left_trackpad_back_buttons_and_touch() {
        let snapshot = PadSnapshot::from_state(&steam(), true, true, true);
        let value = serde_json::to_value(&snapshot).unwrap();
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
            snapshot.is_held(SnapshotButton::UpperLeftBack)
                && !snapshot.is_held(SnapshotButton::LowerLeftBack)
        );
        assert!(
            snapshot.is_touched(SnapshotTouch::RightGrip)
                && !snapshot.is_touched(SnapshotTouch::LeftStick)
        );
    }

    #[test]
    fn a_pad_without_sensors_or_a_touchpad_says_nothing_of_them() {
        let snapshot = PadSnapshot::from_state(&steam(), false, false, false);
        let value = serde_json::to_value(&snapshot).unwrap();
        for absent in ["motion", "touchpad", "second_touchpad"] {
            assert!(value.get(absent).is_none(), "{absent}: {value}");
        }
        assert_eq!(
            (snapshot.motion, snapshot.touchpad, snapshot.second_touchpad),
            (None, None, None)
        );
    }

    #[test]
    fn a_snapshot_without_its_touches_is_refused() {
        let mut value =
            serde_json::to_value(PadSnapshot::from_state(&busy(), false, false, false)).unwrap();
        value.as_object_mut().unwrap().remove("touched");
        assert!(serde_json::from_value::<PadSnapshot>(value).is_err());
    }

    #[test]
    fn every_button_and_touch_is_listed_once_in_its_order() {
        let mut all = PadState::NEUTRAL;
        let buttons = SnapshotButton::ALL.map(|(_, control)| control);
        let touches = SnapshotTouch::ALL.map(|(_, control)| control);
        for control in buttons.into_iter().chain(touches) {
            all.set(control, 1.0);
        }
        let snapshot = PadSnapshot::from_state(&all, false, false, false);
        assert_eq!(snapshot.buttons.len(), SnapshotButton::ALL.len());
        assert!(snapshot.buttons.is_sorted());
        assert!(snapshot.buttons.windows(2).all(|pair| pair[0] != pair[1]));
        assert_eq!(snapshot.touched.len(), SnapshotTouch::ALL.len());
        assert!(snapshot.touched.is_sorted());
        assert!(snapshot.touched.windows(2).all(|pair| pair[0] != pair[1]));
    }
}
