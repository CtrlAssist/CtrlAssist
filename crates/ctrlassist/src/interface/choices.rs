//! What a pad is as a choice for a part of a profile: whether a start
//! could take it, and which other part a pick of it would move.

use crate::form::{Field, Kind, Values};
use crate::{Pad, Setup, SetupNode, binding};

/// Whether a profile could have a pad, as a choice of it says. An
/// interface has its own sentence and its own mark for each.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PadAvailability<'a> {
    /// Connected, and in no other profile's setup.
    Free,
    /// Known and not connected.
    Disconnected,
    /// In the setup of another profile, by its name, which is why a
    /// start would be refused.
    InSetup(&'a str),
    /// Connected, and closed to the daemon's user, as another user's
    /// pad is.
    Closed,
}

/// Whether the profile `profile` could have `pad`. A pad that isn't
/// connected is said so whichever setup is held for it; one its own
/// profile's setup has is free to it.
#[must_use]
pub fn pad_availability<'a>(pad: &'a Pad, profile: &str) -> PadAvailability<'a> {
    match pad.setup.as_deref() {
        _ if !pad.connected => PadAvailability::Disconnected,
        Some(other) if other != profile => PadAvailability::InSetup(other),
        None if pad.closed => PadAvailability::Closed,
        _ => PadAvailability::Free,
    }
}

/// The other pad field of the profile `name` that a pick of the pad
/// `id` for the field `key` would change, as [`binding::pick`] works
/// the pick out: the part the pad changes places with. Nothing where the
/// pick moves no other part.
#[must_use]
pub fn swapped_part<'f>(
    pads: &[Pad],
    setups: &[Setup],
    fields: &'f [Field],
    name: &str,
    values: &Values,
    key: &str,
    id: &str,
) -> Option<&'f Field> {
    let mut then = values.clone();
    binding::pick(pads, setups, fields, name, &mut then, key, id);
    fields.iter().find(|other| {
        other.kind == Kind::Pad
            && other.key != key
            && values.get(&other.key) != then.get(&other.key)
    })
}

/// One of the inputs or outputs a node of a running setup selects
/// between: who could have control.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ControlChoice<'a> {
    /// Its name, as the profile writes it and as it is asked for.
    pub name: &'a str,
    /// The pad behind it, by its id, where it is a part that has one.
    pub pad: Option<&'a str>,
    /// Whether control can be handed to it: not while it is a part
    /// whose pad left, which a mux doesn't hand over to.
    pub is_present: bool,
}

/// What `node` of `setup` selects between, in the order it has them,
/// which is the order its selection counts in.
#[must_use]
pub fn control_choices<'a>(setup: &'a Setup, node: &'a SetupNode) -> Vec<ControlChoice<'a>> {
    node.choices
        .iter()
        .map(|choice| {
            let source = setup.sources.iter().find(|source| source.name == *choice);
            ControlChoice {
                name: choice,
                pad: source.and_then(|source| source.pad.as_deref()),
                is_present: source.is_none_or(|source| source.present),
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::form;

    fn pad(id: &str, connected: bool, setup: Option<&str>) -> Pad {
        Pad {
            battery: None,
            id: id.to_string(),
            name: id.to_string(),
            vendor: 0x054c,
            product: 0x0ce6,
            connected,
            hidden: false,
            closed: false,
            setup: setup.map(str::to_string),
            rumble: Some(true),
            identify: true,
            bus: None,
            connection: None,
        }
    }

    #[test]
    fn a_pad_is_free_to_its_own_profile_and_taken_to_another() {
        let mine = pad("address:aa", true, Some("couch"));
        assert_eq!(pad_availability(&mine, "couch"), PadAvailability::Free);
        assert_eq!(
            pad_availability(&mine, "desk"),
            PadAvailability::InSetup("couch")
        );
        // One that left is disconnected, whichever setup is held for it.
        let left = pad("address:aa", false, Some("couch"));
        assert_eq!(
            pad_availability(&left, "desk"),
            PadAvailability::Disconnected
        );
        assert_eq!(
            pad_availability(&left, "couch"),
            PadAvailability::Disconnected
        );
        let mut theirs = pad("address:bb", true, None);
        assert_eq!(pad_availability(&theirs, "couch"), PadAvailability::Free);
        theirs.closed = true;
        assert_eq!(pad_availability(&theirs, "couch"), PadAvailability::Closed);
    }

    #[test]
    fn a_pick_of_the_other_part_s_pad_moves_that_part() {
        let fields = form::fields();
        let pads = [pad("address:aa", true, None), pad("address:bb", true, None)];
        let values = form::from_toml(
            &fields,
            "mode = \"toggle\"\nprimary = \"address:aa\"\nassist = \"address:bb\"\n",
        )
        .expect("a preset");
        let moved = |key, id| {
            swapped_part(&pads, &[], &fields, "couch", &values, key, id)
                .map(|field| field.key.as_str())
        };
        assert_eq!(moved("primary", "address:bb"), Some("assist"));
        assert_eq!(moved("assist", "address:aa"), Some("primary"));
        // Its own pad again moves nothing.
        assert_eq!(moved("primary", "address:aa"), None);
    }

    #[test]
    fn control_is_handed_only_to_a_part_whose_pad_is_there() {
        use crate::{Phase, SetupSource};
        let source = |name: &str, present| SetupSource {
            name: name.to_string(),
            pad: Some(format!("address:{name}")),
            present,
            no_card: false,
        };
        let setup = Setup {
            name: "couch".to_string(),
            start: 1,
            phase: Phase::Held,
            reason: None,
            sources: vec![source("primary", true), source("assist", false)],
            sinks: Vec::new(),
            nodes: vec![SetupNode {
                name: "mux".to_string(),
                choices: vec![
                    "primary".to_string(),
                    "assist".to_string(),
                    "virtual".to_string(),
                ],
                selected: 0,
            }],
            stale: false,
            behind: None,
        };
        assert_eq!(
            control_choices(&setup, &setup.nodes[0]),
            [
                ControlChoice {
                    name: "primary",
                    pad: Some("address:primary"),
                    is_present: true
                },
                ControlChoice {
                    name: "assist",
                    pad: Some("address:assist"),
                    is_present: false
                },
                // What isn't a part, as an output, is always there.
                ControlChoice {
                    name: "virtual",
                    pad: None,
                    is_present: true
                },
            ]
        );
    }
}
