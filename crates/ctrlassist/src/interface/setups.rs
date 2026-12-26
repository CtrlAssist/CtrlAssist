//! How a running setup is, in a line: one wording, short enough for a
//! row, that every interface shows.

use super::i18n::gettext;
use super::labels::identity_name;
use super::status::Status;
use crate::{Phase, Setup};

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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::SetupSink;

    fn sink(identity: &str, node: Option<&str>) -> SetupSink {
        SetupSink {
            name: "virtual".to_string(),
            identity: identity.to_string(),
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
}
