//! The diagnostic bundle a client makes for pasting into a bug report,
//! as the About pane's Diagnostics button puts it on the clipboard and
//! `ctrlassist diagnostics` prints it: JSON, so it can be read by a
//! person and by a script. Every client makes it here, so that it is the
//! same from each.
//!
//! It holds what a report usually has to be asked for: the versions of
//! the parts and the clients connected, the daemon's report of its host
//! and the client's own, the known pads, the running setups and the
//! profiles' text. A pad's address is masked throughout: its vendor half
//! stays, which tells a maker's pad from a clone, and the half that
//! names the one unit is replaced, with a number so two pads of one
//! maker can still be told apart. A pad's USB serial number, in the ids
//! of pads with no address, names one unit too and is masked the same
//! way, its model kept. No file path goes in but a node's under `/dev`:
//! one under the home directory names the user, so the daemon's section
//! says only whether the daemon named the directory it keeps the user's
//! files in.

use ctrlassist::{
    Client, DaemonClient, DaemonState, Error, Hiding, HostReport, Pad, Profile, Setup, StateEvent,
    StateWatcher, StateWatcherConfig,
};
use serde_json::{Value, json};

/// Bumped when a field is renamed or removed, so a reader goes by the
/// version and doesn't guess from what is there.
pub const SCHEMA_VERSION: u32 = 2;

/// The client that makes a bundle.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MadeBy {
    /// The settings window.
    #[default]
    Gui,
    /// The `ctrlassist` command.
    Cli,
    /// The web service, for its page.
    Web,
}

impl MadeBy {
    /// Returns the word the bundle has for the client.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Gui => "gui",
            Self::Cli => "cli",
            Self::Web => "web",
        }
    }
}

/// Why a bundle has nothing of a daemon. The words are fixed, because
/// an error's own text names the socket, a path the bundle leaves out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DaemonProblem {
    /// Nothing answered on the daemon's socket.
    Unreachable,
    /// Something is on the socket that holds no daemon's token.
    NoToken,
    /// The daemon runs a version this client can't talk to.
    Incompatible,
}

impl DaemonProblem {
    /// Returns the word the bundle has for the problem.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Unreachable => "unreachable",
            Self::NoToken => "no-token",
            Self::Incompatible => "incompatible",
        }
    }
}

/// What the bundle is made from: plain data, so it is made the same in
/// a test as by a client.
#[derive(Clone, Debug, Default)]
pub struct Inputs {
    /// The client that makes the bundle.
    pub made_by: MadeBy,
    /// The client's desktop, from `XDG_CURRENT_DESKTOP`.
    pub desktop: Option<String>,
    /// The client's session type, from `XDG_SESSION_TYPE`.
    pub session_type: Option<String>,
    /// Why there is nothing of a daemon, if there isn't.
    pub daemon_problem: Option<DaemonProblem>,
    /// The daemon's version, where it gave one, an incompatible one
    /// included.
    pub daemon_version: Option<String>,
    /// The daemon's own state, if it is there.
    pub daemon: Option<DaemonState>,
    /// The clients that announce themselves, with a daemon to relay
    /// them.
    pub clients: Option<Vec<Client>>,
    /// The daemon's report of its host, with a daemon to ask.
    pub daemon_host: Option<HostReport>,
    /// The client's report of its own host.
    pub client_host: HostReport,
    /// The known pads.
    pub pads: Vec<Pad>,
    /// The setups that exist.
    pub setups: Vec<Setup>,
    /// The kept profiles, with their text.
    pub profiles: Vec<Profile>,
}

impl Inputs {
    /// Gathers what a bundle made by `made_by` holds: this process's
    /// own host report, and from `daemon` whether a daemon is there,
    /// its report of its host, the clients connected and what the
    /// mirror has. Waits for the daemon's published state to arrive, so
    /// that a client made a moment ago gives all of it. Starts no
    /// daemon: with none, or with no client to ask one by, the bundle
    /// says so and holds the client's side alone.
    pub async fn collect(daemon: Option<&DaemonClient>, made_by: MadeBy) -> Self {
        let env = |key: &str| {
            std::env::var(key)
                .ok()
                .filter(|value| !value.is_empty())
                .map(|value| value.to_lowercase())
        };
        let client_host = tokio::task::spawn_blocking(ctrlassist_runtime::host::read)
            .await
            .unwrap_or_default();
        let Some(daemon) = daemon else {
            return Self {
                made_by,
                desktop: env("XDG_CURRENT_DESKTOP"),
                session_type: env("XDG_SESSION_TYPE"),
                daemon_problem: Some(DaemonProblem::Unreachable),
                client_host,
                ..Self::default()
            };
        };
        // The watcher before anything is asked, so the state arriving
        // or the daemon going after that can't be missed.
        let mut config = StateWatcherConfig::default();
        config.fallback_poll_interval = std::time::Duration::ZERO;
        let mut watcher = StateWatcher::new(daemon, None, config);
        let daemon_problem = match daemon.check_version().await {
            // One that answered without its token is going away.
            Ok(()) if daemon.is_token_present() => None,
            Err(Error::VersionMismatch { .. }) => Some(DaemonProblem::Incompatible),
            Ok(()) | Err(_) if daemon.session().is_some() && !daemon.is_token_present() => {
                Some(DaemonProblem::NoToken)
            }
            Ok(()) | Err(_) => Some(DaemonProblem::Unreachable),
        };
        let mut daemon_host = None;
        if daemon_problem.is_none() {
            while !daemon.is_hydrated() {
                match watcher.next().await {
                    Some(StateEvent::DaemonDisappeared) | None => break,
                    Some(_) => {}
                }
            }
            daemon_host = daemon.fetch_host_report().await.ok();
        }
        Self {
            made_by,
            desktop: env("XDG_CURRENT_DESKTOP"),
            session_type: env("XDG_SESSION_TYPE"),
            daemon_problem,
            daemon_version: daemon.service_info().map(|info| info.version),
            daemon: daemon.daemon_state().ok().flatten(),
            clients: daemon_problem.is_none().then(|| daemon.list_clients()),
            daemon_host,
            client_host,
            pads: daemon.list_pads().unwrap_or_default(),
            setups: daemon.list_setups().unwrap_or_default(),
            profiles: daemon.list_profiles().unwrap_or_default(),
        }
    }

    /// Returns the word for how the daemon is.
    fn daemon_state(&self) -> &'static str {
        match self.daemon_problem {
            None => "running",
            Some(DaemonProblem::Incompatible) => "incompatible",
            Some(DaemonProblem::Unreachable | DaemonProblem::NoToken) => "absent",
        }
    }

    /// Returns the word for how the hiding service is, which only the
    /// daemon can say.
    fn hider_state(&self) -> &'static str {
        match self.daemon.as_ref().map(|daemon| daemon.hiding) {
            Some(Hiding::Service) => "running",
            Some(Hiding::Grab) => "absent",
            Some(Hiding::Looking) => "looking",
            Some(_) | None => "unknown",
        }
    }
}

/// Returns the bundle, as JSON laid out to be read, with addresses and
/// serial numbers masked.
#[must_use]
pub fn bundle(inputs: &Inputs) -> String {
    let value = render(inputs);
    let text = serde_json::to_string_pretty(&value).unwrap_or_else(|_| value.to_string());
    mask_serials(&mask_addresses(&text))
}

fn render(inputs: &Inputs) -> Value {
    let clients = inputs.clients.as_ref().map(|clients| {
        clients
            .iter()
            .map(|client| json!({ "kind": client.kind, "version": client.version }))
            .collect::<Vec<_>>()
    });
    json!({
        "schema_version": SCHEMA_VERSION,
        "made_by": {
            "client": inputs.made_by.as_str(),
            "version": env!("CARGO_PKG_VERSION"),
            "profile": if cfg!(debug_assertions) { "debug" } else { "release" },
            "target": env!("CTRLASSIST_BUILD_TARGET"),
            "desktop": inputs.desktop,
            "session_type": inputs.session_type,
        },
        "daemon_problem": inputs.daemon_problem.map(DaemonProblem::as_str),
        "parts": {
            "daemon": { "version": inputs.daemon_version, "state": inputs.daemon_state() },
            "hider": {
                "version": inputs.daemon.as_ref().and_then(|daemon| daemon.hider_version.clone()),
                "state": inputs.hider_state(),
            },
            "clients": clients,
        },
        "daemon": inputs.daemon.as_ref().map(daemon_section),
        "hosts": { "daemon": inputs.daemon_host, "client": inputs.client_host },
        "pads": inputs.pads,
        "setups": inputs.setups,
        "profiles": inputs.profiles,
    })
}

/// The daemon's published state, but for the directory it keeps the
/// user's files in, which names the home directory and so usually the
/// user: whether it named one is all that goes in. Field by field, so a
/// field added to the state doesn't reach the bundle unread.
fn daemon_section(daemon: &DaemonState) -> Value {
    json!({
        "version": daemon.version,
        "realtime": daemon.realtime,
        "hiding": daemon.hiding,
        "config": !daemon.config.is_empty(),
        "hider_version": daemon.hider_version,
        // Without why there is none, which can name a directory.
        "audio": daemon.audio.as_str(),
    })
}

/// How many bytes an address is as text: six pairs of hex digits with
/// colons between.
const ADDRESS: usize = 17;

/// Whether `bytes` starts with an address.
fn is_address(bytes: &[u8]) -> bool {
    bytes.len() >= ADDRESS
        && bytes[..ADDRESS].iter().enumerate().all(|(at, byte)| {
            if at % 3 == 2 {
                *byte == b':'
            } else {
                byte.is_ascii_hexdigit()
            }
        })
}

/// Whether `before` ends in a pair of hex digits and a colon, the pair
/// standing by itself: the tail of a run of pairs.
fn follows_a_pair(before: &[u8]) -> bool {
    let [.., first, second, b':'] = before else {
        return false;
    };
    first.is_ascii_hexdigit()
        && second.is_ascii_hexdigit()
        && before
            .len()
            .checked_sub(4)
            .and_then(|at| before.get(at))
            .is_none_or(|lead| !lead.is_ascii_alphanumeric())
}

/// Masks every address in `text`: `0a:1b:2c:3d:4e:14` becomes
/// `0a:1b:2c:xx:xx:xx#1`, the number being the address's place among
/// those met, so the same address reads the same everywhere and two of
/// one maker's don't read alike.
#[must_use]
pub fn mask_addresses(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut seen: Vec<String> = Vec::new();
    let mut out = String::with_capacity(text.len());
    let mut at = 0;
    while at < bytes.len() {
        // Not the tail of a longer run of pairs, nor the head of one. A
        // colon before it is fine after a word, as in `address:…`, and
        // not after another pair.
        let starts = !follows_a_pair(&bytes[..at])
            && bytes[..at]
                .last()
                .is_none_or(|before| !before.is_ascii_hexdigit());
        let ends = bytes
            .get(at + ADDRESS)
            .is_none_or(|next| !(next.is_ascii_hexdigit() || *next == b':'));
        if starts && ends && is_address(&bytes[at..]) {
            // All ASCII, by `is_address`, so the slice is on boundaries.
            let address = text[at..at + ADDRESS].to_ascii_lowercase();
            let number = match seen.iter().position(|known| *known == address) {
                Some(place) => place + 1,
                None => {
                    seen.push(address.clone());
                    seen.len()
                }
            };
            out.push_str(&address[..9]);
            out.push_str("xx:xx:xx#");
            out.push_str(&number.to_string());
            at += ADDRESS;
            continue;
        }
        // One whole character, whatever its width.
        let width = text[at..].chars().next().map_or(1, char::len_utf8);
        out.push_str(&text[at..at + width]);
        at += width;
    }
    out
}

/// Whether `byte` may be in a USB serial number as udev gives it, which
/// keeps letters, digits and a few marks and replaces the rest.
fn in_serial(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || b"#+-.:=@_".contains(&byte)
}

/// The serial number a pad's id carries at the start of `bytes`, after
/// its `serial` and model: `serial:045e:0b12:` or, as a marker for the
/// hiding service names it, `serial-045e-0b12-`. The length of what
/// comes before the number, and the number's.
fn serial_at(bytes: &[u8]) -> Option<(usize, usize)> {
    let rest = bytes.strip_prefix(b"serial")?;
    let (&separator, rest) = rest.split_first()?;
    if separator != b':' && separator != b'-' {
        return None;
    }
    let model = rest.get(..10)?;
    let fits = model.iter().enumerate().all(|(at, byte)| match at {
        4 | 9 => *byte == separator,
        _ => byte.is_ascii_hexdigit(),
    });
    if !fits {
        return None;
    }
    let head = "serial".len() + 1 + model.len();
    let mut length = bytes[head..]
        .iter()
        .take_while(|byte| in_serial(**byte))
        .count();
    // A mark that ends it ends a sentence, or a field.
    while length > 0 && matches!(bytes[head + length - 1], b'.' | b':' | b'-') {
        length -= 1;
    }
    (length > 0).then_some((head, length))
}

/// Masks every USB serial number a pad's id carries in `text`:
/// `serial:045e:0b12:3033363030` becomes `serial:045e:0b12:xxxx#1`, the
/// model kept and the number standing for the serial's place among those
/// met, so the same pad reads the same everywhere and two of one model
/// don't read alike. A serial number names one unit as an address does.
#[must_use]
pub fn mask_serials(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut seen: Vec<&str> = Vec::new();
    let mut out = String::with_capacity(text.len());
    let mut at = 0;
    while at < bytes.len() {
        let starts = bytes[..at]
            .last()
            .is_none_or(|before| !before.is_ascii_alphanumeric());
        if starts && let Some((head, length)) = serial_at(&bytes[at..]) {
            // All ASCII, by `serial_at`, so the slices are on boundaries.
            let serial = &text[at + head..at + head + length];
            let number = match seen.iter().position(|known| *known == serial) {
                Some(place) => place + 1,
                None => {
                    seen.push(serial);
                    seen.len()
                }
            };
            out.push_str(&text[at..at + head]);
            out.push_str("xxxx#");
            out.push_str(&number.to_string());
            at += head + length;
            continue;
        }
        let width = text[at..].chars().next().map_or(1, char::len_utf8);
        out.push_str(&text[at..at + width]);
        at += width;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_serial_keeps_its_model_and_a_number_tells_units_apart() {
        let text = "pad = \"serial:045e:0b12:3033363030303435\"\nassist = \"serial:045E:0b12:AB-12.c\"; again serial:045e:0b12:3033363030303435, and serial-045e-0b12-AB-12.c.";
        assert_eq!(
            mask_serials(text),
            "pad = \"serial:045e:0b12:xxxx#1\"\nassist = \"serial:045E:0b12:xxxx#2\"; again serial:045e:0b12:xxxx#1, and serial-045e-0b12-xxxx#2."
        );
        // What isn't a pad's serial is left alone.
        for text in [
            "serial:045e:0b12:",
            "serial:45e:0b12:abc",
            "serial:045e-0b12:abc",
            "deserial:045e:0b12:abc",
            "serial number 12",
            "",
        ] {
            assert_eq!(mask_serials(text), text);
        }
    }

    #[test]
    fn an_address_keeps_its_vendor_half_and_a_number_tells_units_apart() {
        let text = "primary = \"0a:1b:2c:3d:4e:14\", assist = \"0A:1B:2C:AA:BB:CC\", again address:0a:1b:2c:3d:4e:14.";
        assert_eq!(
            mask_addresses(text),
            "primary = \"0a:1b:2c:xx:xx:xx#1\", assist = \"0a:1b:2c:xx:xx:xx#2\", again address:0a:1b:2c:xx:xx:xx#1."
        );
    }

    #[test]
    fn what_only_looks_like_part_of_an_address_is_left_alone() {
        for text in [
            "model:054c:09cc",
            "ctrlassist/alive/daemon",
            // Seven pairs is something else.
            "00:11:22:33:44:55:66",
            "at 12:34:56 on the day",
            "naïve — 0a:1b:2c",
            "0123456789ab:cd:ef:01:23:45",
            "",
        ] {
            assert_eq!(mask_addresses(text), text);
        }
    }

    /// A serial number is masked wherever a pad's id can be: the pads,
    /// a setup's sources and the reason it failed, a profile's text.
    #[test]
    fn the_bundle_holds_no_whole_serial_number() {
        const ID: &str = "serial:045e:0b12:3033363030303435";
        let setup: Setup = serde_json::from_value(json!({
            "name": "couch",
            "start": 1,
            "phase": "failed",
            "reason": format!("couldn't open {ID}: gone"),
            "sources": [{ "name": "primary", "pad": ID, "present": false, "no_card": false }],
            "sinks": [],
            "nodes": [],
        }))
        .expect("a setup as the daemon publishes one");
        let inputs = Inputs {
            pads: vec![Pad {
                battery: None,
                id: ID.into(),
                name: "Xbox Wireless Controller".into(),
                vendor: 0x045e,
                product: 0x0b12,
                connected: true,
                hidden: false,
                closed: false,
                setup: Some("couch".into()),
                rumble: Some(true),
                identify: true,
                bus: None,
                connection: None,
            }],
            setups: vec![setup],
            profiles: vec![Profile {
                name: "couch".into(),
                toml: format!("mode = \"unicast\"\npad = \"{ID}\"\n"),
                unset: Vec::new(),
                problem: None,
            }],
            ..Inputs::default()
        };
        let text = bundle(&inputs);
        assert!(!text.contains("3033363030303435"), "{text}");
        let value: Value = serde_json::from_str(&text).unwrap();
        let masked = "serial:045e:0b12:xxxx#1";
        assert_eq!(value["pads"][0]["id"], masked);
        assert_eq!(value["setups"][0]["sources"][0]["pad"], masked);
        assert_eq!(
            value["setups"][0]["reason"],
            format!("couldn't open {masked}: gone")
        );
        assert!(
            value["profiles"][0]["toml"]
                .as_str()
                .unwrap()
                .contains(masked),
            "{text}"
        );
    }

    #[test]
    fn the_daemon_section_says_whether_it_named_its_directory_and_not_where() {
        let inputs = Inputs {
            daemon: Some(DaemonState {
                version: "0.5.0".into(),
                realtime: true,
                hiding: Hiding::Service,
                config: "/home/someone/.config/ctrlassist".into(),
                hider_version: Some("0.5.0".into()),
                hider_socket: String::new(),
                audio: ctrlassist::Audio::Off {
                    reason: "looked for in /home/someone/pipewire".into(),
                },
            }),
            ..Inputs::default()
        };
        let text = bundle(&inputs);
        assert!(!text.contains("/home"), "{text}");
        assert!(!text.contains("someone"), "{text}");
        let value: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(
            value["daemon"],
            json!({
                "version": "0.5.0",
                "realtime": true,
                "hiding": "service",
                "config": true,
                "hider_version": "0.5.0",
                "audio": "off",
            })
        );
    }

    #[test]
    fn the_bundle_holds_each_section_and_no_whole_address() {
        let inputs = Inputs {
            made_by: MadeBy::Cli,
            session_type: Some("x11".into()),
            daemon_problem: Some(DaemonProblem::Unreachable),
            profiles: vec![Profile {
                name: "couch".into(),
                toml: "mode = \"priority\"\nprimary = \"0a:1b:2c:3d:4e:14\"\n".into(),
                unset: Vec::new(),
                problem: None,
            }],
            client_host: HostReport {
                kernel: Some("7.3.4".into()),
                uinput: true,
                ..HostReport::default()
            },
            ..Inputs::default()
        };
        let text = bundle(&inputs);
        let value: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(value["schema_version"], 2);
        assert_eq!(value["made_by"]["client"], "cli");
        assert_eq!(value["made_by"]["session_type"], "x11");
        assert_eq!(value["made_by"]["desktop"], Value::Null);
        assert_eq!(value["daemon_problem"], "unreachable");
        assert_eq!(value["daemon"], Value::Null);
        assert_eq!(value["parts"]["clients"], Value::Null);
        assert_eq!(value["hosts"]["daemon"], Value::Null);
        assert_eq!(value["hosts"]["client"]["kernel"], "7.3.4");
        assert_eq!(value["hosts"]["client"]["uinput"], true);
        assert_eq!(value["hosts"]["client"]["os_id"], Value::Null);
        assert!(value["pads"].as_array().unwrap().is_empty());
        let toml = value["profiles"][0]["toml"].as_str().unwrap();
        assert!(toml.contains("0a:1b:2c:xx:xx:xx#1"), "{toml}");
        assert!(!text.contains("3d:4e:14"));
    }

    fn state(hiding: Hiding) -> DaemonState {
        DaemonState {
            version: "0.5.1".into(),
            realtime: false,
            hiding,
            config: String::new(),
            hider_version: None,
            hider_socket: String::new(),
            audio: ctrlassist::Audio::Off {
                reason: String::new(),
            },
        }
    }

    /// Checks each word a part's state can have: the daemon's by why it
    /// is missing, and the hiding service's by what the daemon says of
    /// it, unknown with no daemon to say. A part holds its version and
    /// that word, and nothing a window shows.
    #[test]
    fn a_part_s_state_is_one_of_its_fixed_words() {
        let parts = |inputs: &Inputs| {
            let value: Value = serde_json::from_str(&bundle(inputs)).unwrap();
            value["parts"].clone()
        };
        for (problem, word) in [
            (None, "running"),
            (Some(DaemonProblem::Unreachable), "absent"),
            (Some(DaemonProblem::NoToken), "absent"),
            (Some(DaemonProblem::Incompatible), "incompatible"),
        ] {
            let inputs = Inputs {
                daemon_problem: problem,
                daemon_version: Some("0.4.9".into()),
                ..Inputs::default()
            };
            assert_eq!(
                parts(&inputs)["daemon"],
                json!({ "version": "0.4.9", "state": word })
            );
            assert_eq!(
                parts(&inputs)["hider"],
                json!({ "version": null, "state": "unknown" })
            );
        }
        for (hiding, word) in [
            (Hiding::Service, "running"),
            (Hiding::Grab, "absent"),
            (Hiding::Looking, "looking"),
        ] {
            let inputs = Inputs {
                daemon: Some(state(hiding)),
                ..Inputs::default()
            };
            assert_eq!(parts(&inputs)["hider"]["state"], word);
        }
        for (problem, word) in [
            (DaemonProblem::Unreachable, "unreachable"),
            (DaemonProblem::NoToken, "no-token"),
            (DaemonProblem::Incompatible, "incompatible"),
        ] {
            assert_eq!(problem.as_str(), word);
        }
    }

    /// Checks that the clients are listed by kind and version, each
    /// one that announces itself, and without a session's id.
    #[test]
    fn the_clients_are_listed_by_kind_and_version() {
        let client = |kind: &str| Client {
            kind: kind.into(),
            instance: "5f1b2c3d4e5f60718293a4b5c6d7e8f9".into(),
            version: "0.5.1".into(),
        };
        let inputs = Inputs {
            clients: Some(vec![client("tray"), client("tui"), client("tui")]),
            ..Inputs::default()
        };
        let text = bundle(&inputs);
        assert!(!text.contains("5f1b2c3d"), "{text}");
        let value: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(
            value["parts"]["clients"],
            json!([
                { "kind": "tray", "version": "0.5.1" },
                { "kind": "tui", "version": "0.5.1" },
                { "kind": "tui", "version": "0.5.1" },
            ])
        );
    }

    /// Checks that a pad's id is masked alike wherever it is: among the
    /// pads, and in the daemon's and the client's reports of its node,
    /// so that the three can be matched.
    #[test]
    fn a_pad_s_id_is_masked_alike_in_the_pads_and_both_host_reports() {
        const ID: &str = "address:0a:1b:2c:3d:4e:14";
        let host = || HostReport {
            nodes: vec![ctrlassist::HostNode {
                pad: ID.into(),
                driver: Some("nintendo".into()),
                event: ctrlassist::NodeAccess {
                    node: "/dev/input/event21".into(),
                    ..ctrlassist::NodeAccess::default()
                },
                raw: Vec::new(),
            }],
            ..HostReport::default()
        };
        let inputs = Inputs {
            pads: vec![Pad {
                battery: None,
                id: ID.into(),
                name: "Pro Controller".into(),
                vendor: 0x057e,
                product: 0x2009,
                connected: true,
                hidden: false,
                closed: true,
                setup: None,
                rumble: Some(true),
                identify: true,
                bus: None,
                connection: None,
            }],
            daemon_host: Some(host()),
            client_host: host(),
            ..Inputs::default()
        };
        let text = bundle(&inputs);
        assert!(!text.contains("3d:4e:14"), "{text}");
        let value: Value = serde_json::from_str(&text).unwrap();
        let masked = "address:0a:1b:2c:xx:xx:xx#1";
        assert_eq!(value["pads"][0]["id"], masked);
        assert_eq!(value["hosts"]["daemon"]["nodes"][0]["pad"], masked);
        assert_eq!(value["hosts"]["client"]["nodes"][0]["pad"], masked);
        assert_eq!(
            value["hosts"]["client"]["nodes"][0]["node"],
            "/dev/input/event21"
        );
    }
}
