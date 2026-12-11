//! What a pad holds, left where another thread can look at it.
//!
//! A setup has a view for each of its pads and each of its virtual
//! pads. While a view is watched, the input thread puts the state it
//! has for that pad into the view's one-slot mailbox after each piece
//! of its handling, which costs it some atomic stores and no wait:
//! whoever looks reads the latest state whole, as often or as seldom as
//! it likes, and nothing it does reaches the input thread. A view
//! nobody watches costs the thread one flag read.

use std::sync::atomic::{AtomicBool, Ordering};

use ctrlassist_core::{MAX_SOURCES, PadState, SinkId, SourceId};

use crate::mailbox::Mailbox;

/// A state's words, and one for what the pad has beside its controls.
const WORDS: usize = PadState::WORDS + 1;
const MOTION: u64 = 1;
const TOUCHPAD: u64 = 2;
const SECOND_TOUCHPAD: u64 = 4;

/// What a view holds: a pad's state, and whether its motion sensors
/// and its touchpads are read at all. A pad whose raw node isn't read
/// holds them at rest, which is not a reading of them, and a pad with
/// one touchpad holds the second at rest.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Seen {
    /// The state.
    pub state: PadState,
    /// Whether the state's motion is a reading of sensors.
    pub motion: bool,
    /// Whether the state's touchpad is a reading of one.
    pub touchpad: bool,
    /// Whether the state's second touchpad is a reading of one: a
    /// Steam Controller's left trackpad.
    pub second_touchpad: bool,
}

/// One pad's, or one virtual pad's, state for whoever watches it.
pub struct View {
    watched: AtomicBool,
    mailbox: Mailbox<WORDS>,
}

impl std::fmt::Debug for View {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("View")
            .field("watched", &self.watched())
            .finish_non_exhaustive()
    }
}

impl View {
    fn new() -> Self {
        Self {
            watched: AtomicBool::new(false),
            mailbox: Mailbox::new(),
        }
    }

    /// Says whether anyone watches. The input thread puts states here
    /// only while someone does, from its next piece of handling for the
    /// setup on: [`Command::Look`](crate::Command::Look) has it put one
    /// at once, for a pad that is doing nothing.
    pub fn watch(&self, on: bool) {
        self.watched.store(on, Ordering::Release);
    }

    /// Whether anyone watches.
    #[must_use]
    pub fn watched(&self) -> bool {
        self.watched.load(Ordering::Relaxed)
    }

    /// The state last put, and how many have been put: none before the
    /// first.
    #[must_use]
    pub fn seen(&self) -> Option<(u64, Seen)> {
        let (sequence, words) = self.mailbox.get();
        if sequence == 0 {
            return None;
        }
        let mut state = [0u64; PadState::WORDS];
        state.copy_from_slice(&words[..PadState::WORDS]);
        let has = words[PadState::WORDS];
        Some((
            sequence / 2,
            Seen {
                state: PadState::from_words(state),
                motion: has & MOTION != 0,
                touchpad: has & TOUCHPAD != 0,
                second_touchpad: has & SECOND_TOUCHPAD != 0,
            },
        ))
    }

    /// Puts a state in place of the one held. For the one thread that
    /// puts to this view, the input thread once a setup runs: two
    /// threads putting to one view would leave it torn.
    pub fn put(&self, seen: &Seen) {
        let mut words = [0u64; WORDS];
        words[..PadState::WORDS].copy_from_slice(&seen.state.to_words());
        words[PadState::WORDS] = [
            (seen.motion, MOTION),
            (seen.touchpad, TOUCHPAD),
            (seen.second_touchpad, SECOND_TOUCHPAD),
        ]
        .into_iter()
        .filter(|(read, _)| *read)
        .fold(0, |has, (_, bit)| has | bit);
        self.mailbox.put(words);
    }
}

/// A setup's views: one for each pad a graph can have, by source
/// number, and one for each of its virtual pads, by sink number. The
/// control side keeps them beside the setup it hands the input thread.
#[derive(Debug)]
pub struct Views {
    sources: Box<[View]>,
    sinks: Box<[View]>,
}

impl Views {
    /// Views for a setup of `sinks` virtual pads. There is one for
    /// every source a graph may have, so that a setup which takes
    /// another graph has those it needs.
    #[must_use]
    pub fn new(sinks: usize) -> Self {
        Self {
            sources: (0..MAX_SOURCES).map(|_| View::new()).collect(),
            sinks: (0..sinks).map(|_| View::new()).collect(),
        }
    }

    /// A pad's view.
    #[must_use]
    pub fn source(&self, source: SourceId) -> Option<&View> {
        self.sources.get(source.0)
    }

    /// A virtual pad's view.
    #[must_use]
    pub fn sink(&self, sink: SinkId) -> Option<&View> {
        self.sinks.get(sink.0)
    }

    pub(crate) fn sources(&self) -> &[View] {
        &self.sources
    }

    pub(crate) fn sinks(&self) -> &[View] {
        &self.sinks
    }

    /// Has no pad watched: the input thread's, as it takes a graph that
    /// numbers the pads anew. Whoever watches says so again by the new
    /// numbers.
    pub(crate) fn unwatch_sources(&self) {
        for view in &self.sources {
            view.watch(false);
        }
    }
}

#[cfg(test)]
mod tests {
    use ctrlassist_core::{Contact, Touchpad, gamepad};

    use super::*;

    #[test]
    fn a_view_holds_nothing_until_a_state_is_put_and_then_the_last() {
        let views = Views::new(1);
        let view = views.sink(SinkId(0)).unwrap();
        assert_eq!(view.seen(), None);
        assert!(views.sink(SinkId(1)).is_none());
        let first = Seen {
            state: PadState::NEUTRAL
                .with(gamepad::LEFT_X, 0.5)
                .with_second_touchpad(Touchpad::new([Contact::new(true, 0.25, 0.5), Contact::UP])),
            motion: true,
            touchpad: false,
            second_touchpad: true,
        };
        view.put(&first);
        assert_eq!(view.seen(), Some((1, first)));
        let second = Seen {
            state: PadState::NEUTRAL.with(gamepad::SOUTH, 1.0),
            motion: false,
            touchpad: true,
            second_touchpad: false,
        };
        view.put(&second);
        assert_eq!(view.seen(), Some((2, second)));
    }

    #[test]
    fn a_new_graph_s_pads_are_unwatched() {
        let views = Views::new(0);
        let view = views.source(SourceId(3)).unwrap();
        view.watch(true);
        assert!(view.watched());
        views.unwatch_sources();
        assert!(!view.watched());
    }
}
