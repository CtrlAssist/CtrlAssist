//! What an interface asks of the daemon, what comes of it, and which of
//! what it asks waits for which: written once, so that the same click
//! does the same thing from every interface.

use std::time::Duration;

use crate::{DaemonClient, Error, ReloadReport};

/// How long Identify buzzes a pad: the command line's default.
pub const IDENTIFY: Duration = Duration::from_millis(600);

/// Something an interface asks of the daemon.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Request {
    /// Keep a profile as this text, and have a setup running it take
    /// the change up at once: as it runs where it can, and by a restart
    /// where it can't.
    Put {
        /// The profile.
        name: String,
        /// Its whole text.
        toml: String,
        /// The pad a pick put on one of its parts, to identify once the
        /// profile is kept: one connected, with something to be told by.
        /// A pad that changed places with it is left alone.
        identify: Option<String>,
    },
    /// Run a profile.
    Start(String),
    /// Stop the setup running a profile.
    Stop(String),
    /// Have a setup take its profile up as it is kept now.
    Update(String),
    /// Ask what taking a setup's changed profile up would cost.
    Cost(String),
    /// Have a node of a setup select a choice.
    Select {
        /// The setup.
        setup: String,
        /// The node.
        node: String,
        /// The choice, by its name among the node's.
        choice: String,
    },
    /// Keep a profile's text as a new profile, beside the one it has.
    Copy {
        /// The profile copied.
        from: String,
        /// The new profile.
        to: String,
        /// Its text.
        toml: String,
    },
    /// Keep a profile under another name, and stop keeping it under the
    /// one it had.
    Rename {
        /// The name it has.
        from: String,
        /// The name it gets.
        to: String,
        /// Its text.
        toml: String,
    },
    /// Stop keeping a profile.
    Delete(String),
    /// Buzz a pad.
    Identify(String),
    /// Stop remembering a pad.
    Forget(String),
    /// Have the daemon read its files again.
    Reload,
}

/// Where a request waits its turn: what is asked of one profile, or of
/// the setup running it, or of one pad, is done in the order asked, and
/// beside what is asked of the others.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Lane {
    /// A profile's, and its setup's.
    Profile(String),
    /// A pad's.
    Pad(String),
}

impl Request {
    /// The lane it waits its turn on, or none for one asked at once: a
    /// reload, and what an update would cost, a question that changes
    /// nothing. A copy waits on the lane of the profile it makes, and a
    /// rename on that of the name the profile has.
    #[must_use]
    pub fn lane(&self) -> Option<Lane> {
        match self {
            Self::Put { name, .. }
            | Self::Start(name)
            | Self::Stop(name)
            | Self::Update(name)
            | Self::Delete(name) => Some(Lane::Profile(name.clone())),
            Self::Select { setup, .. } => Some(Lane::Profile(setup.clone())),
            Self::Copy { to, .. } => Some(Lane::Profile(to.clone())),
            Self::Rename { from, .. } => Some(Lane::Profile(from.clone())),
            Self::Identify(pad) | Self::Forget(pad) => Some(Lane::Pad(pad.clone())),
            Self::Cost(_) | Self::Reload => None,
        }
    }

    /// Whether it is a stop, which is sent past what is under way on its
    /// lane: a start may not answer until it is stopped.
    #[must_use]
    pub fn is_stop(&self) -> bool {
        matches!(self, Self::Stop(_))
    }

    /// Whether a stop sent past it while it waits leaves it nothing to
    /// do: a start, or an update or a hand-over of the setup that is
    /// being stopped. What is asked of the profile itself still waits: a
    /// change is kept and a delete made, whatever runs.
    #[must_use]
    pub fn ends_with_its_setup(&self) -> bool {
        matches!(self, Self::Start(_) | Self::Update(_) | Self::Select { .. })
    }

    /// Whether `next`, asked on the same lane after this one and before
    /// this one is begun, carries it whole: both are changes to one
    /// profile, each its whole text, so only the later need be kept.
    #[must_use]
    pub fn is_carried_by(&self, next: &Self) -> bool {
        matches!(
            (self, next),
            (Self::Put { name, .. }, Self::Put { name: later, .. }) if name == later
        )
    }
}

/// What came of a request.
#[derive(Debug)]
pub enum Outcome {
    /// Done, with nothing more to say of it than that.
    Done,
    /// A change was kept, and the setup running the profile was started
    /// anew to take it, which a game sees as its pad going and another
    /// coming.
    Restarted {
        /// The start number the setup has now.
        start: u32,
    },
    /// A change was kept, and the setup running the profile didn't take
    /// it up, and why.
    Untaken(Error),
    /// A setup took its profile up.
    Updated {
        /// Whether its virtual pads were made anew, which a game sees as
        /// its pad going and another coming.
        disruptive: bool,
    },
    /// What taking a setup's changed profile up would cost.
    Cost {
        /// Whether its virtual pads would be made anew.
        disruptive: bool,
    },
    /// The daemon read its files again, and what it found.
    Reloaded(ReloadReport),
    /// A rename whose new name is kept and whose old one couldn't be
    /// deleted, and why.
    HalfRenamed(Error),
    /// Not done, and why.
    Refused(Error),
}

impl Outcome {
    /// Whether nothing was done.
    #[must_use]
    pub fn is_refused(&self) -> bool {
        matches!(self, Self::Refused(_))
    }
}

/// Asks `daemon` for `request`, and says what came of it.
///
/// The pad a pick put on a part is identified once its profile is kept,
/// so that the pick can be checked against the pad in hand; a pad that
/// won't be is no failure of the pick.
pub async fn perform(daemon: &DaemonClient, request: &Request) -> Outcome {
    let plain = |done: Result<(), Error>| match done {
        Ok(()) => Outcome::Done,
        Err(error) => Outcome::Refused(error),
    };
    match request {
        Request::Put {
            name,
            toml,
            identify,
        } => {
            if let Err(error) = daemon.put_profile(name, toml).await {
                return Outcome::Refused(error);
            }
            let outcome = take_up(daemon, name, toml).await;
            // Once the change is taken, so that the pad buzzes as the
            // part it now is.
            if let (Some(pad), Outcome::Done | Outcome::Restarted { .. }) = (identify, &outcome) {
                drop(daemon.identify_pad(pad, IDENTIFY).await);
            }
            outcome
        }
        Request::Start(name) => plain(daemon.start_setup(name).await),
        Request::Stop(name) => plain(daemon.stop_setup(name).await),
        Request::Update(setup) => match daemon.update_setup(setup, true).await {
            Ok(done) => Outcome::Updated {
                disruptive: done.disruptive,
            },
            Err(error) => Outcome::Refused(error),
        },
        Request::Cost(setup) => match daemon.update_setup(setup, false).await {
            Ok(cost) => Outcome::Cost {
                disruptive: cost.disruptive,
            },
            Err(error) => Outcome::Refused(error),
        },
        Request::Select {
            setup,
            node,
            choice,
        } => plain(daemon.select_choice(setup, node, Some(choice)).await),
        Request::Copy { to, toml, .. } => plain(daemon.put_profile(to, toml).await),
        Request::Rename { from, to, toml } => {
            if let Err(error) = daemon.put_profile(to, toml).await {
                return Outcome::Refused(error);
            }
            match daemon.delete_profile(from).await {
                Ok(()) => Outcome::Done,
                Err(error) => Outcome::HalfRenamed(error),
            }
        }
        Request::Delete(name) => plain(daemon.delete_profile(name).await),
        Request::Identify(pad) => plain(daemon.identify_pad(pad, IDENTIFY).await),
        Request::Forget(pad) => plain(daemon.forget_pad(pad).await),
        Request::Reload => match daemon.reload().await {
            Ok(read) => Outcome::Reloaded(read),
            Err(error) => Outcome::Refused(error),
        },
    }
}

/// Has the setup running the profile `name`, if one does, take up the
/// profile now kept as `toml`. A profile still short of its pads is kept
/// as not set up, which a setup can't take up, so none is asked to; that
/// is read from the text kept, the mirror's word on the profile being a
/// moment behind the answer.
async fn take_up(daemon: &DaemonClient, name: &str, toml: &str) -> Outcome {
    let runs = matches!(daemon.setup(name), Ok(Some(_)));
    let whole = ctrlassist_protocol::profile::Profile::unchosen_pads(toml).is_empty();
    if !(runs && whole) {
        return Outcome::Done;
    }
    match daemon.update_setup(name, true).await {
        Ok(taken) if taken.disruptive => Outcome::Restarted { start: taken.start },
        Ok(_) => Outcome::Done,
        Err(error) => Outcome::Untaken(error),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn put(name: &str) -> Request {
        Request::Put {
            name: name.to_string(),
            toml: String::new(),
            identify: None,
        }
    }

    #[test]
    fn each_profile_and_each_pad_has_a_lane_and_a_question_none() {
        let couch = Some(Lane::Profile("couch".to_string()));
        assert_eq!(put("couch").lane(), couch);
        assert_eq!(Request::Start("couch".to_string()).lane(), couch);
        assert_eq!(Request::Stop("couch".to_string()).lane(), couch);
        assert_eq!(
            Request::Select {
                setup: "couch".to_string(),
                node: "mux".to_string(),
                choice: "assist".to_string(),
            }
            .lane(),
            couch
        );
        // A copy makes the new profile, and a rename is of the old.
        let copy = |rename| {
            let (from, to, toml) = ("den".to_string(), "couch".to_string(), String::new());
            if rename {
                Request::Rename { from, to, toml }
            } else {
                Request::Copy { from, to, toml }
            }
        };
        assert_eq!(copy(false).lane(), couch);
        assert_eq!(copy(true).lane(), Some(Lane::Profile("den".to_string())));
        assert_eq!(
            Request::Identify("address:aa".to_string()).lane(),
            Some(Lane::Pad("address:aa".to_string()))
        );
        assert_eq!(Request::Reload.lane(), None);
        assert_eq!(Request::Cost("couch".to_string()).lane(), None);
    }

    #[test]
    fn a_stop_ends_what_waited_for_its_setup_and_a_change_carries_the_one_before() {
        assert!(Request::Stop("couch".to_string()).is_stop());
        assert!(!Request::Start("couch".to_string()).is_stop());
        assert!(Request::Start("couch".to_string()).ends_with_its_setup());
        assert!(Request::Update("couch".to_string()).ends_with_its_setup());
        assert!(!put("couch").ends_with_its_setup());
        assert!(!Request::Delete("couch".to_string()).ends_with_its_setup());
        assert!(put("couch").is_carried_by(&put("couch")));
        assert!(!put("couch").is_carried_by(&put("den")));
        assert!(!put("couch").is_carried_by(&Request::Delete("couch".to_string())));
    }
}
