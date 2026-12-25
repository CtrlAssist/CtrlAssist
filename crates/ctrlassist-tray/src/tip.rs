//! What the tray's icon says when hovered: each setup with its mode, its
//! pads and its virtual pads, the profiles that could start, and with
//! nothing running, how many pads are connected. It marks the profile a
//! middle click on the icon starts or stops, which the wheel moves.
//! Plain text from a view, so it is tested without a desktop.

use ctrlassist::form::{self, Kind, PRESET};
use ctrlassist::{Pad, Phase, Profile, Setup};
use ctrlassist_protocol::profile::{DEFAULT, PadRef, Profile as Checked};

use crate::i18n::gettext;
use crate::menu::{self, capitalized, pair, short, virtual_name};
use crate::state::View;

/// The mark before the profile a middle click acts on, as TisVlay's
/// tray marks what its wheel acts on; a profile without it is indented
/// as far.
const TARGET: &str = "►";

/// The mark before the pad that has control.
const HAS_CONTROL: &str = "●";

fn marked(name: &str, target: Option<&str>) -> &'static str {
    if target == Some(name) { TARGET } else { " " }
}

/// The label of the mode `profile` is written in; nothing for one
/// written by hand, or before the daemon has said what the modes are.
fn mode(view: &View, profile: &Profile) -> Option<String> {
    let values = form::from_toml(view.snapshot.preset_form.fields(), &profile.toml)?;
    let value = values.get(PRESET)?;
    let field = view
        .snapshot
        .preset_form
        .fields()
        .iter()
        .find(|field| field.key == PRESET)?;
    let Kind::Choice { choices } = &field.kind else {
        return None;
    };
    choices
        .iter()
        .find(|choice| choice.value == *value)
        .map(|choice| choice.label.clone())
}

/// A setup's first line: its name with its phase, as the window says
/// the phase, and its mode where it has one. The mode's label is the
/// daemon's own text.
fn setup_line(name: &str, phase: Phase, mode: Option<&str>) -> String {
    let line = match (phase, mode.is_some()) {
        (Phase::Running, false) => gettext("{0}: Running"),
        (Phase::Running, true) => gettext("{0}: Running · {1}"),
        (Phase::Held, false) => gettext("{0}: Held"),
        (Phase::Held, true) => gettext("{0}: Held · {1}"),
        (Phase::Failed, false) => gettext("{0}: Failed"),
        (Phase::Failed, true) => gettext("{0}: Failed · {1}"),
        (_, false) => gettext("{0}: Starting"),
        (_, true) => gettext("{0}: Starting · {1}"),
    };
    line.replace("{0}", name)
        .replace("{1}", mode.unwrap_or_default())
}

/// A setup's lines: its name, phase and mode, then why it failed, or
/// its pads and its virtual pads.
fn setup_lines(view: &View, setup: &Setup, target: Option<&str>, lines: &mut Vec<String>) {
    let mode = view
        .snapshot
        .profiles
        .iter()
        .find(|profile| profile.name == setup.name)
        .and_then(|profile| mode(view, profile));
    lines.push(format!(
        "{} {}",
        marked(&setup.name, target),
        setup_line(&setup.name, setup.phase, mode.as_deref())
    ));
    if let Some(reason) = &setup.reason {
        lines.push(format!("    {reason}"));
        return;
    }
    for source in &setup.sources {
        // The pad a node of the setup has selected has control.
        let selected = setup
            .nodes
            .iter()
            .any(|node| node.choices.get(node.selected) == Some(&source.name));
        let mark = if selected && setup.phase == Phase::Running {
            HAS_CONTROL
        } else {
            " "
        };
        let part = capitalized(&source.name);
        let line = match (&source.pad, source.present) {
            (Some(pad), true) => pair(&part, &short(view.pad_name(pad))),
            (Some(_), false) => gettext("{0}: disconnected").replace("{0}", &part),
            (None, _) => gettext("{0}: waiting for a pad that fits").replace("{0}", &part),
        };
        lines.push(format!("    {mark} {line}"));
    }
    for sink in &setup.sinks {
        let part = capitalized(&sink.name);
        let line = match sink.node {
            Some(_) => pair(&part, &short(&virtual_name(view, &sink.identity))),
            None => gettext("{0}: not made").replace("{0}", &part),
        };
        lines.push(format!("      {line}"));
    }
}

/// Whether `pad` is one `wanted` means.
pub(crate) fn names(wanted: &PadRef, pad: &Pad) -> bool {
    match wanted {
        PadRef::Exact(id) => *id == pad.id,
        PadRef::Model(vendor, product) => (*vendor, *product) == (pad.vendor, pad.product),
    }
}

/// The pads named exactly among `wanted`: each is its part's, and no
/// part named by model takes it.
pub(crate) fn named_exactly<'a>(wanted: &[&'a PadRef]) -> Vec<&'a str> {
    wanted
        .iter()
        .filter_map(|wanted| match wanted {
            PadRef::Exact(id) => Some(id.as_str()),
            PadRef::Model(..) => None,
        })
        .collect()
}

/// The pads that `wanted`, a profile's pads in the order of their
/// names, would have if it started now, as the daemon binds them, in two
/// passes: first each part named by its id has that pad, if it is known;
/// then each part named by model, in order, has the first connected pad
/// of the model that no setup has, no part names by its id, and none
/// before it took. None where no pad would be. The daemon takes the
/// first of a model to have connected, which it doesn't publish: the
/// order here is the one it publishes the pads in, by id. A pad of the
/// setup `own` counts as free, as a restart of that setup frees it.
pub(crate) fn bind<'a>(
    view: &'a View,
    wanted: &[&PadRef],
    own: Option<&str>,
) -> Vec<Option<&'a Pad>> {
    let named = named_exactly(wanted);
    let mut bound: Vec<Option<&Pad>> = wanted
        .iter()
        .map(|wanted| match wanted {
            PadRef::Exact(id) => view.pad(id),
            PadRef::Model(..) => None,
        })
        .collect();
    for (at, wanted) in wanted.iter().enumerate() {
        if matches!(wanted, PadRef::Exact(_)) {
            continue;
        }
        bound[at] = view.snapshot.pads.iter().find(|pad| {
            names(wanted, pad)
                && pad.connected
                && !pad.closed
                && (pad.setup.is_none() || pad.setup.as_deref() == own)
                && !named.contains(&pad.id.as_str())
                && !bound.iter().flatten().any(|taken| taken.id == pad.id)
        });
    }
    bound
}

/// The kept profiles that could start now, as the window's "Ready": not
/// running, nothing wrong, and a pad of its own for each part, connected
/// and in no setup. Two parts named by one model need two such pads.
#[must_use]
pub fn ready(view: &View) -> Vec<&str> {
    view.snapshot
        .profiles
        .iter()
        .filter(|profile| profile.problem.is_none() && view.setup(&profile.name).is_none())
        .filter(|profile| {
            Checked::check(&profile.toml).is_ok_and(|plan| {
                let wanted: Vec<&PadRef> = plan.sources.iter().map(|source| &source.pad).collect();
                let bound = bind(view, &wanted, None);
                bound.iter().enumerate().all(|(at, pad)| {
                    pad.is_some_and(|pad| {
                        pad.connected
                            && !pad.closed
                            && pad.setup.is_none()
                            && !bound[..at].iter().flatten().any(|other| other.id == pad.id)
                    })
                })
            })
        })
        .map(|profile| profile.name.as_str())
        .collect()
}

/// The profiles a middle click could act on, in the tooltip's order, so
/// that a notch of the wheel moves the mark a line: the ones that run,
/// to stop, then the ones that could start, each in the menu's order
/// with the default profile first.
#[must_use]
pub fn candidates(view: &View) -> Vec<&str> {
    let ready = ready(view);
    let listed = menu::listed(view);
    let running = listed.iter().filter(|name| view.setup(name).is_some());
    let startable = listed.iter().filter(|name| ready.contains(name));
    running.chain(startable).copied().collect()
}

/// The profile a middle click acts on: the one `remembered`, the last
/// started, stopped or scrolled to, while it can be acted on; without
/// one, the only setup, or the only candidate, or the default profile.
/// Nothing where that leaves a choice, until the wheel makes it.
#[must_use]
pub fn target<'a>(view: &'a View, remembered: Option<&str>) -> Option<&'a str> {
    let candidates = candidates(view);
    if let Some(kept) = candidates.iter().find(|name| Some(**name) == remembered) {
        return Some(kept);
    }
    match (view.snapshot.setups.as_slice(), candidates.as_slice()) {
        ([only], _) => Some(only.name.as_str()),
        (_, [only]) => Some(only),
        // The default profile is the one the tray is quickest to.
        _ => candidates.into_iter().find(|name| *name == DEFAULT),
    }
}

/// The tooltip's text for what the daemon publishes now, with `target`
/// marked.
#[must_use]
pub fn description(view: &View, target: Option<&str>) -> String {
    if !view.alive {
        return gettext("The daemon isn't running");
    }
    if let Some(theirs) = &view.mismatch {
        return menu::mismatch_text(theirs);
    }
    let mut lines = Vec::new();
    if view.snapshot.setups.is_empty() {
        lines.push(gettext("Nothing is running"));
        let connected = view
            .snapshot
            .pads
            .iter()
            .filter(|pad| pad.connected)
            .count();
        lines.push(
            gettext("{0} of {1} pads connected")
                .replace("{0}", &connected.to_string())
                .replace("{1}", &view.snapshot.pads.len().to_string()),
        );
    }
    // In the wheel's order. A profile that could start has a line of
    // its own, so the mark has somewhere to be.
    for name in candidates(view) {
        match view.setup(name) {
            Some(setup) => setup_lines(view, setup, target, &mut lines),
            None => lines.push(format!(
                "{} {}",
                marked(name, target),
                gettext("{0}: Ready").replace("{0}", name)
            )),
        }
    }
    lines.join("\n")
}

#[cfg(test)]
mod tests {
    use ctrlassist::Hiding;

    use super::*;
    use crate::state::tests::view;

    const COUCH: &str =
        "mode = \"toggle\"\nprimary = \"model:054c:0ce6\"\nassist = \"model:045e:0b12\"\n";
    const DESK: &str =
        "mode = \"priority\"\nprimary = \"model:054c:0ce6\"\nassist = \"model:dead:beef\"\n";

    fn kept(phase: Option<Phase>) -> View {
        let mut view = view(phase, Hiding::Service);
        (view.snapshot.pads[0].vendor, view.snapshot.pads[0].product) = (0x054c, 0x0ce6);
        (view.snapshot.pads[2].vendor, view.snapshot.pads[2].product) = (0x045e, 0x0b12);
        view.snapshot.profiles[0].toml = COUCH.to_string();
        view.snapshot.profiles[1].toml = DESK.to_string();
        view
    }

    #[test]
    fn a_running_setup_says_its_mode_its_pads_and_who_has_control() {
        assert_eq!(
            description(&kept(Some(Phase::Running)), Some("couch")),
            "► couch: Running · Toggle\n      Assist: Xbox pad\n    ● Primary: DualSense\n      Virtual: Generic"
        );
        // Held, nobody has control, and the pad that left is said so.
        assert_eq!(
            description(&kept(Some(Phase::Held)), None),
            "  couch: Held · Toggle\n      Assist: disconnected\n      Primary: DualSense\n      Virtual: Generic"
        );
        // One that failed says why, in place of its parts.
        assert_eq!(
            description(&kept(Some(Phase::Failed)), None),
            "  couch: Failed · Toggle\n    a virtual pad refused a write"
        );
        // A virtual pad not made yet, and a profile written by hand.
        let mut odd = kept(Some(Phase::Starting));
        odd.snapshot.profiles.clear();
        odd.snapshot.setups[0].sinks[0].node = None;
        assert!(description(&odd, None).starts_with("  couch: Starting\n"));
        assert!(description(&odd, None).ends_with("      Virtual: not made"));
    }

    #[test]
    fn a_long_pad_name_is_cut_to_fit_a_line() {
        assert_eq!(short("Wireless Controller"), "Wireless Controller");
        assert_eq!(
            short("Sony Interactive Entertainment DualSense Wireless Controller"),
            "Sony Interactive Entertainm…"
        );
        let mut long = kept(Some(Phase::Running));
        long.snapshot.pads[0].name = "Sony Interactive Entertainment DualSense".to_string();
        assert!(
            description(&long, None).contains("● Primary: Sony Interactive Entertainm…\n"),
            "{}",
            description(&long, None)
        );
    }

    #[test]
    fn a_middle_click_acts_on_the_remembered_profile_or_the_only_one() {
        // Two could start: there is a choice until one is remembered.
        let mut two = kept(None);
        two.snapshot.profiles[1].toml =
            "mode = \"unicast\"\npad = \"model:054c:0ce6\"\n".to_string();
        assert_eq!(candidates(&two), ["couch", "desk"]);
        assert_eq!(target(&two, None), None);
        assert_eq!(target(&two, Some("desk")), Some("desk"));
        assert_eq!(target(&two, Some("gone")), None);
        assert_eq!(
            description(&two, Some("desk")),
            "Nothing is running\n3 of 3 pads connected\n  couch: Ready\n► desk: Ready"
        );
        // One could: that one. One runs: that one, to stop.
        assert_eq!(target(&kept(None), None), Some("couch"));
        assert_eq!(target(&kept(Some(Phase::Running)), None), Some("couch"));
    }

    /// The tooltip lists what the wheel goes through, in its order: the
    /// setups first, then what could start, so one notch moves the mark
    /// one line.
    #[test]
    fn the_wheel_goes_through_the_tooltip_in_its_order() {
        let mut view = view(Some(Phase::Running), Hiding::Service);
        view.snapshot.profiles[1].toml =
            "mode = \"unicast\"\npad = \"model:2dc8:6003\"\n".to_string();
        (view.snapshot.pads[1].vendor, view.snapshot.pads[1].product) = (0x2dc8, 0x6003);
        let mut alpha = view.snapshot.profiles[1].clone();
        alpha.name = "alpha".to_string();
        view.snapshot.profiles.insert(0, alpha);
        assert_eq!(candidates(&view), ["couch", "alpha", "desk"]);
        let lines: Vec<String> = description(&view, Some("couch"))
            .lines()
            .filter(|line| !line.starts_with("    "))
            .map(str::to_string)
            .collect();
        assert_eq!(
            lines,
            [
                "► couch: Running · Toggle",
                "  alpha: Ready",
                "  desk: Ready"
            ]
        );
    }

    /// Two parts named by one model need two pads of it to be ready.
    #[test]
    fn two_parts_of_one_model_need_two_pads_of_it() {
        const TWO: &str =
            "mode = \"toggle\"\nprimary = \"model:054c:0ce6\"\nassist = \"model:054c:0ce6\"\n";
        let mut one = kept(None);
        (one.snapshot.pads[1].vendor, one.snapshot.pads[1].product) = (0x2dc8, 0x6003);
        one.snapshot.profiles[1].toml = TWO.to_string();
        assert_eq!(ready(&one), ["couch"]);
        // A second of the model, and it is.
        let mut two = one.clone();
        (two.snapshot.pads[1].vendor, two.snapshot.pads[1].product) = (0x054c, 0x0ce6);
        assert_eq!(ready(&two), ["couch", "desk"]);
        // Not while one of them is in a setup.
        two.snapshot.pads[1].setup = Some("other".to_string());
        assert_eq!(ready(&two), ["couch"]);
    }

    /// A part named by model takes no pad another part names by its id,
    /// though it comes first in order: the daemon binds the parts named
    /// by id first.
    #[test]
    fn a_part_named_by_model_leaves_the_pads_named_by_id() {
        const MIXED: &str = "mode = \"toggle\"\nassist = \"model:054c:0ce6\"\nprimary = \"serial:054c:0ce6:xbox\"\n";
        let mut view = view(None, Hiding::Service);
        // The pad named by id is the first of the model.
        view.snapshot.pads.rotate_right(1);
        view.snapshot.pads[0].id = "serial:054c:0ce6:xbox".to_string();
        for pad in &mut view.snapshot.pads {
            (pad.vendor, pad.product) = (0x054c, 0x0ce6);
        }
        view.snapshot.profiles[0].toml = MIXED.to_string();
        view.snapshot.profiles.truncate(1);
        let wanted = [
            &PadRef::Model(0x054c, 0x0ce6),
            &PadRef::Exact("serial:054c:0ce6:xbox".to_string()),
        ];
        let bound: Vec<Option<&str>> = bind(&view, &wanted, None)
            .into_iter()
            .map(|pad| pad.map(|pad| pad.id.as_str()))
            .collect();
        assert_eq!(
            bound,
            [Some("address:dualsense"), Some("serial:054c:0ce6:xbox")]
        );
        assert_eq!(ready(&view), ["couch"]);
        // With no other pad of the model, the part named by model has
        // none, and the profile isn't ready.
        view.snapshot.pads[1].connected = false;
        view.snapshot.pads[2].connected = false;
        assert!(ready(&view).is_empty());
        // Nor with one that this user may not open.
        view.snapshot.pads[1].connected = true;
        view.snapshot.pads[1].closed = true;
        assert!(ready(&view).is_empty());
    }

    #[test]
    fn with_nothing_running_it_counts_the_pads_and_names_what_could_start() {
        // `couch` names two free pads; `desk` names one nobody has.
        assert_eq!(
            description(&kept(None), None),
            "Nothing is running\n3 of 3 pads connected\n  couch: Ready"
        );
        let mut away = kept(None);
        away.snapshot.pads[2].connected = false;
        assert_eq!(
            description(&away, None),
            "Nothing is running\n2 of 3 pads connected"
        );
        // A profile that is wrong is never ready.
        let mut wrong = kept(None);
        wrong.snapshot.profiles[0].problem = Some(ctrlassist::Problem {
            at: String::new(),
            message: "changed".to_string(),
        });
        assert!(ready(&wrong).is_empty());

        let mut down = kept(None);
        down.alive = false;
        assert_eq!(description(&down, None), "The daemon isn't running");
    }
}
