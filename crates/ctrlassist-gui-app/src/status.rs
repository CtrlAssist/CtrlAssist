//! How a profile is, in a word: what the Profiles list says under its
//! name, and what a pad's detail says beside each profile that names
//! the pad. One place, so the two can't disagree.

use ctrlassist::{Pad, Phase, Profile, Setup, binding};
use ctrlassist_protocol::profile::{PadRef, Plan};
use gettextrs::gettext;

/// How a profile is. Logic goes by this, and only [`word`](Self::word)
/// is shown, so a translated word can't change what the window does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    /// Its setup is on its way to running.
    Starting,
    /// Its setup runs, with its virtual pads there.
    Running,
    /// Its setup waits for a pad that left.
    Held,
    /// Its setup stopped working; Stop clears it.
    Failed,
    /// Its pads are still to choose.
    NotSetUp,
    /// The daemon can't run it as it is written.
    Wrong,
    /// Every pad it names is connected and in no setup.
    Ready,
    /// A pad it names is away, or in a setup.
    Waiting,
    /// A change the window holds isn't a profile yet.
    Unfinished,
    /// Something asked of it from the window is still on its way: a
    /// change, a start, a copy or a delete.
    Saving,
    /// A change to it was kept, and the setup running it is taking it
    /// up, which may be a restart.
    Applying,
}

impl Status {
    /// The word a person reads.
    #[must_use]
    pub fn word(self) -> String {
        match self {
            Self::Starting => gettext("Starting"),
            Self::Running => gettext("Running"),
            Self::Held => gettext("Held"),
            Self::Failed => gettext("Failed"),
            Self::NotSetUp => gettext("Not set up"),
            Self::Wrong => gettext("Wrong"),
            Self::Ready => gettext("Ready"),
            Self::Waiting => gettext("Waiting"),
            Self::Unfinished => gettext("Unfinished"),
            Self::Saving => gettext("Saving…"),
            Self::Applying => gettext("Applying…"),
        }
    }

    /// The tone it is shown in: a chip's tones, with `neutral` for the
    /// faint one.
    #[must_use]
    pub fn tone(self) -> &'static str {
        match self {
            Self::Running => "success",
            Self::Held | Self::Unfinished => "warn",
            Self::Failed | Self::Wrong => "danger",
            Self::Starting | Self::Ready => "info",
            Self::NotSetUp | Self::Waiting | Self::Saving | Self::Applying => "neutral",
        }
    }
}

/// The profile worked out, and whether its pads are still to choose.
/// The daemon keeps a preset that lacks only its pads, as not set up;
/// it is worked out here with stand-ins in their places, which are then
/// left out, so that the pads it does name can be told. Nothing for a
/// profile the daemon finds wrong.
#[must_use]
pub fn plan_of(profile: &Profile) -> Option<(Plan, bool)> {
    if let Ok(plan) = ctrlassist_protocol::profile::Profile::check(&profile.toml) {
        return Some((plan, false));
    }
    if profile.unset.is_empty() {
        return None;
    }
    let mut table: toml::Table = profile.toml.parse().ok()?;
    for (at, key) in profile.unset.iter().enumerate() {
        table.insert(
            key.clone(),
            toml::Value::String(format!("model:0000:{:04x}", at + 1)),
        );
    }
    let mut plan = ctrlassist_protocol::profile::Profile::check(&table.to_string()).ok()?;
    plan.sources
        .retain(|source| !profile.unset.contains(&source.name));
    Some((plan, true))
}

/// How the profile `name` is. `plan` is the profile worked out, or
/// nothing for one the daemon finds wrong; `unset`, that its pads are
/// still to choose.
///
/// A profile that runs says its setup's phase. One that doesn't is not
/// set up while its pads are still to choose, ready when every pad it
/// names is connected and in no setup, and waits for a pad otherwise.
#[must_use]
pub fn of(name: &str, plan: Option<&Plan>, unset: bool, setups: &[Setup], pads: &[Pad]) -> Status {
    if let Some(setup) = setups.iter().find(|setup| setup.name == name) {
        return match setup.phase {
            Phase::Running => Status::Running,
            Phase::Held => Status::Held,
            Phase::Failed => Status::Failed,
            // Starting, and any phase a later daemon adds.
            _ => Status::Starting,
        };
    }
    if unset {
        return Status::NotSetUp;
    }
    let Some(plan) = plan else {
        return Status::Wrong;
    };
    // Each part a pad of its own, as a start would bind them.
    let parts: Vec<(&str, &PadRef)> = plan
        .sources
        .iter()
        .map(|source| (source.name.as_str(), &source.pad))
        .collect();
    if binding::is_ready(pads, &parts) {
        Status::Ready
    } else {
        Status::Waiting
    }
}

/// A source's name as a row says it: `primary` as "Primary".
#[must_use]
pub fn capitalized(name: &str) -> String {
    let mut letters = name.chars();
    letters
        .next()
        .map(|first| first.to_uppercase().chain(letters).collect())
        .unwrap_or_default()
}

/// An identity as a sentence says it: `dualsense` as "DualSense".
#[must_use]
pub fn identity(id: &str) -> &str {
    match id {
        "xbox" => "Xbox",
        "dualsense" => "DualSense",
        "steam-controller" => "Steam Controller",
        other => other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pad(id: &str, setup: Option<&str>) -> Pad {
        Pad {
            battery: None,
            id: id.to_string(),
            name: id.to_string(),
            vendor: 0x054c,
            product: 0x0ce6,
            connected: true,
            hidden: false,
            closed: false,
            setup: setup.map(str::to_string),
            rumble: Some(true),
            identify: true,
            bus: None,
            connection: None,
        }
    }

    /// Two parts named by one model are two pads of it: ready with two
    /// free, waiting with one, as the tray says it too.
    #[test]
    fn two_parts_of_one_model_need_two_free_pads_to_be_ready() {
        let toml =
            "mode = \"toggle\"\nprimary = \"model:054c:0ce6\"\nassist = \"model:054c:0ce6\"\n";
        let plan = ctrlassist_protocol::profile::Profile::check(toml).expect("a profile");
        let one = [pad("address:aa", None), pad("address:bb", Some("desk"))];
        assert_eq!(of("couch", Some(&plan), false, &[], &one), Status::Waiting);
        let two = [pad("address:aa", None), pad("address:bb", None)];
        assert_eq!(of("couch", Some(&plan), false, &[], &two), Status::Ready);
        // One this user may not open is no pad of the two.
        let mut closed = two;
        closed[1].closed = true;
        assert_eq!(
            of("couch", Some(&plan), false, &[], &closed),
            Status::Waiting
        );
    }

    /// A part named by model takes no pad another part names by its id,
    /// though it comes first in order: the daemon binds the parts named
    /// by id first. So the profile is ready with a second pad of the
    /// model, and waits without one.
    #[test]
    fn a_part_named_by_model_leaves_the_pads_named_by_id() {
        let toml =
            "mode = \"toggle\"\nassist = \"model:054c:0ce6\"\nprimary = \"serial:054c:0ce6:aa\"\n";
        let plan = ctrlassist_protocol::profile::Profile::check(toml).expect("a profile");
        let two = [
            pad("serial:054c:0ce6:aa", None),
            pad("serial:054c:0ce6:bb", None),
        ];
        assert_eq!(of("couch", Some(&plan), false, &[], &two), Status::Ready);
        let one = [pad("serial:054c:0ce6:aa", None)];
        assert_eq!(of("couch", Some(&plan), false, &[], &one), Status::Waiting);
    }
}
