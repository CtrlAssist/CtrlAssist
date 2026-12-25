//! What the client mirrors of the daemon at one moment, and what the
//! interface reads from it: the pads in the order they are listed, how
//! each profile is, what a pad or a profile is called.

use ctrlassist::form::{self, Field};
use ctrlassist::{DaemonClient, DaemonState, Hiding, Pad, Phase, Profile, Setup};
use ctrlassist_protocol::profile::PadRef;

/// The bus numbers the kernel gives the two a pad is usually on.
const BUS_USB: u16 = 3;
const BUS_BLUETOOTH: u16 = 5;

/// What the client mirrors right now.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct View {
    /// Whether the daemon's presence is known: a client that has just
    /// started reads no daemon before it has looked, so until this is
    /// set a view with no daemon in it doesn't say the daemon is away.
    pub known: bool,
    /// Whether the daemon is there.
    pub alive: bool,
    /// Whether the mirror holds all the daemon has published.
    pub hydrated: bool,
    /// The daemon's version, when it isn't one this command can talk to.
    pub mismatch: Option<String>,
    /// The daemon's own state.
    pub daemon: Option<DaemonState>,
    /// The pads the daemon knows.
    pub pads: Vec<Pad>,
    /// The profiles it keeps.
    pub profiles: Vec<Profile>,
    /// The setups that exist.
    pub setups: Vec<Setup>,
    /// A preset's fields, as the daemon serves them. Asked for by the
    /// loop that follows the daemon, not mirrored.
    pub fields: Vec<Field>,
}

/// How a profile is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    /// Its setup is on its way to running.
    Starting,
    /// Its setup runs, with its virtual pads there.
    Running,
    /// Its setup waits for a pad that left.
    Held,
    /// Its setup stopped working; stopping it clears it.
    Failed,
    /// Its pads are still to choose.
    NotSetUp,
    /// The daemon can't run it as it is written.
    Wrong,
    /// It isn't running.
    Stopped,
}

impl Status {
    /// The word a person reads.
    #[must_use]
    pub fn word(self) -> &'static str {
        match self {
            Self::Starting => "Starting",
            Self::Running => "Running",
            Self::Held => "Held",
            Self::Failed => "Failed",
            Self::NotSetUp => "Not set up",
            Self::Wrong => "Wrong",
            Self::Stopped => "Stopped",
        }
    }

    /// Its mark in a list, each of a shape of its own so that none rests
    /// on its color: the tray's, and a blank for one that isn't running.
    #[must_use]
    pub fn mark(self) -> &'static str {
        match self {
            Self::Starting => "⟳",
            Self::Running => "▶",
            Self::Held => "⏸",
            Self::Failed => "■",
            Self::NotSetUp => "○",
            Self::Wrong => "!",
            Self::Stopped => " ",
        }
    }

    /// Whether a setup of the profile exists, in whatever phase.
    #[must_use]
    pub fn exists(self) -> bool {
        matches!(
            self,
            Self::Starting | Self::Running | Self::Held | Self::Failed
        )
    }
}

/// A virtual pad that exists now.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VirtualPad {
    /// The name it is asked for by: `virtual:<setup>/<sink>`.
    pub id: String,
    /// The setup that made it.
    pub setup: String,
    /// Its name in the setup's profile.
    pub sink: String,
    /// What it presents itself as.
    pub identity: String,
    /// Its event node.
    pub node: String,
    /// The battery it says it has, to games: the lowest of the pads
    /// behind it, for an identity that has one.
    pub battery: Option<ctrlassist::Battery>,
}

/// One line of the Pads page's list.
#[derive(Clone, Debug, PartialEq)]
pub enum PadRow<'a> {
    /// A pad the daemon knows.
    Known(&'a Pad),
    /// A virtual pad.
    Virtual(VirtualPad),
}

impl PadRow<'_> {
    /// What the row is asked for by.
    #[must_use]
    pub fn id(&self) -> &str {
        match self {
            Self::Known(pad) => &pad.id,
            Self::Virtual(pad) => &pad.id,
        }
    }
}

/// A few characters that tell a pad from another of its model: the end
/// of whatever it is known by, when that is its own (an address, a
/// serial number, a port) and not just its model. As the window's.
#[must_use]
pub fn tag_of(id: &str) -> String {
    if id.starts_with("model:") {
        return String::new();
    }
    let own = id.split_once(':').map_or(id, |(_, own)| own);
    let tail: Vec<char> = own.chars().rev().take(5).collect();
    tail.into_iter().rev().collect()
}

/// A pad's name with its tag, as a list and a pick say it.
#[must_use]
pub fn pad_label(pad: &Pad) -> String {
    let tag = tag_of(&pad.id);
    if tag.is_empty() {
        pad.name.clone()
    } else {
        format!("{} ·{tag}", pad.name)
    }
}

/// How a pad is connected, or nothing where the daemon doesn't say.
#[must_use]
pub fn connection(pad: &Pad) -> &'static str {
    match pad.bus {
        Some(BUS_USB) => "USB",
        Some(BUS_BLUETOOTH) => "Bluetooth",
        _ => "",
    }
}

/// How pads are kept from games, as the daemon's line says it.
#[must_use]
pub fn hiding_word(hiding: Hiding) -> &'static str {
    match hiding {
        Hiding::Service => "hiding service",
        Hiding::Grab => "grab only",
        // Looking, and any a later daemon adds.
        _ => "looking for the hiding service",
    }
}

impl View {
    /// What `daemon` mirrors now, with the fields it was last served.
    #[must_use]
    pub fn of(daemon: &DaemonClient, fields: &[Field]) -> Self {
        let mut view = Self {
            // Known first, so that the two reads agree: a daemon found
            // between them reads as there.
            known: daemon.is_presence_known(),
            alive: daemon.is_available(),
            hydrated: daemon.is_hydrated(),
            mismatch: daemon
                .service_info()
                .map(|info| info.version)
                .filter(|theirs| {
                    !ctrlassist_protocol::is_compatible(ctrlassist_protocol::VERSION, theirs)
                }),
            daemon: daemon.daemon_state().ok().flatten(),
            pads: daemon.list_pads().unwrap_or_default(),
            profiles: daemon.list_profiles().unwrap_or_default(),
            setups: daemon.list_setups().unwrap_or_default(),
            fields: fields.to_vec(),
        };
        // Each of these is a read of its own, and the client empties its
        // mirror of a daemon that goes between two of them. It drops both
        // flags as it does, so read again they tell a view read across
        // that from one of a daemon that is there with nothing: it is a
        // view of a daemon that is away.
        view.alive &= daemon.is_available();
        view.hydrated &= daemon.is_hydrated();
        view
    }

    /// Whether there is anything to show and act on: the daemon is
    /// there, on a version this command can talk to, and all it has
    /// published has arrived.
    #[must_use]
    pub fn ready(&self) -> bool {
        self.alive && self.hydrated && self.mismatch.is_none()
    }

    /// The setup running the profile `name`.
    #[must_use]
    pub fn setup(&self, name: &str) -> Option<&Setup> {
        self.setups.iter().find(|setup| setup.name == name)
    }

    /// The profile `name`.
    #[must_use]
    pub fn profile(&self, name: &str) -> Option<&Profile> {
        self.profiles.iter().find(|profile| profile.name == name)
    }

    /// The pad known by `id`.
    #[must_use]
    pub fn pad(&self, id: &str) -> Option<&Pad> {
        self.pads.iter().find(|pad| pad.id == id)
    }

    /// The one pad `named` is, read as the daemon reads it: by its id,
    /// or by a bare address, either with its address or its numbers in
    /// capitals.
    pub fn pad_exactly(&self, named: &str) -> Option<&Pad> {
        self.pad(named).or_else(|| match PadRef::parse(named)? {
            PadRef::Exact(id) => self.pad(&id),
            PadRef::Model(..) => None,
        })
    }

    /// The pad a profile would take for `named`: the one it names, or
    /// for `model:<vendor>:<product>` the first listed pad of that
    /// model. For a pick, which shows where a part's pad is and swaps
    /// two parts' pads; what a part is called is [`Self::pad_name`]'s.
    #[must_use]
    pub fn pad_named(&self, named: &str) -> Option<&Pad> {
        if let Some(pad) = self.pad_exactly(named) {
            return Some(pad);
        }
        let PadRef::Model(vendor, product) = PadRef::parse(named)? else {
            return None;
        };
        self.listed_pads().into_iter().find_map(|row| match row {
            PadRow::Known(pad) if (pad.vendor, pad.product) == (vendor, product) => Some(pad),
            _ => None,
        })
    }

    /// What to call the pad a profile or a setup names by `id`: its name
    /// and tag where it is known, and the id itself where it isn't, as
    /// for "any pad of this model".
    #[must_use]
    pub fn pad_name(&self, id: &str) -> String {
        self.pad_exactly(id)
            .map_or_else(|| id.to_string(), pad_label)
    }

    /// How the profile is.
    #[must_use]
    pub fn status(&self, profile: &Profile) -> Status {
        if let Some(setup) = self.setup(&profile.name) {
            return match setup.phase {
                Phase::Running => Status::Running,
                Phase::Held => Status::Held,
                Phase::Failed => Status::Failed,
                // Starting, and any phase a later daemon adds.
                _ => Status::Starting,
            };
        }
        if !profile.unset.is_empty() {
            Status::NotSetUp
        } else if profile.problem.is_some() {
            Status::Wrong
        } else {
            Status::Stopped
        }
    }

    /// The profiles in the order they are listed: those with a setup
    /// first, then the rest, each by name.
    #[must_use]
    pub fn listed_profiles(&self) -> Vec<&Profile> {
        let mut profiles: Vec<&Profile> = self.profiles.iter().collect();
        profiles.sort_by(|a, b| {
            let rank = |profile: &Profile| !self.status(profile).exists();
            rank(a).cmp(&rank(b)).then_with(|| a.name.cmp(&b.name))
        });
        profiles
    }

    /// The Pads page's rows: connected pads, then the remembered ones,
    /// each by name and then by id so that two of one name keep their
    /// places, then the virtual pads that exist.
    #[must_use]
    pub fn listed_pads(&self) -> Vec<PadRow<'_>> {
        let mut pads: Vec<&Pad> = self.pads.iter().collect();
        pads.sort_by(|a, b| {
            b.connected
                .cmp(&a.connected)
                .then_with(|| a.name.cmp(&b.name))
                .then_with(|| a.id.cmp(&b.id))
        });
        let mut rows: Vec<PadRow<'_>> = pads.into_iter().map(PadRow::Known).collect();
        for setup in &self.setups {
            for sink in &setup.sinks {
                let Some(node) = &sink.node else { continue };
                rows.push(PadRow::Virtual(VirtualPad {
                    id: ctrlassist_protocol::rpc::virtual_pad(&setup.name, &sink.name),
                    setup: setup.name.clone(),
                    sink: sink.name.clone(),
                    identity: sink.identity.clone(),
                    node: node.clone(),
                    battery: sink.battery,
                }));
            }
        }
        rows
    }

    /// The profiles that name the pad `id`, each with the part the pad
    /// plays there: a preset's key or a source's name.
    #[must_use]
    pub fn profiles_naming(&self, id: &str) -> Vec<(&Profile, String)> {
        let mut naming = Vec::new();
        for profile in &self.profiles {
            let Ok(table) = profile.toml.parse::<toml::Table>() else {
                continue;
            };
            let is_it = |value: &toml::Value| {
                value.as_str().is_some_and(|named| {
                    named == id || PadRef::parse(named) == Some(PadRef::Exact(id.to_string()))
                })
            };
            for (key, value) in &table {
                if is_it(value) {
                    naming.push((profile, key.clone()));
                }
            }
            if let Some(sources) = table.get("source").and_then(toml::Value::as_table) {
                for (name, source) in sources {
                    if source.get("pad").is_some_and(is_it) {
                        naming.push((profile, name.clone()));
                    }
                }
            }
        }
        naming
    }

    /// The values a form shows for the profile, or nothing for one a
    /// form can't show: a profile in the full form, or one read before
    /// the daemon served its fields.
    #[must_use]
    pub fn form_of(&self, profile: &Profile) -> Option<form::Values> {
        if self.fields.is_empty() {
            return None;
        }
        form::from_toml(&self.fields, &profile.toml)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use ctrlassist::{SetupNode, SetupSink, SetupSource};

    use super::*;

    pub(crate) const DUALSENSE: &str = "address:0a:1b:2c:3d:4e:14";
    pub(crate) const XBOX: &str = "serial:045e:0b12:3039";
    pub(crate) const EIGHTBITDO: &str = "address:e4:17:d8:01:02:03";

    pub(crate) fn pad(id: &str, name: &str, connected: bool, setup: Option<&str>) -> Pad {
        Pad {
            battery: None,
            id: id.to_string(),
            name: name.to_string(),
            vendor: 0x054c,
            product: 0x0ce6,
            connected,
            hidden: setup.is_some(),
            closed: false,
            setup: setup.map(str::to_string),
            rumble: Some(true),
            identify: true,
            bus: Some(BUS_USB),
        }
    }

    pub(crate) fn profile(name: &str, toml: &str) -> Profile {
        Profile {
            name: name.to_string(),
            toml: toml.to_string(),
            problem: None,
            unset: Vec::new(),
        }
    }

    /// A toggle over the DualSense and the Xbox pad, running as `phase`.
    pub(crate) fn couch(phase: Phase) -> Setup {
        Setup {
            name: "couch".to_string(),
            start: 1,
            phase,
            reason: None,
            sources: vec![
                SetupSource {
                    name: "assist".to_string(),
                    pad: Some(XBOX.to_string()),
                    present: true,
                    no_card: false,
                },
                SetupSource {
                    name: "primary".to_string(),
                    pad: Some(DUALSENSE.to_string()),
                    present: phase != Phase::Held,
                    no_card: false,
                },
            ],
            sinks: vec![SetupSink {
                battery: None,
                name: "virtual".to_string(),
                identity: "xbox".to_string(),
                node: Some("/dev/input/event27".to_string()),
                speakers: Vec::new(),
                microphones: Vec::new(),
                haptics: Vec::new(),
            }],
            nodes: vec![SetupNode {
                name: "mux".to_string(),
                choices: vec!["primary".to_string(), "assist".to_string()],
                selected: 0,
            }],
            stale: false,
        }
    }

    pub(crate) const COUCH: &str = "mode = \"toggle\"\nprimary = \"0a:1b:2c:3d:4e:14\"\nassist = \"serial:045e:0b12:3039\"\nidentity = \"xbox\"\n";
    pub(crate) const FULL: &str =
        "[source.one]\npad = \"0a:1b:2c:3d:4e:14\"\n\n[sink.out]\ninput = \"one\"\n";

    /// A daemon with three pads and three profiles, `couch` running as
    /// `phase` says, or not at all.
    pub(crate) fn view(couch_is: Option<Phase>) -> View {
        let taken = couch_is.map(|_| "couch");
        View {
            known: true,
            alive: true,
            hydrated: true,
            mismatch: None,
            daemon: Some(DaemonState {
                version: ctrlassist_protocol::VERSION.to_string(),
                realtime: true,
                hiding: Hiding::Service,
                config: "/home/alice/.config/ctrlassist".to_string(),
                hider_version: None,
                hider_socket: String::new(),
                audio: ctrlassist::Audio::Idle,
            }),
            pads: vec![
                pad(EIGHTBITDO, "8BitDo Pro 2", false, None),
                pad(XBOX, "Xbox Wireless Controller", true, taken),
                pad(DUALSENSE, "DualSense Wireless Controller", true, taken),
            ],
            profiles: vec![
                profile("default", "mode = \"priority\"\n"),
                profile("couch", COUCH),
                profile("graph", FULL),
            ],
            setups: couch_is.map(couch).into_iter().collect(),
            fields: form::fields(),
        }
    }

    #[test]
    fn pads_are_listed_connected_first_then_remembered_then_virtual() {
        let stopped = view(None);
        let view = view(Some(Phase::Running));
        let ids: Vec<String> = view
            .listed_pads()
            .iter()
            .map(|row| row.id().to_string())
            .collect();
        assert_eq!(ids, [DUALSENSE, XBOX, EIGHTBITDO, "virtual:couch/virtual"]);
        // With nothing running there is no virtual pad.
        assert_eq!(stopped.listed_pads().len(), 3);
    }

    #[test]
    fn profiles_are_listed_with_those_that_have_a_setup_first() {
        let mut view = view(Some(Phase::Held));
        view.profiles[0].unset = vec!["primary".to_string(), "assist".to_string()];
        let listed: Vec<(&str, Status)> = view
            .listed_profiles()
            .into_iter()
            .map(|profile| (profile.name.as_str(), view.status(profile)))
            .collect();
        assert_eq!(
            listed,
            [
                ("couch", Status::Held),
                ("default", Status::NotSetUp),
                ("graph", Status::Stopped),
            ]
        );
    }

    #[test]
    fn a_pad_is_told_from_another_of_its_model_by_a_tag() {
        assert_eq!(tag_of(DUALSENSE), "4e:14");
        assert_eq!(tag_of("model:054c:0ce6"), "");
        let view = view(None);
        assert_eq!(
            view.pad_name(DUALSENSE),
            "DualSense Wireless Controller ·4e:14"
        );
        // One the daemon doesn't know is called what the profile calls it.
        assert_eq!(view.pad_name("model:054c:0ce6"), "model:054c:0ce6");
        // A profile may name a pad by its bare address.
        assert_eq!(
            view.pad_name("0a:1b:2c:3d:4e:14"),
            "DualSense Wireless Controller ·4e:14"
        );
    }

    #[test]
    fn the_profiles_that_name_a_pad_say_its_part_in_each() {
        let view = view(None);
        let naming: Vec<(&str, String)> = view
            .profiles_naming(DUALSENSE)
            .into_iter()
            .map(|(profile, part)| (profile.name.as_str(), part))
            .collect();
        // By its bare address in a preset, and as a source in the full form.
        assert_eq!(
            naming,
            [
                ("couch", "primary".to_string()),
                ("graph", "one".to_string())
            ]
        );
        assert!(view.profiles_naming(EIGHTBITDO).is_empty());
    }

    /// The daemon reads an address, and a name's vendor and product, in
    /// either case, so a pad written in capitals is the pad it binds.
    #[test]
    fn a_pad_a_profile_names_in_capitals_is_the_pad_the_daemon_binds() {
        let mut view = view(None);
        view.profiles = vec![profile(
            "loud",
            "mode = \"toggle\"\nprimary = \"0A:1B:2C:3D:4E:14\"\nassist = \"serial:045E:0B12:3039\"\n",
        )];
        for (written, id) in [
            ("0A:1B:2C:3D:4E:14", DUALSENSE),
            ("address:0A:1B:2C:3D:4E:14", DUALSENSE),
            ("serial:045E:0B12:3039", XBOX),
        ] {
            assert_eq!(view.pad_named(written).map(|pad| pad.id.as_str()), Some(id));
            assert_eq!(view.pad_name(written), pad_label(view.pad(id).unwrap()));
        }
        // Any pad of a model, its numbers in capitals, is the first
        // listed of that model.
        assert_eq!(
            view.pad_named("model:054C:0CE6"),
            view.pad_named("model:054c:0ce6")
        );
        assert!(view.pad_named("model:054C:0CE6").is_some());
        let parts = |id| -> Vec<String> {
            view.profiles_naming(id)
                .into_iter()
                .map(|(_, part)| part)
                .collect()
        };
        assert_eq!(parts(DUALSENSE), ["primary"]);
        assert_eq!(parts(XBOX), ["assist"]);
    }

    #[test]
    fn a_form_shows_a_preset_and_nothing_of_the_full_form() {
        let view = view(None);
        let couch = view.form_of(view.profile("couch").unwrap()).unwrap();
        assert_eq!(couch.get("mode").map(String::as_str), Some("toggle"));
        assert_eq!(couch.get("identity").map(String::as_str), Some("xbox"));
        assert!(view.form_of(view.profile("graph").unwrap()).is_none());
    }
}
