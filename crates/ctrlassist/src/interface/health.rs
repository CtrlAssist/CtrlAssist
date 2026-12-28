//! Whether a service is there and whether this client can talk to it:
//! worked out once, for the daemon, the hiding service and the tray.

use ctrlassist_protocol::{VERSION, is_compatible};

use crate::Hiding;

/// Whether a service runs, as far as its client can tell.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Presence {
    /// The client hasn't found out yet: it reads as not available
    /// before it has looked.
    Unknown,
    /// Not running.
    #[default]
    Away,
    /// Its liveliness token is up.
    Up,
}

impl Presence {
    /// A client's reading. Read `known` before `available`: a service
    /// found between the two reads then reads as up.
    #[must_use]
    pub const fn read(known: bool, available: bool) -> Self {
        match (available, known) {
            (true, _) => Self::Up,
            (false, true) => Self::Away,
            (false, false) => Self::Unknown,
        }
    }

    /// Whether the service is there.
    #[must_use]
    pub fn is_up(self) -> bool {
        self == Self::Up
    }

    /// Whether what the service publishes isn't known yet: it hasn't
    /// been found yet, or it is up and `hydrated` says not all of it
    /// has arrived.
    #[must_use]
    pub const fn is_loading(self, hydrated: bool) -> bool {
        match self {
            Self::Unknown => true,
            Self::Up => !hydrated,
            Self::Away => false,
        }
    }
}

/// How a service is, to the client that asks. An interface draws each
/// its own way and says it in a sentence of its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Health {
    /// Not known yet whether it runs.
    Looking,
    /// Not running.
    Offline,
    /// Running, with nothing against it.
    Ok,
    /// Running another patch release than this client: usable, and
    /// worth a note.
    Skew,
    /// Running a release this client can't talk to.
    Incompatible,
}

/// A service's health from whether it runs and the version it reports:
/// being looked for until its client knows whether it runs, then
/// unusable on another release line, usable with a note on another
/// patch release, and taken as fine until it has said.
#[must_use]
pub fn health(presence: Presence, version: Option<&str>) -> Health {
    match (presence, version) {
        (Presence::Unknown, _) => Health::Looking,
        (Presence::Away, _) => Health::Offline,
        (Presence::Up, None) => Health::Ok,
        (Presence::Up, Some(theirs)) if !is_compatible(VERSION, theirs) => Health::Incompatible,
        (Presence::Up, Some(theirs)) if theirs != VERSION => Health::Skew,
        (Presence::Up, Some(_)) => Health::Ok,
    }
}

/// The hiding service's health, as the daemon finds it: `presence` is
/// the daemon's, `hiding` how it says pads are hidden, and `version` the
/// service's where the daemon has said one. Absent with no daemon to
/// ask, while the daemon hasn't said, and where pads are only grabbed;
/// being looked for while the daemon is, and while the daemon, just
/// started, is still looking for it; and judged by its version where it
/// says one.
#[must_use]
pub fn hider_health(presence: Presence, hiding: Option<Hiding>, version: Option<&str>) -> Health {
    match (presence, hiding) {
        (Presence::Up, Some(Hiding::Service)) => health(Presence::Up, version),
        (Presence::Unknown, _) | (Presence::Up, Some(Hiding::Looking)) => Health::Looking,
        // Only grabbed, not said yet, no daemon, or a mechanism from a
        // later release, which this version can't tell the service's
        // health by. The protocol marks the enum non-exhaustive, so the
        // last can't be left out.
        (Presence::Up, _) | (Presence::Away, _) => Health::Offline,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn health_goes_by_whether_a_service_runs_and_the_version_it_reports() {
        let (unknown, away, up) = (Presence::Unknown, Presence::Away, Presence::Up);
        assert_eq!(health(away, None), Health::Offline);
        assert_eq!(health(away, Some(VERSION)), Health::Offline);
        // Not known yet whether it runs: neither there nor absent.
        assert_eq!(health(unknown, None), Health::Looking);
        assert_eq!(health(unknown, Some(VERSION)), Health::Looking);
        // Running, and nothing against it yet.
        assert_eq!(health(up, None), Health::Ok);
        assert_eq!(health(up, Some(VERSION)), Health::Ok);
        assert_eq!(health(up, Some("99.0.0")), Health::Incompatible);
        assert_eq!(health(up, Some("not a version")), Health::Incompatible);
    }

    /// A client that hasn't found out yet reads as neither: only one
    /// that knows its service is away reads as away.
    #[test]
    fn a_presence_is_away_only_once_known() {
        assert_eq!(Presence::read(false, false), Presence::Unknown);
        assert_eq!(Presence::read(true, false), Presence::Away);
        assert_eq!(Presence::read(true, true), Presence::Up);
        assert_eq!(Presence::read(false, true), Presence::Up);
        assert!(Presence::Unknown.is_loading(true));
        assert!(Presence::Up.is_loading(false));
        assert!(!Presence::Away.is_loading(false));
    }

    #[test]
    fn the_hiding_service_is_judged_through_the_daemon() {
        let up = Presence::Up;
        assert_eq!(
            hider_health(up, Some(Hiding::Service), Some(VERSION)),
            Health::Ok
        );
        assert_eq!(
            hider_health(up, Some(Hiding::Service), Some("99.0.0")),
            Health::Incompatible
        );
        assert_eq!(
            hider_health(up, Some(Hiding::Looking), None),
            Health::Looking
        );
        assert_eq!(hider_health(up, Some(Hiding::Grab), None), Health::Offline);
        assert_eq!(hider_health(up, None, None), Health::Offline);
        assert_eq!(hider_health(Presence::Unknown, None, None), Health::Looking);
        assert_eq!(
            hider_health(Presence::Away, Some(Hiding::Service), Some(VERSION)),
            Health::Offline
        );
    }
}
