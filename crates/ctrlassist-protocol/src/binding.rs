//! Which pad each part of a profile gets.
//!
//! The daemon binds a profile's parts to pads when the profile starts,
//! and a client shows what a start would bind before it happens. Both
//! call this module, so they follow one rule.
//!
//! The rule has two passes. First each part that names a pad exactly
//! has that pad. Then each part that names a model, in the order the
//! parts are given, has the earliest pad of the model to have connected
//! that is free, that no part names exactly and that no part before it
//! took.
//!
//! [`bind`] is the rule, over pads read as [`Candidate`]s, and what the
//! daemon calls. The functions after it are a client's, over the pads
//! and the setups the daemon publishes: what a start would bind
//! ([`pads_bound`]), what a profile's parts have while it runs
//! ([`pads_taken`]), what to show for each ([`pads_meant`]), whether it
//! could start ([`is_ready`]), and a pick of a pad for one part worked
//! into the others ([`pick`]).

use std::collections::BTreeMap;

use crate::form::{Field, Kind, PRESET, Values};
use crate::payload::{Pad, Setup};
use crate::profile::PadRef;

/// A pad as the binding reads it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Candidate<'a> {
    /// The id the pad is known by.
    pub id: &'a str,
    /// The pad's vendor number.
    pub vendor: u16,
    /// The pad's product number.
    pub product: u16,
    /// Whether a part that names the pad's model may take it: it is
    /// connected, open to the daemon's user, and in no setup.
    pub free: bool,
    /// Where the pad stands in the order the pads connected, lower
    /// being earlier. Pads without one come last, in the order given.
    pub connection: Option<u64>,
}

impl<'a> Candidate<'a> {
    /// Reads a published pad as a candidate. A pad of the setup `own`
    /// counts as free, as a restart of that setup frees it.
    #[must_use]
    pub fn from_pad(pad: &'a Pad, own: Option<&str>) -> Self {
        Self {
            id: &pad.id,
            vendor: pad.vendor,
            product: pad.product,
            free: pad.connected
                && !pad.closed
                && (pad.setup.is_none() || pad.setup.as_deref() == own),
            connection: pad.connection,
        }
    }
}

/// A part of a profile to find a pad for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Part<'a> {
    /// The pad the part names.
    pub wanted: &'a PadRef,
    /// What the part has already, if that is settled: a running setup's
    /// part that keeps its pad through a change, or keeps waiting for
    /// one. `None` for a part to bind as a start does.
    pub kept: Option<Option<&'a str>>,
}

/// Returns the pads that `wanted` names exactly. Each is its part's, and
/// no part that names a model takes it.
pub fn named_exactly<'a>(wanted: impl IntoIterator<Item = &'a PadRef>) -> Vec<&'a str> {
    wanted
        .into_iter()
        .filter_map(|wanted| match wanted {
            PadRef::Exact(id) => Some(id.as_str()),
            PadRef::Model(..) => None,
        })
        .collect()
}

/// Returns the free pads that `wanted` could mean, in the order they
/// connected.
#[must_use]
pub fn fitting<'a>(wanted: &PadRef, pads: &[Candidate<'a>]) -> Vec<&'a str> {
    let mut fitting: Vec<&Candidate<'a>> = pads
        .iter()
        .filter(|pad| pad.free && wanted.matches(pad.id, pad.vendor, pad.product))
        .collect();
    // Stable, so pads without a place keep the order they came in.
    fitting.sort_by_key(|pad| (pad.connection.is_none(), pad.connection));
    fitting.into_iter().map(|pad| pad.id).collect()
}

/// Returns the pad each of `parts` gets, by the part's place in `parts`.
///
/// A part that is kept has what it kept. A part that names a pad
/// exactly has that pad, whether or not the pad is among `pads`. A part
/// that names a model has the earliest of [`fitting`] that no part names
/// exactly and that no other part has, or `None` where there is no such
/// pad. The parts that name a model are found pads in the order given,
/// which callers make the order of the parts' names.
#[must_use]
pub fn bind<'a>(parts: &[Part<'a>], pads: &[Candidate<'a>]) -> Vec<Option<&'a str>> {
    let named = named_exactly(parts.iter().map(|part| part.wanted));
    let mut bound: Vec<Option<&'a str>> = parts
        .iter()
        .map(|part| match (part.kept, part.wanted) {
            (Some(kept), _) => kept,
            (None, PadRef::Exact(id)) => Some(id.as_str()),
            (None, PadRef::Model(..)) => None,
        })
        .collect();
    for (place, part) in parts.iter().enumerate() {
        if part.kept.is_some() || matches!(part.wanted, PadRef::Exact(_)) {
            continue;
        }
        bound[place] = fitting(part.wanted, pads)
            .into_iter()
            .find(|id| !named.contains(id) && !bound.iter().flatten().any(|taken| taken == id));
    }
    bound
}

/// Reads what a profile's value for a pad names: a pad among `pads` by
/// its id as it stands, or what the value says in any of the ways a
/// profile names a pad.
#[must_use]
pub fn wanted(value: &str, pads: &[Pad]) -> Option<PadRef> {
    if pads.iter().any(|pad| pad.id == value) {
        return Some(PadRef::Exact(value.to_string()));
    }
    PadRef::parse(value)
}

/// Returns the pad among `pads` that `value` names exactly, read as
/// [`wanted`] reads it. `None` for a value that names a model, which
/// names no one pad.
#[must_use]
pub fn pad_named<'a>(value: &str, pads: &'a [Pad]) -> Option<&'a Pad> {
    match wanted(value, pads)? {
        PadRef::Exact(id) => pads.iter().find(|pad| PadRef::is_same_id(&id, &pad.id)),
        PadRef::Model(..) => None,
    }
}

/// Returns the parts of a preset's profile that name a pad, each with
/// the pad it names, in the order of their names: the pad fields of
/// `fields` that the profile's preset has and `values` gives a value.
#[must_use]
pub fn parts(fields: &[Field], values: &Values, pads: &[Pad]) -> Vec<(String, PadRef)> {
    let preset = values.get(PRESET).map(String::as_str).unwrap_or_default();
    let mut parts: Vec<(String, PadRef)> = fields
        .iter()
        .filter(|field| field.kind == Kind::Pad && field.applies_to(preset))
        .filter_map(|field| {
            let value = values.get(&field.key)?;
            Some((field.key.clone(), wanted(value, pads)?))
        })
        .collect();
    parts.sort_by(|one, other| one.0.cmp(&other.0));
    parts
}

/// Returns the pad each of a profile's `parts` would have if the
/// profile started now, by the part's name, as [`bind`] has it. Each of
/// `parts` is a part's name and the pad it names; they are bound in the
/// order of their names, whatever order they are given in. A part
/// whose pad isn't among `pads`, or that finds none, isn't there. A pad
/// of the setup `own` counts as free, as a restart of that setup frees
/// it.
#[must_use]
pub fn pads_bound<'a>(
    pads: &'a [Pad],
    parts: &[(&str, &PadRef)],
    own: Option<&str>,
) -> BTreeMap<String, &'a Pad> {
    let mut parts = parts.to_vec();
    parts.sort_by_key(|(name, _)| *name);
    let candidates: Vec<Candidate> = pads
        .iter()
        .map(|pad| Candidate::from_pad(pad, own))
        .collect();
    let to_bind: Vec<Part> = parts
        .iter()
        .map(|(_, wanted)| Part { wanted, kept: None })
        .collect();
    let bound = bind(&to_bind, &candidates);
    parts
        .iter()
        .zip(bound)
        .filter_map(|((name, _), id)| {
            let id = id?;
            let pad = pads.iter().find(|pad| PadRef::is_same_id(id, &pad.id))?;
            Some(((*name).to_string(), pad))
        })
        .collect()
}

/// Returns the pad each of a profile's `parts` has, by the part's name.
/// While `setup` runs the profile, a part that names a model has the pad
/// the setup has for it, unless another part names that pad exactly.
/// Any other part has the pad a start would take now, as [`pads_bound`]
/// has it.
#[must_use]
pub fn pads_taken<'a>(
    pads: &'a [Pad],
    parts: &[(&str, &PadRef)],
    setup: Option<&Setup>,
) -> BTreeMap<String, &'a Pad> {
    let mut taken = pads_bound(pads, parts, None);
    let Some(setup) = setup else {
        return taken;
    };
    let named = named_exactly(parts.iter().map(|(_, wanted)| *wanted));
    for (name, wanted) in parts {
        if !matches!(wanted, PadRef::Model(..)) {
            continue;
        }
        let has = setup
            .sources
            .iter()
            .find(|source| source.name == *name)
            .and_then(|source| source.pad.as_deref())
            .and_then(|id| pads.iter().find(|pad| pad.id == id))
            .filter(|pad| {
                wanted.matches(&pad.id, pad.vendor, pad.product)
                    && !named.iter().any(|named| PadRef::is_same_id(named, &pad.id))
            });
        if let Some(pad) = has {
            taken.insert((*name).to_string(), pad);
        }
    }
    taken
}

/// Returns the pad to show for each of a profile's `parts`, by the
/// part's name: the pad it has, as [`pads_taken`] has it, and for a part
/// that names a model and has none, a pad of the model that is
/// connected, or failing that any that is known.
#[must_use]
pub fn pads_meant<'a>(
    pads: &'a [Pad],
    parts: &[(&str, &PadRef)],
    setup: Option<&Setup>,
) -> BTreeMap<String, &'a Pad> {
    let mut meant = pads_taken(pads, parts, setup);
    for (name, wanted) in parts {
        if meant.contains_key(*name) || !matches!(wanted, PadRef::Model(..)) {
            continue;
        }
        let mut fitting = pads
            .iter()
            .filter(|pad| wanted.matches(&pad.id, pad.vendor, pad.product));
        let first = fitting.clone().next();
        if let Some(pad) = fitting.find(|pad| pad.connected).or(first) {
            meant.insert((*name).to_string(), pad);
        }
    }
    meant
}

/// Returns whether a profile with these `parts` would run if it started
/// now: each part has a pad of its own that is connected, open to the
/// daemon's user and in no setup. Two parts that name one model need two
/// such pads of it.
#[must_use]
pub fn is_ready(pads: &[Pad], parts: &[(&str, &PadRef)]) -> bool {
    let bound = pads_bound(pads, parts, None);
    let mut seen: Vec<&str> = Vec::new();
    parts.iter().all(|(name, _)| {
        bound.get(*name).is_some_and(|pad| {
            let free = pad.connected && !pad.closed && pad.setup.is_none();
            let own = !seen.contains(&pad.id.as_str());
            seen.push(&pad.id);
            free && own
        })
    })
}

/// Returns the pad a pick of `value` for the field `key` puts there,
/// for a client to identify: one named exactly that is connected and
/// has something to be told by. `None` for a field that isn't a pad's, a
/// value that names a model, or a part left to choose.
#[must_use]
pub fn picked_pad<'a>(
    pads: &'a [Pad],
    fields: &[Field],
    key: &str,
    value: &str,
) -> Option<&'a Pad> {
    let is_pad = fields
        .iter()
        .any(|field| field.key == key && field.kind == Kind::Pad);
    pad_named(value, pads).filter(|pad| is_pad && pad.connected && pad.identify)
}

/// Works a pick of `value` for the field `key` into `values`, the
/// values of the preset's profile `name`.
///
/// A pad picked for one part that another part names exactly changes
/// places with it: the other part takes the pad this one had, or is
/// left to choose when this one had none. Without that, two pads could
/// never change parts, a profile never naming one pad twice. A part
/// that names a model and whose pad is the one picked keeps its model
/// when a start would then give it another pad of the model, and
/// otherwise takes the pad this one had; with none to take it keeps its
/// model, since a pick never leaves such a part to choose.
///
/// A pick for a field that isn't a pad's, or of a value that names no
/// one known pad, is only put in `values`.
pub fn pick(
    pads: &[Pad],
    setups: &[Setup],
    fields: &[Field],
    name: &str,
    values: &mut Values,
    key: &str,
    value: &str,
) {
    let is_pad = fields
        .iter()
        .any(|field| field.key == key && field.kind == Kind::Pad);
    if is_pad && let Some(picked) = pad_named(value, pads) {
        let had = values.get(key).cloned();
        let now = parts(fields, values, pads);
        let now: Vec<(&str, &PadRef)> = now.iter().map(|(key, pad)| (key.as_str(), pad)).collect();
        let setup = setups.iter().find(|setup| setup.name == name);
        let others: Vec<String> = pads_taken(pads, &now, setup)
            .into_iter()
            .filter(|(other, pad)| other != key && pad.id == picked.id)
            .map(|(other, _)| other)
            .collect();
        let by_model: Vec<&str> = now
            .iter()
            .filter(|(_, wanted)| matches!(wanted, PadRef::Model(..)))
            .map(|(key, _)| *key)
            .collect();
        // What a start would take once the pick is made, the profile's
        // own pads counting as free.
        let mut then = values.clone();
        then.insert(key.to_string(), value.to_string());
        let then = parts(fields, &then, pads);
        let then: Vec<(&str, &PadRef)> =
            then.iter().map(|(key, pad)| (key.as_str(), pad)).collect();
        let taken_then = pads_bound(pads, &then, Some(name));
        let mut moved: Vec<(String, Option<String>)> = Vec::new();
        for other in others {
            if by_model.contains(&other.as_str()) {
                let elsewhere = taken_then
                    .get(&other)
                    .is_some_and(|pad| pad.id != picked.id);
                if !elsewhere && let Some(had) = &had {
                    moved.push((other, Some(had.clone())));
                }
                continue;
            }
            moved.push((other, had.clone()));
        }
        for (other, takes) in moved {
            match takes {
                Some(takes) => values.insert(other, takes),
                None => values.remove(&other),
            };
        }
    }
    values.insert(key.to_string(), value.to_string());
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::form;
    use crate::payload::{Phase, SetupSource};

    const DUALSENSE: (u16, u16) = (0x054c, 0x0ce6);

    fn pad(id: &str, connection: Option<u64>) -> Candidate<'_> {
        Candidate {
            id,
            vendor: DUALSENSE.0,
            product: DUALSENSE.1,
            free: true,
            connection,
        }
    }

    fn start(wanted: &PadRef) -> Part<'_> {
        Part { wanted, kept: None }
    }

    #[test]
    fn a_part_named_by_model_takes_the_earliest_to_have_connected() {
        let model = PadRef::Model(DUALSENSE.0, DUALSENSE.1);
        // Listed by id, connected the other way round.
        let pads = [pad("address:aa", Some(7)), pad("address:bb", Some(3))];
        assert_eq!(fitting(&model, &pads), ["address:bb", "address:aa"]);
        assert_eq!(bind(&[start(&model)], &pads), [Some("address:bb")]);
        // Two parts of one model take two pads of it, in order.
        assert_eq!(
            bind(&[start(&model), start(&model)], &pads),
            [Some("address:bb"), Some("address:aa")]
        );
        // A third has none left.
        assert_eq!(
            bind(&[start(&model), start(&model), start(&model)], &pads)[2],
            None
        );
    }

    #[test]
    fn pads_without_a_place_come_last_in_the_order_given() {
        let model = PadRef::Model(DUALSENSE.0, DUALSENSE.1);
        let pads = [
            pad("address:aa", None),
            pad("address:bb", None),
            pad("address:cc", Some(9)),
        ];
        assert_eq!(
            fitting(&model, &pads),
            ["address:cc", "address:aa", "address:bb"]
        );
    }

    #[test]
    fn a_pad_named_exactly_is_no_model_s_to_take() {
        let model = PadRef::Model(DUALSENSE.0, DUALSENSE.1);
        let exact = PadRef::Exact("address:aa".to_string());
        let pads = [pad("address:aa", Some(1)), pad("address:bb", Some(2))];
        // Whatever the order of the parts, the first pass is the exact one.
        assert_eq!(
            bind(&[start(&model), start(&exact)], &pads),
            [Some("address:bb"), Some("address:aa")]
        );
        // One named exactly is its part's though it isn't known.
        let away = PadRef::Exact("address:zz".to_string());
        assert_eq!(bind(&[start(&away)], &pads), [Some("address:zz")]);
    }

    #[test]
    fn a_pad_that_is_not_free_or_not_of_the_model_is_passed_over() {
        let model = PadRef::Model(DUALSENSE.0, DUALSENSE.1);
        let pads = [
            Candidate {
                free: false,
                ..pad("address:aa", Some(1))
            },
            Candidate {
                product: 0x05c4,
                ..pad("address:bb", Some(2))
            },
            pad("address:cc", Some(3)),
        ];
        assert_eq!(bind(&[start(&model)], &pads), [Some("address:cc")]);
    }

    #[test]
    fn a_kept_part_has_what_it_kept_and_no_other_part_takes_it() {
        let model = PadRef::Model(DUALSENSE.0, DUALSENSE.1);
        let pads = [pad("address:aa", Some(1)), pad("address:bb", Some(2))];
        let kept = Part {
            wanted: &model,
            kept: Some(Some("address:aa")),
        };
        assert_eq!(
            bind(&[start(&model), kept], &pads),
            [Some("address:bb"), Some("address:aa")]
        );
        // One kept waiting stays without a pad.
        let waiting = Part {
            wanted: &model,
            kept: Some(None),
        };
        assert_eq!(
            bind(&[waiting, start(&model)], &pads),
            [None, Some("address:aa")]
        );
    }

    #[test]
    fn a_published_pad_is_free_when_connected_open_and_in_no_other_setup() {
        let published = |connected, closed, setup: Option<&str>| Pad {
            id: "address:aa".to_string(),
            name: "DualSense".to_string(),
            vendor: DUALSENSE.0,
            product: DUALSENSE.1,
            connected,
            hidden: false,
            closed,
            setup: setup.map(str::to_string),
            rumble: None,
            identify: false,
            bus: None,
            connection: connected.then_some(4),
            battery: None,
        };
        let free = |pad: &Pad, own| Candidate::from_pad(pad, own).free;
        assert!(free(&published(true, false, None), None));
        assert!(!free(&published(false, false, None), None));
        assert!(!free(&published(true, true, None), None));
        assert!(!free(&published(true, false, Some("couch")), None));
        assert!(!free(&published(true, false, Some("couch")), Some("desk")));
        assert!(free(&published(true, false, Some("couch")), Some("couch")));
        let pad = published(true, false, None);
        assert_eq!(Candidate::from_pad(&pad, None).connection, Some(4));
    }

    /// A published pad of the model `vendor:product`, free unless
    /// `setup` has it.
    fn published(id: &str, model: (u16, u16), connected: bool, setup: Option<&str>) -> Pad {
        Pad {
            id: id.to_string(),
            name: id.to_string(),
            vendor: model.0,
            product: model.1,
            connected,
            hidden: false,
            closed: false,
            setup: setup.map(str::to_string),
            rumble: None,
            identify: true,
            bus: None,
            connection: None,
            battery: None,
        }
    }

    /// A setup running the profile `name` with these pads, by part.
    fn running(name: &str, sources: &[(&str, &str)]) -> Setup {
        Setup {
            name: name.to_string(),
            start: 1,
            phase: Phase::Running,
            reason: None,
            sources: sources
                .iter()
                .map(|(part, pad)| SetupSource {
                    name: (*part).to_string(),
                    pad: Some((*pad).to_string()),
                    present: true,
                    no_card: false,
                })
                .collect(),
            sinks: Vec::new(),
            nodes: Vec::new(),
            stale: false,
            behind: None,
        }
    }

    const SWAP_CASES: &str = include_str!("swap_cases.txt");

    /// Each case of `swap_cases.txt`, run through [`pick`].
    #[test]
    fn a_pick_moves_the_other_parts_as_the_cases_say() {
        let fields = form::fields();
        let pairs = |line: &str| -> Vec<(String, String)> {
            line.split(' ')
                .filter(|pair| !pair.is_empty())
                .map(|pair| {
                    let (key, value) = pair.split_once('=').unwrap();
                    (key.to_string(), value.to_string())
                })
                .collect()
        };
        let mut ran = 0;
        for case in SWAP_CASES.split("\ncase: ").skip(1) {
            let mut lines = case.lines();
            let title = lines.next().unwrap_or_default();
            let given: BTreeMap<&str, &str> =
                lines.filter_map(|line| line.split_once(": ")).collect();
            let pads: Vec<Pad> = given["pads"]
                .split(' ')
                .map(|pad| {
                    let (id, rest) = pad.split_once('=').unwrap();
                    let (rest, setup) = rest
                        .split_once('@')
                        .map_or((rest, None), |(rest, setup)| (rest, Some(setup)));
                    let connected = !rest.ends_with('~');
                    let (vendor, product) = rest.trim_end_matches('~').split_once(':').unwrap();
                    let model = (
                        u16::from_str_radix(vendor, 16).unwrap(),
                        u16::from_str_radix(product, 16).unwrap(),
                    );
                    published(id, model, connected, setup)
                })
                .collect();
            let mut toml = "mode = \"toggle\"\n".to_string();
            for (key, value) in pairs(given["before"]) {
                toml.push_str(&format!("{key} = \"{value}\"\n"));
            }
            let setups: Vec<Setup> = given
                .get("running")
                .map(|sources| {
                    let sources = pairs(sources);
                    let sources: Vec<(&str, &str)> = sources
                        .iter()
                        .map(|(part, pad)| (part.as_str(), pad.as_str()))
                        .collect();
                    running("couch", &sources)
                })
                .into_iter()
                .collect();
            let mut values = form::from_toml(&fields, &toml).unwrap();
            let (key, value) = pairs(given["pick"]).remove(0);
            pick(&pads, &setups, &fields, "couch", &mut values, &key, &value);
            for (key, value) in pairs(given["after"]) {
                let held = values.get(&key).map_or("-", String::as_str);
                assert_eq!(held, value, "{title}: {key}");
            }
            ran += 1;
        }
        assert_eq!(ran, 12, "every case was read");
    }

    #[test]
    fn a_pick_that_is_no_pad_s_is_only_put() {
        let fields = form::fields();
        let pads = [published("address:aa", DUALSENSE, true, None)];
        let mut values = Values::new();
        values.insert(PRESET.to_string(), "toggle".to_string());
        values.insert("primary".to_string(), "address:aa".to_string());
        // A field that isn't a pad's, though its value is a pad's id.
        pick(
            &pads,
            &[],
            &fields,
            "couch",
            &mut values,
            "identity",
            "address:aa",
        );
        assert_eq!(values["primary"], "address:aa");
        assert_eq!(values["identity"], "address:aa");
        // A model, which names no one pad, moves no other part.
        pick(
            &pads,
            &[],
            &fields,
            "couch",
            &mut values,
            "assist",
            "model:054c:0ce6",
        );
        assert_eq!(values["primary"], "address:aa");
        assert_eq!(values["assist"], "model:054c:0ce6");
    }

    #[test]
    fn a_client_binds_in_the_order_the_pads_connected_and_of_the_parts_names() {
        let model = PadRef::Model(DUALSENSE.0, DUALSENSE.1);
        // Published by id; the later id connected first.
        let pads = [
            Pad {
                connection: Some(8),
                ..published("address:aa", DUALSENSE, true, None)
            },
            Pad {
                connection: Some(2),
                ..published("address:bb", DUALSENSE, true, None)
            },
        ];
        // Given out of the order of their names.
        let parts = [("primary", &model), ("assist", &model)];
        let bound = pads_bound(&pads, &parts, None);
        assert_eq!(bound["assist"].id, "address:bb");
        assert_eq!(bound["primary"].id, "address:aa");
        assert!(is_ready(&pads, &parts));
    }

    #[test]
    fn a_profile_is_ready_when_each_part_has_a_free_pad_of_its_own() {
        let model = PadRef::Model(DUALSENSE.0, DUALSENSE.1);
        let exact = PadRef::Exact("address:aa".to_string());
        let one = [published("address:aa", DUALSENSE, true, None)];
        // Two parts of one model need two pads of it.
        assert!(is_ready(&one, &[("primary", &model)]));
        assert!(!is_ready(&one, &[("assist", &model), ("primary", &model)]));
        // A part named by model leaves the pad another names exactly.
        assert!(!is_ready(&one, &[("assist", &model), ("primary", &exact)]));
        let two = [
            published("address:aa", DUALSENSE, true, None),
            published("address:bb", DUALSENSE, true, None),
        ];
        let parts = [("assist", &model), ("primary", &exact)];
        assert!(is_ready(&two, &parts));
        assert_eq!(pads_bound(&two, &parts, None)["assist"].id, "address:bb");
        // A pad that is away, in a setup, closed or unknown is no part's.
        let away = [published("address:aa", DUALSENSE, false, None)];
        assert!(!is_ready(&away, &[("primary", &exact)]));
        let used = [published("address:aa", DUALSENSE, true, Some("desk"))];
        assert!(!is_ready(&used, &[("primary", &exact)]));
        assert!(!is_ready(&used, &[("primary", &model)]));
        let closed = [Pad {
            closed: true,
            ..published("address:aa", DUALSENSE, true, None)
        }];
        assert!(!is_ready(&closed, &[("primary", &exact)]));
        assert!(!is_ready(&[], &[("primary", &exact)]));
        // Its own setup's pads are free to a restart, and to nothing else.
        assert!(pads_bound(&used, &[("primary", &model)], None).is_empty());
        assert_eq!(
            pads_bound(&used, &[("primary", &model)], Some("desk"))["primary"].id,
            "address:aa"
        );
    }

    #[test]
    fn a_running_profile_s_part_named_by_model_has_the_pad_its_setup_has() {
        let model = PadRef::Model(DUALSENSE.0, DUALSENSE.1);
        let pads = [
            published("address:aa", DUALSENSE, true, None),
            published("address:bb", DUALSENSE, true, Some("couch")),
        ];
        let parts = [("primary", &model)];
        // A start would take the free one; the setup has the other.
        assert_eq!(pads_taken(&pads, &parts, None)["primary"].id, "address:aa");
        let setup = running("couch", &[("primary", "address:bb")]);
        assert_eq!(
            pads_taken(&pads, &parts, Some(&setup))["primary"].id,
            "address:bb"
        );
        // Not once another part names that pad exactly.
        let exact = PadRef::Exact("address:bb".to_string());
        let parts = [("assist", &exact), ("primary", &model)];
        let taken = pads_taken(&pads, &parts, Some(&setup));
        assert_eq!(taken["assist"].id, "address:bb");
        assert_eq!(taken["primary"].id, "address:aa");
    }

    /// While a setup runs, a part named by model has the pad the setup
    /// has for it, but never one another part names exactly: taking the
    /// change, the daemon gives that pad up.
    #[test]
    fn a_running_part_named_by_model_gives_up_a_pad_named_exactly() {
        let model = PadRef::Model(DUALSENSE.0, DUALSENSE.1);
        let exact = PadRef::Exact("address:aa".to_string());
        let parts = [("assist", &model), ("primary", &exact)];
        let pads = [
            published("address:aa", DUALSENSE, true, Some("couch")),
            published("address:bb", DUALSENSE, true, Some("couch")),
        ];
        let setup = running(
            "couch",
            &[("assist", "address:aa"), ("primary", "address:bb")],
        );
        let taken = pads_taken(&pads, &parts, Some(&setup));
        assert!(!taken.contains_key("assist"), "{taken:?}");
        assert_eq!(taken["primary"].id, "address:aa");
    }

    #[test]
    fn a_part_with_no_pad_to_take_is_shown_one_of_its_model() {
        let model = PadRef::Model(DUALSENSE.0, DUALSENSE.1);
        let parts = [("primary", &model)];
        // None free: the connected one before one that is away.
        let pads = [
            published("address:aa", DUALSENSE, false, None),
            published("address:bb", DUALSENSE, true, Some("desk")),
        ];
        assert!(pads_taken(&pads, &parts, None).is_empty());
        assert_eq!(pads_meant(&pads, &parts, None)["primary"].id, "address:bb");
        // None connected: any that is known.
        let pads = [published("address:aa", DUALSENSE, false, None)];
        assert_eq!(pads_meant(&pads, &parts, None)["primary"].id, "address:aa");
        // None of the model, and a part named exactly whose pad is unknown.
        let exact = PadRef::Exact("address:zz".to_string());
        assert!(pads_meant(&[], &[("assist", &exact), ("primary", &model)], None).is_empty());
    }

    #[test]
    fn a_value_names_a_pad_by_its_id_or_as_a_profile_writes_one() {
        let pads = [
            published("address:0a:1b:2c:3d:4e:14", DUALSENSE, true, None),
            Pad {
                identify: false,
                ..published("port:usb-1", DUALSENSE, true, None)
            },
            published("address:0a:1b:2c:3d:4e:15", DUALSENSE, false, None),
        ];
        let fields = form::fields();
        let named = |value| pad_named(value, &pads).map(|pad| pad.id.as_str());
        assert_eq!(named("port:usb-1"), Some("port:usb-1"));
        assert_eq!(
            named("0A:1B:2C:3D:4E:14"),
            Some("address:0a:1b:2c:3d:4e:14")
        );
        assert_eq!(named("model:054c:0ce6"), None);
        assert_eq!(named("address:0a:1b:2c:3d:4e:99"), None);
        // To identify: a pad field's, connected, with something to tell it by.
        let picked = |key, value| picked_pad(&pads, &fields, key, value).map(|pad| pad.id.as_str());
        assert_eq!(
            picked("primary", "address:0a:1b:2c:3d:4e:14"),
            Some("address:0a:1b:2c:3d:4e:14")
        );
        assert_eq!(picked("identity", "address:0a:1b:2c:3d:4e:14"), None);
        assert_eq!(picked("primary", "port:usb-1"), None);
        assert_eq!(picked("primary", "address:0a:1b:2c:3d:4e:15"), None);
        assert_eq!(picked("primary", "model:054c:0ce6"), None);
        // The parts of a profile that name a pad, in the order of their names.
        let mut values = Values::new();
        values.insert(PRESET.to_string(), "toggle".to_string());
        values.insert("primary".to_string(), "port:usb-1".to_string());
        values.insert("assist".to_string(), "model:054c:0ce6".to_string());
        values.insert("identity".to_string(), "xbox".to_string());
        assert_eq!(
            parts(&fields, &values, &pads),
            [
                (
                    "assist".to_string(),
                    PadRef::Model(DUALSENSE.0, DUALSENSE.1)
                ),
                (
                    "primary".to_string(),
                    PadRef::Exact("port:usb-1".to_string())
                ),
            ]
        );
    }
}
