//! The audio nodes: whose speakers a virtual pad's sound reaches, and
//! whose microphones it hears.
//!
//! No sound passes through here, as no rumble does. An audio node joins
//! one virtual pad to some of the graph's pads, in one direction, and each
//! step works out which of them it joins now: all of them, the one a
//! switch has selected, the ones the virtual pad's feedback goes to, or
//! the ones holding a button. Whoever carries the sound asks the graph
//! for the answer and applies it.

use crate::control::{ButtonBits, Control, PadState};
use crate::graph::{GraphError, MAX_INPUTS, MAX_SINKS};
use crate::ids::{SinkId, SourceId, SourceSet};

/// The most audio nodes one graph may have: one for each direction of
/// each virtual pad it may have.
pub const MAX_AUDIO: usize = 2 * MAX_SINKS;

/// Which pads a virtual pad's audio is joined to now.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct AudioRoute {
    /// The pads whose speakers its sound reaches.
    pub speakers: SourceSet,
    /// The pads whose microphones it hears.
    pub microphones: SourceSet,
    /// The pads whose actuators its sound for them drives: the ones its
    /// feedback goes to, as a rumble does.
    pub haptics: SourceSet,
}

/// Which end of a pad an audio node joins a virtual pad to.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum AudioEnd {
    /// What a game plays, out to the pads: a pad's speaker, or the
    /// headphones plugged into it.
    Speaker,
    /// What the pads hear, in to the game: a pad's microphone, or a
    /// plugged headset's.
    Microphone,
}

/// Which of its pads an audio node joins its virtual pad to.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum AudioMode {
    /// Every one of them.
    All,
    /// The one its switch last selected.
    Selected,
    /// The ones the virtual pad's feedback goes to: whoever a game's
    /// rumble reaches, which moves as the controls' own switches do.
    Active,
    /// The ones holding this button, for as long as each holds it. The
    /// button is taken out of those pads wherever the graph reads them,
    /// as a named switch's is, so no virtual pad sees it.
    Held(Control),
}

/// What moves an audio node's selection, besides a client asking.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum AudioSwitch {
    /// A button of the node's pads: of the one at this place among them,
    /// or of any. It is raised when the button goes from up on every pad
    /// it is read from to down on any, and moves the selection to the next
    /// pad that is there. The button is taken out of those pads wherever
    /// the graph reads them, so no node and no virtual pad sees it.
    Button {
        /// The pad whose button it is, by its place among the node's.
        pad: Option<usize>,
        /// The button.
        button: Control,
    },
    /// The named switch at this place among the graph's: the node selects
    /// with everything else that follows it, by its one selection, and has
    /// as many pads as its other followers have choices. The switch's
    /// button is read from the node's pads too. A node whose selected pad
    /// is gone joins none until the pad is back.
    Named(usize),
}

/// An audio node, as a profile describes it.
#[derive(Clone, PartialEq, Debug)]
pub struct AudioSpec {
    /// Which way the sound goes.
    pub end: AudioEnd,
    /// The virtual pad.
    pub sink: SinkId,
    /// The pads, each once: at least one and no more than a mux has
    /// inputs.
    pub pads: Vec<SourceId>,
    /// Which of them are joined.
    pub mode: AudioMode,
    /// What moves the selection. Only a node that selects has one.
    pub switch: Option<AudioSwitch>,
}

/// A button as a mask, if the control is one a pad state holds.
fn bit_of(control: Control) -> Option<ButtonBits> {
    match control {
        Control::Button(button) if control.is_valid() => Some((1 as ButtonBits) << button),
        _ => None,
    }
}

impl AudioSpec {
    /// Checks everything a profile can say about an audio node, against a
    /// graph of this many pads, virtual pads and named switches.
    pub(crate) fn validate(
        &self,
        sources: usize,
        sinks: usize,
        switches: usize,
    ) -> Result<(), GraphError> {
        let distinct = SourceSet::of(&self.pads).iter().count() == self.pads.len();
        if self.sink.0 >= sinks
            || self.pads.is_empty()
            || self.pads.len() > MAX_INPUTS
            || self.pads.iter().any(|pad| pad.0 >= sources)
            || !distinct
        {
            return Err(GraphError::BadAudio);
        }
        if let AudioMode::Held(button) = self.mode
            && bit_of(button).is_none()
        {
            return Err(GraphError::BadAudio);
        }
        match self.switch {
            None => Ok(()),
            // A switch on a node that never selects would only keep a
            // button from the games.
            Some(_) if self.mode != AudioMode::Selected => Err(GraphError::BadAudio),
            Some(AudioSwitch::Button { pad, button }) => {
                if bit_of(button).is_none() || pad.is_some_and(|pad| pad >= self.pads.len()) {
                    Err(GraphError::BadAudio)
                } else {
                    Ok(())
                }
            }
            Some(AudioSwitch::Named(switch)) if switch >= switches => Err(GraphError::BadAudio),
            Some(AudioSwitch::Named(_)) => Ok(()),
        }
    }

    /// The buttons this node reads for itself, and the pads it reads them
    /// from: its own switch's, or the one that is held. A named switch's
    /// is the switch's to say.
    pub(crate) fn takes(&self) -> Option<(ButtonBits, SourceSet)> {
        match (self.mode, self.switch) {
            (AudioMode::Held(button), _) => Some((bit_of(button)?, SourceSet::of(&self.pads))),
            (_, Some(AudioSwitch::Button { pad, button })) => {
                let pads = match pad {
                    Some(pad) => (*self.pads.get(pad)?).into(),
                    None => SourceSet::of(&self.pads),
                };
                Some((bit_of(button)?, pads))
            }
            _ => None,
        }
    }

    /// The named switch this node follows, if it does.
    pub(crate) fn named(&self) -> Option<usize> {
        match self.switch {
            Some(AudioSwitch::Named(switch)) => Some(switch),
            _ => None,
        }
    }
}

/// An audio node as it runs.
pub(crate) struct Audio {
    pub(crate) end: AudioEnd,
    pub(crate) sink: usize,
    pads: Vec<SourceId>,
    mode: AudioMode,
    /// The named switch it follows.
    pub(crate) follows: Option<usize>,
    /// Its own switch's button and the pads it is read from.
    switch: Option<(ButtonBits, SourceSet)>,
    /// The button that joins a pad while held.
    held: ButtonBits,
    selected: usize,
    switch_down: bool,
    /// The pads it joins its virtual pad to, as of the last step.
    pub(crate) joined: SourceSet,
}

impl Audio {
    /// A node from a spec that [`AudioSpec::validate`] has passed.
    pub(crate) fn new(spec: AudioSpec) -> Self {
        let taken = spec.takes();
        let held = matches!(spec.mode, AudioMode::Held(_));
        Self {
            end: spec.end,
            sink: spec.sink.0,
            follows: spec.named(),
            switch: taken.filter(|_| !held),
            held: taken.filter(|_| held).map_or(0, |(bit, _)| bit),
            mode: spec.mode,
            pads: spec.pads,
            selected: 0,
            switch_down: false,
            joined: SourceSet::EMPTY,
        }
    }

    fn is_present(&self, place: usize, present: &[bool]) -> bool {
        self.pads
            .get(place)
            .is_some_and(|pad| present.get(pad.0).copied().unwrap_or(false))
    }

    /// Moves the selection to the next pad that is there, as its button
    /// would. A node that follows a named switch is moved by the switch.
    pub(crate) fn switch(&mut self, present: &[bool]) {
        for step in 1..=self.pads.len() {
            let candidate = (self.selected + step) % self.pads.len();
            if self.is_present(candidate, present) {
                self.selected = candidate;
                return;
            }
        }
    }

    /// Selects a pad by its place, as a client asks. Does nothing if it
    /// is out of range or the pad is gone, so a repeated or stale request
    /// is harmless.
    pub(crate) fn select(&mut self, place: usize, present: &[bool]) {
        if self.is_present(place, present) {
            self.selected = place;
        }
    }

    /// The place of the pad selected, if the node selects.
    pub(crate) fn selected(&self) -> Option<usize> {
        (self.mode == AudioMode::Selected).then_some(self.selected)
    }

    /// Works out the pads joined now. `states` are the pads' own, with
    /// every button they hold; `named` is the selection of the switch the
    /// node follows, and `feedback` where the virtual pad's feedback goes.
    pub(crate) fn step(
        &mut self,
        states: &[PadState],
        present: &[bool],
        named: Option<usize>,
        feedback: SourceSet,
    ) {
        let holds = |pad: SourceId, bit: ButtonBits| {
            present.get(pad.0).copied().unwrap_or(false)
                && states
                    .get(pad.0)
                    .is_some_and(|state| state.buttons() & bit != 0)
        };
        if let Some((bit, pads)) = self.switch {
            let down = pads.iter().any(|pad| holds(pad, bit));
            if down && !self.switch_down {
                self.switch(present);
            }
            self.switch_down = down;
        }
        if self.mode == AudioMode::Selected {
            match named {
                // The switch's selection as it is, gone or not, so that
                // what follows it never comes apart.
                Some(selected) => self.selected = selected,
                // A selection of its own never rests on a pad that is
                // gone while another is there.
                None if !self.is_present(self.selected, present) => self.switch(present),
                None => {}
            }
        }
        let mut joined = SourceSet::EMPTY;
        for (place, pad) in self.pads.iter().enumerate() {
            let there = present.get(pad.0).copied().unwrap_or(false);
            let joins = match self.mode {
                AudioMode::All => true,
                AudioMode::Selected => place == self.selected,
                AudioMode::Active => feedback.contains(*pad),
                AudioMode::Held(_) => holds(*pad, self.held),
            };
            if there && joins {
                joined |= (*pad).into();
            }
        }
        self.joined = joined;
    }
}
