//! What an interface has asked of each profile and not yet had answered:
//! out of it a profile's row says that something is on its way, in place
//! of how the profile is, until that has landed.

use std::collections::BTreeMap;

use super::requests::Request;
use super::status::Status;

/// What is on its way for one profile.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Progress {
    /// Requests asked of it and not settled.
    requests: usize,
    /// Whether the one under way is a change kept that the setup
    /// running the profile is taking up.
    applying: bool,
}

/// What is on its way, for each profile something was asked of.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct UnderWay {
    by_profile: BTreeMap<String, Progress>,
}

impl Request {
    /// The profile whose row says the request is on its way, or none for
    /// one that isn't said there. What is asked of a setup isn't: its
    /// row goes on saying how the profile is, its setup's phase among
    /// it. Nor is what is asked of a pad or of the daemon.
    #[must_use]
    pub fn said_on_row(&self) -> Option<&str> {
        match self {
            Self::Put { name, .. } | Self::Start(name) | Self::Delete(name) => Some(name),
            Self::Copy { to, .. } => Some(to),
            Self::Rename { from, .. } => Some(from),
            Self::Stop(_)
            | Self::Update(_)
            | Self::Cost(_)
            | Self::Select { .. }
            | Self::Identify(_)
            | Self::Forget(_)
            | Self::Reload => None,
        }
    }
}

impl UnderWay {
    /// Counts one more request on its way for the profile `name`.
    pub fn begin(&mut self, name: &str) {
        self.by_profile
            .entry(name.to_string())
            .or_default()
            .requests += 1;
    }

    /// Notes that the change under way for `name` was kept, and the
    /// setup running the profile is taking it up.
    pub fn apply(&mut self, name: &str) {
        if let Some(progress) = self.by_profile.get_mut(name) {
            progress.applying = true;
        }
    }

    /// Counts one request for `name` settled: done, refused, or passed
    /// over for a later one that carries it.
    pub fn end(&mut self, name: &str) {
        if let Some(progress) = self.by_profile.get_mut(name) {
            progress.requests = progress.requests.saturating_sub(1);
            progress.applying = false;
            if progress.requests == 0 {
                self.by_profile.remove(name);
            }
        }
    }

    /// Counts `request` as on its way, where a row says it; and as
    /// applying, where `runs` says a setup runs the profile it changes,
    /// which the daemon has take the change up before it answers.
    pub fn ask(&mut self, request: &Request, runs: bool) {
        if let Some(name) = request.said_on_row() {
            self.begin(name);
            if runs && matches!(request, Request::Put { .. }) {
                self.apply(name);
            }
        }
    }

    /// Counts `request` as settled, where a row said it.
    pub fn answer(&mut self, request: &Request) {
        if let Some(name) = request.said_on_row() {
            self.end(name);
        }
    }

    /// What the profile `name`'s row says in place of how it is, while
    /// something asked of it is on its way.
    #[must_use]
    pub fn status(&self, name: &str) -> Option<Status> {
        self.by_profile.get(name).map(|progress| {
            if progress.applying {
                Status::Applying
            } else {
                Status::Saving
            }
        })
    }

    /// Forgets everything, as when the daemon went.
    pub fn clear(&mut self) {
        self.by_profile.clear();
    }

    /// Whether nothing is on its way.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.by_profile.is_empty()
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
    fn a_profile_says_saving_or_applying_until_what_was_asked_of_it_has_landed() {
        let mut under_way = UnderWay::default();
        assert_eq!(under_way.status("couch"), None);
        // A change to one nothing runs is saving; two are, until both
        // have landed.
        under_way.ask(&put("couch"), false);
        under_way.ask(&put("couch"), false);
        assert_eq!(under_way.status("couch"), Some(Status::Saving));
        under_way.answer(&put("couch"));
        assert_eq!(under_way.status("couch"), Some(Status::Saving));
        under_way.answer(&put("couch"));
        assert_eq!(under_way.status("couch"), None);
        assert!(under_way.is_empty());
        // A change to one that runs is being applied, until it lands.
        under_way.ask(&put("den"), true);
        assert_eq!(under_way.status("den"), Some(Status::Applying));
        assert_eq!(under_way.status("couch"), None);
        under_way.answer(&put("den"));
        assert_eq!(under_way.status("den"), None);
        // A start of one that runs applies nothing.
        under_way.ask(&Request::Start("den".to_string()), true);
        assert_eq!(under_way.status("den"), Some(Status::Saving));
        under_way.clear();
        assert!(under_way.is_empty());
        // One settled that was never counted changes nothing.
        under_way.answer(&put("loft"));
        assert!(under_way.is_empty());
    }

    #[test]
    fn what_is_asked_of_a_setup_a_pad_or_the_daemon_is_not_said_on_a_row() {
        let name = || "couch".to_string();
        let copy = Request::Copy {
            from: "den".to_string(),
            to: name(),
            toml: String::new(),
        };
        let rename = Request::Rename {
            from: "den".to_string(),
            to: name(),
            toml: String::new(),
        };
        assert_eq!(put("couch").said_on_row(), Some("couch"));
        assert_eq!(Request::Start(name()).said_on_row(), Some("couch"));
        assert_eq!(Request::Delete(name()).said_on_row(), Some("couch"));
        assert_eq!(copy.said_on_row(), Some("couch"));
        assert_eq!(rename.said_on_row(), Some("den"));
        let mut under_way = UnderWay::default();
        for request in [
            Request::Stop(name()),
            Request::Update(name()),
            Request::Cost(name()),
            Request::Select {
                setup: name(),
                node: "mux".to_string(),
                choice: "assist".to_string(),
            },
            Request::Identify("address:aa".to_string()),
            Request::Forget("address:aa".to_string()),
            Request::Reload,
        ] {
            assert_eq!(request.said_on_row(), None, "{request:?}");
            under_way.ask(&request, true);
        }
        assert!(under_way.is_empty());
    }
}
