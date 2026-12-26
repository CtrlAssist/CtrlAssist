//! What is amiss with a running setup: worked out once, and said in a
//! sentence for a pane and in a line for a row.

use super::i18n::gettext;
use super::labels::part_name;
use crate::{Audio, Hiding, Pad, Setup};

/// One thing amiss with a running setup. Logic goes by the value; an
/// interface shows [`sentence`](Self::sentence) where it has room for
/// what to do about it, and [`line`](Self::line) where it has a row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Amiss<'a> {
    /// A pad a game may see twice, beside the virtual pad made of it.
    SeenTwice {
        /// The part the pad plays, as the profile writes it.
        part: &'a str,
        /// Whether the hiding service is there, so that hiding the pad
        /// is the profile's to ask.
        can_hide: bool,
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
}

impl Amiss<'_> {
    /// What is amiss and what to do about it, as a sentence.
    #[must_use]
    pub fn sentence(&self) -> String {
        match *self {
            Self::SeenTwice { part, can_hide: true } => gettext(
                "{0} isn't hidden, so some games see it twice and stutter. Set Visibility to Hidden.",
            )
            .replace("{0}", &part_name(part)),
            Self::SeenTwice { part, can_hide: false } => gettext(
                "{0} isn't hidden, so some games see it twice and stutter. The hiding service isn't running.",
            )
            .replace("{0}", &part_name(part)),
            // Why is the daemon's own text.
            Self::NoAudio { reason } => gettext("No audio: {0}.").replace("{0}", reason),
            Self::NoCard { part } => gettext("{0} has no sound card, so it carries no audio.")
                .replace("{0}", &part_name(part)),
        }
    }

    /// What is amiss, in a line short enough for a row.
    #[must_use]
    pub fn line(&self) -> String {
        match *self {
            Self::SeenTwice { part, .. } => {
                gettext("{0} isn't hidden: some games see it twice and stutter")
                    .replace("{0}", &part_name(part))
            }
            // Why is the daemon's own text.
            Self::NoAudio { reason } => gettext("No audio: {0}").replace("{0}", reason),
            Self::NoCard { part } => {
                gettext("{0} has no sound card").replace("{0}", &part_name(part))
            }
        }
    }
}

/// What is amiss with `setup`, in the order it is said: the pads a game
/// may see twice, then what keeps its audio from being heard, which is
/// that the daemon has none, or which of its pads have no sound card.
/// `hiding` is how the daemon says pads are hidden, and `audio` how its
/// audio is. Empty for a setup with nothing amiss.
#[must_use]
pub fn amiss<'a>(
    setup: &'a Setup,
    pads: &'a [Pad],
    hiding: Option<Hiding>,
    audio: Option<&'a Audio>,
) -> Vec<Amiss<'a>> {
    let can_hide = hiding == Some(Hiding::Service);
    let mut found: Vec<Amiss<'a>> = setup
        .sources_seen_twice(pads)
        .map(|source| Amiss::SeenTwice {
            part: &source.name,
            can_hide,
        })
        .collect();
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
    fn what_is_amiss_is_said_in_a_sentence_and_in_a_line() {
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
                node: Some("/dev/input/event31".to_string()),
                battery: None,
                speakers: vec!["primary".to_string()],
                microphones: Vec::new(),
                haptics: Vec::new(),
            }],
            nodes: Vec::new(),
            stale: false,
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
        let found = amiss(&setup, &pads, Some(Hiding::Grab), Some(&off));
        assert_eq!(
            found,
            [
                Amiss::SeenTwice {
                    part: "primary",
                    can_hide: false
                },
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
        assert!(
            found[0]
                .sentence()
                .ends_with("The hiding service isn't running.")
        );
        assert_eq!(found[1].sentence(), "No audio: PipeWire went away.");
        assert!(found[2].sentence().ends_with("so it carries no audio."));
        // With the hiding service there, hiding the pad is the profile's
        // to ask; and with the daemon's audio on, only the card is said.
        let hidden = amiss(&setup, &pads, Some(Hiding::Service), Some(&Audio::On));
        assert!(hidden[0].sentence().ends_with("Set Visibility to Hidden."));
        assert_eq!(hidden.len(), 2);
    }
}
