//! The order things are listed in, and which profiles name a pad: one
//! place, so that a list reads the same on every interface.

use ctrlassist_protocol::profile::DEFAULT;

use super::status::{Status, plan, status};
use crate::{Pad, Profile, Setup};

/// The pads in the order they are listed: the connected ones first,
/// each group by name whatever its capitals, and then by id so that two
/// of one name keep their places.
#[must_use]
pub fn listed_pads(pads: &[Pad]) -> Vec<&Pad> {
    let mut sorted: Vec<&Pad> = pads.iter().collect();
    sorted.sort_by(|a, b| {
        b.connected
            .cmp(&a.connected)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
            .then_with(|| a.id.cmp(&b.id))
    });
    sorted
}

/// The setups in the order their virtual pads are listed: by name.
#[must_use]
pub fn listed_setups(setups: &[Setup]) -> Vec<&Setup> {
    let mut sorted: Vec<&Setup> = setups.iter().collect();
    sorted.sort_by(|a, b| a.name.cmp(&b.name));
    sorted
}

/// The names a list of profiles has, in its order: every kept profile,
/// every one of `held`, which an interface holds and the daemon doesn't
/// keep yet, and every setup whose profile is gone, so that it can
/// still be stopped. Those with a setup come first, and among each the
/// default profile and then the rest by name.
#[must_use]
pub fn listed_profiles<'a>(
    profiles: &'a [Profile],
    setups: &'a [Setup],
    held: impl IntoIterator<Item = &'a str>,
) -> Vec<&'a str> {
    let mut names: Vec<&str> = profiles
        .iter()
        .map(|profile| profile.name.as_str())
        .chain(held)
        .chain(setups.iter().map(|setup| setup.name.as_str()))
        .collect();
    let runs = |name: &str| setups.iter().any(|setup| setup.name == name);
    names.sort_unstable_by(|a, b| {
        runs(b)
            .cmp(&runs(a))
            .then_with(|| (*a != DEFAULT).cmp(&(*b != DEFAULT)))
            .then_with(|| a.cmp(b))
    });
    names.dedup();
    names
}

/// A profile that names a pad.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PadUse<'a> {
    /// The profile.
    pub profile: &'a Profile,
    /// The part the pad plays there, as the profile writes it.
    pub part: String,
    /// How the profile is.
    pub status: Status,
}

/// The kept profiles that name `pad`, by its id or by its model, each
/// with the part it plays there and how the profile is. One with its
/// pads still to choose is among them for the pads it does name; one
/// the daemon finds wrong names no pad that can be told.
#[must_use]
pub fn profiles_naming<'a>(
    pad: &Pad,
    profiles: &'a [Profile],
    setups: &[Setup],
    pads: &[Pad],
) -> Vec<PadUse<'a>> {
    profiles
        .iter()
        .filter_map(|profile| {
            let (plan, unset) = plan(profile)?;
            let source = plan
                .sources
                .iter()
                .find(|source| source.pad.matches(&pad.id, pad.vendor, pad.product))?;
            Some(PadUse {
                profile,
                part: source.name.clone(),
                status: status(&profile.name, Some(&plan), unset, setups, pads),
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Phase;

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
            bus: None,
            connection: None,
        }
    }

    fn profile(name: &str, toml: &str, unset: &[&str]) -> Profile {
        Profile {
            name: name.to_string(),
            toml: toml.to_string(),
            problem: None,
            unset: unset.iter().map(|key| (*key).to_string()).collect(),
        }
    }

    fn setup(name: &str) -> Setup {
        Setup {
            name: name.to_string(),
            start: 1,
            phase: Phase::Running,
            reason: None,
            sources: Vec::new(),
            sinks: Vec::new(),
            nodes: Vec::new(),
            stale: false,
            behind: None,
        }
    }

    #[test]
    fn pads_are_listed_connected_first_and_by_name_whatever_its_capitals() {
        let pads = [
            pad("address:cc", "xbox pad", true),
            pad("address:bb", "8BitDo", false),
            pad("address:aa", "DualSense", true),
            pad("address:ab", "DualSense", true),
        ];
        let ids: Vec<&str> = listed_pads(&pads)
            .into_iter()
            .map(|pad| pad.id.as_str())
            .collect();
        assert_eq!(
            ids,
            ["address:aa", "address:ab", "address:cc", "address:bb"]
        );
    }

    #[test]
    fn profiles_are_listed_running_first_then_the_default_then_by_name() {
        let profiles = [
            profile("couch", "", &[]),
            profile("default", "", &[]),
            profile("arcade", "", &[]),
        ];
        assert_eq!(
            listed_profiles(&profiles, &[], []),
            ["default", "arcade", "couch"]
        );
        // One that runs comes first, one whose profile is gone among
        // them, and one held and not kept yet is listed with the rest.
        let setups = [setup("couch"), setup("gone")];
        assert_eq!(
            listed_profiles(&profiles, &setups, ["new", "couch"]),
            ["couch", "gone", "default", "arcade", "new"]
        );
        let by_name: Vec<&str> = listed_setups(&setups)
            .into_iter()
            .map(|setup| setup.name.as_str())
            .collect();
        assert_eq!(by_name, ["couch", "gone"]);
    }

    #[test]
    fn a_pad_is_named_by_its_id_or_its_model_and_not_by_a_profile_that_is_wrong() {
        let mine = pad("address:aa", "DualSense", true);
        let other = pad("address:bb", "DualSense", true);
        let pads = [mine.clone(), other];
        let profiles = [
            profile(
                "by-id",
                "mode = \"toggle\"\nprimary = \"address:aa\"\nassist = \"address:bb\"\n",
                &[],
            ),
            profile(
                "by-model",
                "mode = \"toggle\"\nprimary = \"address:bb\"\nassist = \"model:054c:0ce6\"\n",
                &[],
            ),
            profile(
                "half",
                "mode = \"toggle\"\nprimary = \"address:aa\"\n",
                &["assist"],
            ),
            profile("wrong", "mode = 3\n", &[]),
            profile(
                "elsewhere",
                "mode = \"toggle\"\nprimary = \"address:cc\"\nassist = \"address:dd\"\n",
                &[],
            ),
        ];
        let naming: Vec<(&str, String, Status)> = profiles_naming(&mine, &profiles, &[], &pads)
            .into_iter()
            .map(|named| (named.profile.name.as_str(), named.part, named.status))
            .collect();
        assert_eq!(
            naming,
            [
                ("by-id", "primary".to_string(), Status::Ready),
                ("by-model", "assist".to_string(), Status::Ready),
                ("half", "primary".to_string(), Status::NotSetUp),
            ]
        );
    }
}
