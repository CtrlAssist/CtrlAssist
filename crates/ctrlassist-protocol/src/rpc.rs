//! Request and reply bodies for the rpcs. The daemon and its clients
//! share them, so the wire format is defined in exactly one place.

use serde::{Deserialize, Serialize};

/// The reply to an rpc that only acknowledges the request: `{}` on the
/// wire.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Ack {}

/// A request that names a pad.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct PadRequest {
    /// The pad, named in one of these ways: by the id it is known by
    /// across reconnects, by that id's key segment, by a bare address,
    /// or as `model:<vendor>:<product>` when only one known pad is of
    /// that model.
    pub pad: String,
}

/// The prefix of a virtual pad's name, where a request names a pad. The
/// full name is the prefix, then the setup's name, a slash, and the
/// virtual pad's name in the setup's profile. No real pad's name starts
/// with this prefix.
pub const VIRTUAL_PAD: &str = "virtual:";

/// Returns the name of the virtual pad `sink` of the setup `setup`.
#[must_use]
pub fn virtual_pad(setup: &str, sink: &str) -> String {
    format!("{VIRTUAL_PAD}{setup}/{sink}")
}

/// Parses a [`virtual_pad`] name into the setup's name and the virtual
/// pad's name. Returns `None` for any other name.
#[must_use]
pub fn parse_virtual_pad(name: &str) -> Option<(&str, &str)> {
    name.strip_prefix(VIRTUAL_PAD)?.split_once('/')
}

/// A request to point out a pad by its rumble motors, its lights and
/// its speaker, or by some of them, so that a person can tell which one
/// it is.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct IdentifyRequest {
    /// The pad, named as in a [`PadRequest`], or one of a setup's
    /// virtual pads by its [`virtual_pad`] name. Naming a virtual pad
    /// buzzes and blinks the pads behind it that the setup's profile
    /// sends a game's rumble to, and plays a tone where a game's
    /// sound for the virtual pad goes.
    pub pad: String,
    /// How long to buzz and to blink the lights, in milliseconds, from
    /// 1 to [`IDENTIFY_MAX_MS`]. The tone that a speaker plays has a
    /// length of its own.
    pub millis: u32,
    /// Which of the pad's features to use. Any that the pad lacks are
    /// left out. The request is refused if the pad has none of them, or
    /// if none is requested.
    pub by: IdentifyBy,
}

/// The features `identify` uses to point out a pad, each requested or
/// not.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub struct IdentifyBy {
    /// Whether to use the pad's rumble motors.
    pub buzz: bool,
    /// Whether to use the pad's lights.
    pub light: bool,
    /// Whether to use the pad's speaker.
    pub sound: bool,
}

impl IdentifyBy {
    /// Every feature a pad may have.
    pub const ALL: Self = Self {
        buzz: true,
        light: true,
        sound: true,
    };

    /// Returns whether any feature is requested.
    #[must_use]
    pub fn has_any(self) -> bool {
        self.buzz || self.light || self.sound
    }
}

/// The longest that `identify` buzzes a pad or blinks its lights, in
/// milliseconds. A longer request is refused.
pub const IDENTIFY_MAX_MS: u32 = 5_000;

/// A request to check a profile's text.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct ValidateRequest {
    /// The profile, as TOML.
    pub toml: String,
}

/// The reply to `validate`: what is wrong with the profile, if
/// anything.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq, Eq)]
pub struct Validation {
    /// What is wrong, and where. Absent for a profile that could run. A
    /// preset whose pads are still to choose has a problem here, though
    /// the daemon keeps it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub problem: Option<crate::payload::Problem>,
}

/// A request to keep a profile under a name. It adds a new profile, or
/// replaces the one that has the name.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct PutProfileRequest {
    /// The profile's name, in lowercase letters, digits and hyphens.
    pub name: String,
    /// The profile, as TOML.
    pub toml: String,
}

/// The reply to `put`: the profile is kept, and what came of that for a
/// setup running it, which the daemon has take the change up before it
/// answers. Both are absent where no setup runs the profile, or the
/// profile is kept short of its pads, which a setup can't take up.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq, Eq)]
pub struct PutReport {
    /// The setup took the change: as it ran, or by a restart, with the
    /// start number it has now.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub taken: Option<UpdateReport>,
    /// Why the setup didn't take the change, and runs what it had: what
    /// an update asked for by itself would have been refused with.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub untaken: Option<crate::error::WireError>,
    /// Whether the setup owes the change: it was starting, stopping or
    /// taking an earlier change, and takes this one once it has.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub owed: bool,
}

/// The reply to `schema`: the presets' fields, for a client to build a
/// form from.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq, Eq)]
pub struct PresetForm {
    /// The fields, in the order a form shows them.
    pub fields: Vec<crate::form::Field>,
}

/// A request that names a profile.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct ProfileRequest {
    /// The profile's name.
    pub name: String,
}

/// A request that names a setup. A setup has the name of the profile it
/// runs.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct SetupRequest {
    /// The setup's name.
    pub name: String,
}

/// A request for a running setup to adopt its profile as the daemon
/// keeps it now.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct UpdateRequest {
    /// The setup's name.
    pub name: String,
    /// Whether to make the change. If false, the reply only says what
    /// the change would cost.
    pub apply: bool,
}

/// The reply to `update`: what the change costs, or what it did cost if
/// it was made.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub struct UpdateReport {
    /// Whether the setup's virtual pads are made again, which a game
    /// sees as its pad disconnecting and another connecting.
    pub disruptive: bool,
    /// The setup's [`start`](crate::payload::Setup::start) once the
    /// update is done. After a restart it is a new number. After a
    /// change taken while running it is the number the setup already
    /// had, and when only the cost was requested it is the number the
    /// setup has now.
    ///
    /// A client that requested a restart can use it to tell which start
    /// is that restart's own, whatever the client's state shows of the
    /// setup. The number is 0 from a daemon too old to report it.
    #[serde(default)]
    pub start: u32,
}

/// A request for a node of a setup to select another input or output.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct SelectRequest {
    /// The setup's name.
    pub name: String,
    /// The node's name in the profile.
    pub node: String,
    /// What to select: one of the node's choices by name, or by its
    /// index among them, counted from 0. If absent, the node moves to
    /// its next choice, as its switch button would move it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub choice: Option<String>,
}

/// The reply to `reload`: what the daemon found changed in its
/// profiles' files, and what it is doing about it.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq, Eq)]
pub struct ReloadReport {
    /// The names of the profiles that are new or whose text changed.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub changed: Vec<String>,
    /// The names of the profiles the daemon no longer keeps: their
    /// files are gone, or can't be read as text of at most 64 KiB.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub removed: Vec<String>,
    /// The changed profiles that have something wrong with them. They
    /// are kept and listed but can't be run.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub wrong: Vec<crate::payload::Profile>,
    /// The names of the setups whose profiles changed, which the daemon
    /// tries to update: while running where the change allows it, and
    /// by a restart otherwise. The updates are still under way when
    /// this reply is sent. A setup whose change is refused before it is
    /// made stays as it was; one whose restart's new start is refused
    /// is left stopped, and one that fails as it takes the change is
    /// left failed.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub updating: Vec<String>,
}

/// The tray's notification switches, one for each kind of notification
/// it shows. All are on until one is turned off.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(default)]
pub struct NotificationSettings {
    /// Whether to notify when a setup starts or stops.
    pub setup_started: bool,
    /// Whether to notify when something is wrong: a setup is held for a
    /// missing pad or has failed, a setup starts with pads that are
    /// only grabbed or can't rumble, or the daemon stops. This also
    /// covers the daemon coming back.
    pub setup_trouble: bool,
    /// Whether to notify when a pad connects or disconnects.
    pub pad_connection: bool,
    /// Whether to notify when something asked from the tray's menu
    /// fails, as when the daemon refuses it.
    pub refused: bool,
}

impl Default for NotificationSettings {
    fn default() -> Self {
        Self {
            setup_started: true,
            setup_trouble: true,
            pad_connection: true,
            refused: true,
        }
    }
}

impl NotificationSettings {
    /// Returns these switches with the changes that `patch` sets
    /// applied.
    #[must_use]
    pub fn merge(self, patch: &NotificationSettingsPatch) -> Self {
        Self {
            setup_started: patch.setup_started.unwrap_or(self.setup_started),
            setup_trouble: patch.setup_trouble.unwrap_or(self.setup_trouble),
            pad_connection: patch.pad_connection.unwrap_or(self.pad_connection),
            refused: patch.refused.unwrap_or(self.refused),
        }
    }
}

/// The body of the tray's `update` request: only the switches being
/// changed.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct NotificationSettingsPatch {
    /// See [`NotificationSettings::setup_started`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub setup_started: Option<bool>,
    /// See [`NotificationSettings::setup_trouble`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub setup_trouble: Option<bool>,
    /// See [`NotificationSettings::pad_connection`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pad_connection: Option<bool>,
    /// See [`NotificationSettings::refused`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub refused: Option<bool>,
}

/// The reply to the tray's `reload`.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SettingsReloadReport {
    /// Whether the file differed from the switches the tray held, so
    /// that the reload changed one.
    pub changed: bool,
}

/// The reply to a service's `info` rpc, the handshake a client performs
/// before anything else.
///
/// This format is frozen: a client of any release must still be able to
/// read it. Fields may be added, but never changed or removed. An added
/// field carries `#[serde(default)]`, so that a newer client can still
/// read an older daemon's reply. Unknown fields are never denied, so
/// that an older client can read a newer daemon's reply.
///
/// The daemon and the tray each answer their `info` rpc with this type.
/// `version` is the answering service's [`crate::VERSION`].
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct ServiceInfo {
    /// The answering service's version. Clients check it with
    /// [`crate::is_compatible`].
    pub version: String,
    /// The keys the service publishes from a cache right now. They tell
    /// a client when its history has arrived: once it holds a sample
    /// for each of these keys that its subscriptions match. Empty from
    /// a service that publishes none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub keys: Vec<String>,
    /// The file the service keeps its settings in, from a service that
    /// has one, which is the tray. The daemon reports where its files
    /// are in its own state instead.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub config: String,
}

/// The reply to `host`: what the machine is, and what the process that
/// read it may do with the nodes pads are reached by. The daemon reads
/// it of itself, and a client reads the same of itself, so that the two
/// can be set side by side.
///
/// Nothing is opened to read it, and it holds no user's name, no
/// session's id and no path but a node's under `/dev`.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq, Eq)]
pub struct HostReport {
    /// The kernel's release, as `uname -r` gives it.
    pub kernel: Option<String>,
    /// The distribution's `ID` from `os-release`.
    pub os_id: Option<String>,
    /// The distribution's `VERSION_ID` from `os-release`.
    pub os_version: Option<String>,
    /// Whether the process may write to `/dev/uinput`, through which
    /// most virtual pads are made.
    pub uinput: bool,
    /// Whether the process may write to `/dev/uhid`, through which a
    /// virtual DualSense or Steam Controller is made.
    pub uhid: bool,
    /// Which of the groups that a pad's node is given to the process
    /// runs with: of `input`, `plugdev`, `uinput` and the hiding
    /// service's `ctrlassist-hider`. Its other groups are left out.
    pub groups: Vec<String>,
    /// The sessions of the process's user, as logind has them.
    pub sessions: Vec<HostSession>,
    /// The programs running that take pads or change who may open
    /// them, by process name: of `steam`, `joycond` and `inputplumber`.
    pub programs: Vec<String>,
    /// The connected pads' nodes, CtrlAssist's own virtual pads left
    /// out.
    pub nodes: Vec<HostNode>,
}

/// One of a user's sessions, as logind has it. Seat access to a pad is
/// given to the active session at the seat.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq, Eq)]
pub struct HostSession {
    /// Whether the session is the one in front.
    pub active: bool,
    /// Whether the session is on a seat.
    pub seat: bool,
    /// Whether the session was opened from another machine.
    pub remote: bool,
    /// The session's type, such as `wayland`, `x11` or `tty`.
    #[serde(rename = "type")]
    pub kind: Option<String>,
}

/// A connected pad's event node, and who may open it.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq, Eq)]
pub struct HostNode {
    /// The pad's id, as [`Pad::id`](crate::payload::Pad::id) has it.
    pub pad: String,
    /// The kernel driver of the device the node hangs from.
    pub driver: Option<String>,
    /// The event node.
    #[serde(flatten)]
    pub event: NodeAccess,
    /// The pad's raw nodes, which are never opened to read this.
    pub raw: Vec<NodeAccess>,
}

/// A node under `/dev`, and the access the reporting process has to it.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq, Eq)]
pub struct NodeAccess {
    /// The node's path.
    pub node: String,
    /// The node's mode, in octal. With an ACL its middle digit is the
    /// ACL's mask and not the group's access.
    pub mode: Option<String>,
    /// The node's owner by name if it is a system user, with an id
    /// under 1000, and `other` if not.
    pub owner: Option<String>,
    /// The node's group, named as the owner is.
    pub group: Option<String>,
    /// Whether the node has an ACL, which is how the person at the seat
    /// is given it.
    pub acl: bool,
    /// Whether the reporting process may read the node.
    pub readable: bool,
    /// Whether the reporting process may write to the node.
    pub writable: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Checks the host report's shape on the wire: an event node's
    /// access beside its pad and driver, its raw nodes under `raw`, and
    /// a session's type under the word `type`.
    #[test]
    fn a_host_report_lists_a_node_s_access_beside_its_pad() {
        let access = |node: &str| NodeAccess {
            node: node.to_string(),
            mode: Some("0660".to_string()),
            owner: Some("root".to_string()),
            group: Some("input".to_string()),
            acl: true,
            readable: false,
            writable: false,
        };
        let node = HostNode {
            pad: "address:0a:1b:2c:3d:4e:5f".to_string(),
            driver: Some("nintendo".to_string()),
            event: access("/dev/input/event21"),
            raw: vec![access("/dev/hidraw4")],
        };
        let text = serde_json::to_value(&node).unwrap();
        assert_eq!(
            text,
            serde_json::json!({
                "pad": "address:0a:1b:2c:3d:4e:5f",
                "driver": "nintendo",
                "node": "/dev/input/event21",
                "mode": "0660",
                "owner": "root",
                "group": "input",
                "acl": true,
                "readable": false,
                "writable": false,
                "raw": [{
                    "node": "/dev/hidraw4",
                    "mode": "0660",
                    "owner": "root",
                    "group": "input",
                    "acl": true,
                    "readable": false,
                    "writable": false,
                }],
            })
        );
        assert_eq!(serde_json::from_value::<HostNode>(text).unwrap(), node);

        let session = HostSession {
            active: true,
            seat: true,
            remote: false,
            kind: Some("x11".to_string()),
        };
        assert_eq!(
            serde_json::to_value(&session).unwrap(),
            serde_json::json!({"active": true, "seat": true, "remote": false, "type": "x11"})
        );
    }

    #[test]
    fn an_update_s_reply_from_a_daemon_that_does_not_number_its_starts_reads_as_start_0() {
        let older: UpdateReport = serde_json::from_str(r#"{"disruptive":true}"#).unwrap();
        assert_eq!(
            older,
            UpdateReport {
                disruptive: true,
                start: 0
            }
        );
        let numbered = UpdateReport {
            disruptive: true,
            start: 9,
        };
        let text = serde_json::to_string(&numbered).unwrap();
        assert_eq!(text, r#"{"disruptive":true,"start":9}"#);
        assert_eq!(
            serde_json::from_str::<UpdateReport>(&text).unwrap(),
            numbered
        );
    }
}
