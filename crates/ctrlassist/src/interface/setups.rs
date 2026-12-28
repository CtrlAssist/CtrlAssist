//! How a running setup is, in a line: one wording, short enough for a
//! row, that every interface shows.

use super::fields::pad_value;
use super::i18n::gettext;
use super::labels::{identity_name, virtual_pad_name};
use super::status::Status;
use crate::{Identity, Pad, Phase, Setup, SetupSink, SetupSource};

/// How `setup` is, in a line: what games see while it runs, why it is
/// held or failed where the daemon says, and that it is starting.
#[must_use]
pub fn setup_line(setup: &Setup) -> String {
    match setup.phase {
        // A pad refused as it came back says why, which is what to do
        // about it; otherwise one is only missing. Why is the daemon's
        // own text.
        Phase::Held => match &setup.reason {
            Some(reason) => gettext("Held: {0}").replace("{0}", reason),
            None => gettext("Held: a pad it needs is missing"),
        },
        Phase::Failed => match &setup.reason {
            Some(reason) => gettext("Failed: {0}").replace("{0}", reason),
            None => gettext("Failed: it stopped working"),
        },
        Phase::Running => {
            let sinks: Vec<String> = setup
                .sinks
                .iter()
                .map(|sink| match &sink.node {
                    Some(node) => {
                        let node = node.rsplit('/').next().unwrap_or(node);
                        gettext("{0} pad at {1}")
                            .replace("{0}", identity_name(&sink.identity))
                            .replace("{1}", node)
                    }
                    None => gettext("{0} pad").replace("{0}", identity_name(&sink.identity)),
                })
                .collect();
            // "the", which suits every identity's name: "a Xbox pad" doesn't.
            gettext("Games see the {0}").replace("{0}", &sinks.join(&gettext(" and the ")))
        }
        // Starting, and any phase a later daemon adds.
        _ => gettext("Starting"),
    }
}

/// How a profile with no setup is, in a line, by its `status`: whether
/// a start would run, and what keeps it from one.
#[must_use]
pub fn profile_line(status: Status) -> String {
    match status {
        Status::Ready => gettext("Its pads are connected and free"),
        Status::Unfinished => gettext("It isn't a profile yet"),
        Status::NotSetUp => gettext("Choose its pads to start it"),
        Status::Wrong => gettext("The daemon can't run it as it is written"),
        // Waiting, and one with something on its way.
        _ => gettext("A pad it names is missing, or in a profile that is running"),
    }
}

/// What a part of a running setup has, as a person reads it: its pad,
/// as [`pad_value`] says one the daemon knows, and by its id one it
/// doesn't; that its pad isn't connected, where it left; and that it
/// waits, where it has been given none yet.
#[must_use]
pub fn part_value(source: &SetupSource, pads: &[Pad]) -> String {
    let Some(id) = source.pad.as_deref() else {
        return gettext("Waiting for a pad that fits");
    };
    let known = pads.iter().find(|pad| pad.id == id);
    match (known, source.present) {
        // What the daemon says of the pad itself may be a moment behind
        // what it says of the part.
        (Some(pad), true) if pad.connected => pad_value(pad),
        (Some(pad), true) => super::labels::pad_label(pad),
        (Some(pad), false) if !pad.connected => pad_value(pad),
        (Some(pad), false) => {
            gettext("{0} (not connected)").replace("{0}", &super::labels::pad_label(pad))
        }
        (None, true) => id.to_string(),
        (None, false) => gettext("{0} (not connected)").replace("{0}", id),
    }
}

/// What a virtual pad of a running setup is, as a person reads it: the
/// name a game sees it under and the node it is at, or that it isn't
/// made.
#[must_use]
pub fn virtual_pad_value(sink: &SetupSink, identities: &[Identity]) -> String {
    let name = virtual_pad_name(identities, &sink.identity);
    match &sink.node {
        Some(node) => gettext("{0} at {1}")
            .replace("{0}", &name)
            .replace("{1}", node.rsplit('/').next().unwrap_or(node)),
        None => gettext("{0} (not made)").replace("{0}", &name),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sink(identity: &str, node: Option<&str>) -> SetupSink {
        SetupSink {
            name: "virtual".to_string(),
            identity: identity.to_string(),
            bluetooth: false,
            node: node.map(str::to_string),
            battery: None,
            speakers: Vec::new(),
            microphones: Vec::new(),
            haptics: Vec::new(),
        }
    }

    /// A held setup's line says why a pad was refused where the daemon
    /// said, and that a pad is missing where it didn't; a failed one
    /// likewise; and a running one what games see.
    #[test]
    fn a_setup_s_line_says_how_it_is_and_why_where_the_daemon_said() {
        let mut setup = Setup {
            name: "den".to_string(),
            start: 1,
            phase: Phase::Held,
            reason: None,
            sources: Vec::new(),
            sinks: vec![sink("xbox", Some("/dev/input/event27"))],
            nodes: Vec::new(),
            stale: false,
            behind: None,
        };
        assert_eq!(setup_line(&setup), "Held: a pad it needs is missing");
        setup.reason = Some("its raw interface can't be opened".to_string());
        assert_eq!(
            setup_line(&setup),
            "Held: its raw interface can't be opened"
        );
        setup.phase = Phase::Failed;
        assert_eq!(
            setup_line(&setup),
            "Failed: its raw interface can't be opened"
        );
        setup.reason = None;
        assert_eq!(setup_line(&setup), "Failed: it stopped working");
        setup.phase = Phase::Starting;
        assert_eq!(setup_line(&setup), "Starting");
        setup.phase = Phase::Running;
        assert_eq!(setup_line(&setup), "Games see the Xbox pad at event27");
        assert_eq!(
            profile_line(Status::NotSetUp),
            "Choose its pads to start it"
        );
        assert!(profile_line(Status::Waiting).starts_with("A pad it names is missing"));
        assert_ne!(profile_line(Status::Ready), profile_line(Status::Wrong));
        assert_ne!(
            profile_line(Status::Unfinished),
            profile_line(Status::Ready)
        );
        setup.sinks.push(sink("dualsense", None));
        assert_eq!(
            setup_line(&setup),
            "Games see the Xbox pad at event27 and the DualSense pad"
        );
    }

    #[test]
    fn a_part_says_its_pad_that_it_left_or_that_it_waits() {
        let pad = |connected| Pad {
            battery: None,
            id: "address:0a:1b:2c:3d:4e:14".to_string(),
            name: "DualSense".to_string(),
            vendor: 0x054c,
            product: 0x0ce6,
            connected,
            hidden: false,
            closed: false,
            setup: Some("couch".to_string()),
            rumble: Some(true),
            identify: true,
            bus: None,
            connection: None,
        };
        let source = |pad: Option<&str>, present| SetupSource {
            name: "primary".to_string(),
            pad: pad.map(str::to_string),
            present,
            no_card: false,
        };
        let id = "address:0a:1b:2c:3d:4e:14";
        let here = [pad(true)];
        assert_eq!(
            part_value(&source(Some(id), true), &here),
            "DualSense · 4e:14"
        );
        // The part's pad left, whether or not the pad says so yet.
        let left = "DualSense · 4e:14 (not connected)";
        assert_eq!(part_value(&source(Some(id), false), &here), left);
        assert_eq!(part_value(&source(Some(id), false), &[pad(false)]), left);
        assert_eq!(
            part_value(&source(Some(id), true), &[pad(false)]),
            "DualSense · 4e:14"
        );
        // One the daemon no longer knows goes by its id.
        assert_eq!(part_value(&source(Some(id), true), &[]), id);
        assert_eq!(
            part_value(&source(Some(id), false), &[]),
            format!("{id} (not connected)")
        );
        assert_eq!(
            part_value(&source(None, false), &here),
            "Waiting for a pad that fits"
        );
        assert_eq!(
            virtual_pad_value(&sink("xbox", Some("/dev/input/event27")), &[]),
            "Xbox at event27"
        );
        assert_eq!(
            virtual_pad_value(&sink("dualsense", None), &[]),
            "DualSense (not made)"
        );
    }
}
