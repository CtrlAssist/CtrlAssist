//! What is amiss with a running setup: worked out once, and said in one
//! line, short enough for a row, that every interface shows.

use super::i18n::gettext;
use super::labels::part_name;
use crate::{Audio, Pad, Setup};

/// One thing amiss with a running setup. Logic goes by the value, and
/// [`line`](Self::line) is what is shown.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Amiss<'a> {
    /// A pad a game may see twice, beside the virtual pad made of it.
    SeenTwice {
        /// The part the pad plays, as the profile writes it.
        part: &'a str,
    },
    /// The setup routes audio, and the daemon has none.
    NoAudio {
        /// Why, in the daemon's own words.
        reason: &'a str,
    },
    /// A pad of the setup has no sound card, so it carries no audio.
    NoCard {
        /// The part the pad plays, as the profile writes it.
        part: &'a str,
    },
    /// It runs another text than the daemon keeps for its profile.
    Behind {
        /// Why, in the daemon's own words.
        why: &'a str,
    },
}

impl Amiss<'_> {
    /// What is amiss, in a line short enough for a row.
    #[must_use]
    pub fn line(&self) -> String {
        match *self {
            Self::SeenTwice { part } => {
                gettext("{0} isn't hidden: some games see it twice and stutter")
                    .replace("{0}", &part_name(part))
            }
            // Why is the daemon's own text.
            Self::NoAudio { reason } => gettext("No audio: {0}").replace("{0}", reason),
            Self::NoCard { part } => {
                gettext("{0} has no sound card").replace("{0}", &part_name(part))
            }
            // Why is the daemon's own text.
            Self::Behind { why } => gettext("Runs an older version: {0}").replace("{0}", why),
        }
    }
}

/// What is amiss with `setup`, in the order it is said: that it runs
/// another text than is kept, and why; the pads a game may see twice, then what keeps its audio from being heard, which is
/// that the daemon has none, or which of its pads have no sound card.
/// `audio` is how the daemon's audio is. Empty for a setup with nothing
/// amiss.
#[must_use]
pub fn amiss<'a>(setup: &'a Setup, pads: &'a [Pad], audio: Option<&'a Audio>) -> Vec<Amiss<'a>> {
    let mut found: Vec<Amiss<'a>> = setup
        .behind
        .as_deref()
        .map(|why| Amiss::Behind { why })
        .into_iter()
        .collect();
    found.extend(
        setup
            .sources_seen_twice(pads)
            .map(|source| Amiss::SeenTwice { part: &source.name }),
    );
    if let Some(Audio::Off { reason }) = audio
        && setup.has_audio()
    {
        found.push(Amiss::NoAudio { reason });
    }
    found.extend(
        setup
            .sources
            .iter()
            .filter(|source| source.no_card)
            .map(|source| Amiss::NoCard { part: &source.name }),
    );
    found
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Phase, SetupSink, SetupSource};

    fn source(name: &str, pad: &str, no_card: bool) -> SetupSource {
        SetupSource {
            name: name.to_string(),
            pad: Some(pad.to_string()),
            present: true,
            no_card,
        }
    }

    #[test]
    fn what_is_amiss_is_said_in_a_line_each() {
        let setup = Setup {
            name: "couch".to_string(),
            start: 1,
            phase: Phase::Running,
            reason: None,
            sources: vec![
                source("primary", "address:aa", false),
                source("assist", "address:bb", true),
            ],
            sinks: vec![SetupSink {
                name: "virtual".to_string(),
                identity: "dualsense".to_string(),
                bluetooth: false,
                node: Some("/dev/input/event31".to_string()),
                battery: None,
                speakers: vec!["primary".to_string()],
                microphones: Vec::new(),
                haptics: Vec::new(),
            }],
            nodes: Vec::new(),
            stale: false,
            behind: None,
        };
        let pads = [Pad {
            battery: None,
            id: "address:aa".to_string(),
            name: "DualSense".to_string(),
            vendor: 0x054c,
            product: 0x0ce6,
            connected: true,
            hidden: false,
            closed: false,
            setup: Some("couch".to_string()),
            rumble: Some(true),
            identify: true,
            bus: None,
            connection: None,
        }];
        let off = Audio::Off {
            reason: "PipeWire went away".to_string(),
        };
        let found = amiss(&setup, &pads, Some(&off));
        assert_eq!(
            found,
            [
                Amiss::SeenTwice { part: "primary" },
                Amiss::NoAudio {
                    reason: "PipeWire went away"
                },
                Amiss::NoCard { part: "assist" },
            ]
        );
        let lines: Vec<String> = found.iter().map(Amiss::line).collect();
        assert_eq!(
            lines,
            [
                "Primary isn't hidden: some games see it twice and stutter",
                "No audio: PipeWire went away",
                "Assist has no sound card",
            ]
        );
        // With the daemon's audio on, only the card is said of it.
        assert_eq!(amiss(&setup, &pads, Some(&Audio::On)).len(), 2);
        // One running another text than is kept says so first.
        let behind = Setup {
            behind: Some("the pad assist names is in use".to_string()),
            ..setup
        };
        let found = amiss(&behind, &pads, Some(&Audio::On));
        assert_eq!(
            found[0].line(),
            "Runs an older version: the pad assist names is in use"
        );
        assert_eq!(found.len(), 3);
    }
}
