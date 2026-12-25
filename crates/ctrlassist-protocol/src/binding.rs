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

use crate::payload::Pad;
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

#[cfg(test)]
mod tests {
    use super::*;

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
}
