//! What an interface has asked of each profile and not yet had answered:
//! out of it a profile's row says that something is on its way, in place
//! of how the profile is, until that has landed; a profile asked to go
//! is asked nothing more; only the last change asked of a profile has
//! its outcome said; and a selection follows a rename to the new name.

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
    /// Changes asked of it and not settled, among the requests.
    changes: usize,
    /// Whether it was asked to go, by a delete or a rename, and hasn't
    /// been answered.
    going: bool,
}

/// What is on its way, for each profile something was asked of.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct UnderWay {
    by_profile: BTreeMap<String, Progress>,
    /// The rename a selection is to follow: the name it is on, and the
    /// name it moves to once that one is listed.
    followed: Option<(String, String)>,
}

impl Request {
    /// The profiles whose rows say the request is on its way: the one
    /// it is asked of, and for a rename both names, the one the profile
    /// has first, the new one having a row already in an interface that
    /// holds something of it. None for one that isn't said on a row.
    /// What is asked of a setup isn't: its row goes on saying how the
    /// profile is, its setup's phase among it. Nor is what is asked of a
    /// pad or of the daemon.
    #[must_use]
    pub fn said_on_rows(&self) -> Vec<&str> {
        match self {
            Self::Put { name, .. } | Self::Start(name) | Self::Delete(name) => vec![name],
            Self::Copy { to, .. } => vec![to],
            Self::Rename { from, to, .. } => vec![from, to],
            Self::Stop(_)
            | Self::Select { .. }
            | Self::Identify(_)
            | Self::Forget(_)
            | Self::Reload => Vec::new(),
        }
    }

    /// The profile it asks to go: one deleted, or one renamed, by the
    /// name it has.
    fn asks_to_go(&self) -> Option<&str> {
        match self {
            Self::Delete(name) | Self::Rename { from: name, .. } => Some(name),
            _ => None,
        }
    }

    /// The profile it is a change to.
    fn changes(&self) -> Option<&str> {
        match self {
            Self::Put { name, .. } => Some(name),
            _ => None,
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
        for name in request.said_on_rows() {
            self.begin(name);
        }
        if let Some(progress) = request
            .changes()
            .and_then(|name| self.by_profile.get_mut(name))
        {
            progress.changes += 1;
            progress.applying |= runs;
        }
        if let Some(progress) = request
            .asks_to_go()
            .and_then(|name| self.by_profile.get_mut(name))
        {
            progress.going = true;
        }
    }

    /// Counts `request` as settled, where a row said it: done, refused,
    /// passed over for a later one that carries it, or ended by a stop.
    pub fn answer(&mut self, request: &Request) {
        if let Some(progress) = request
            .changes()
            .and_then(|name| self.by_profile.get_mut(name))
        {
            progress.changes = progress.changes.saturating_sub(1);
        }
        if let Some(progress) = request
            .asks_to_go()
            .and_then(|name| self.by_profile.get_mut(name))
        {
            progress.going = false;
        }
        for name in request.said_on_rows() {
            self.end(name);
        }
    }

    /// Whether the profile `name` was asked to go, by a delete or a
    /// rename not answered yet: nothing more is asked of it, since a
    /// change asked now would come after it has gone, and keep it.
    #[must_use]
    pub fn is_going(&self, name: &str) -> bool {
        self.by_profile
            .get(name)
            .is_some_and(|progress| progress.going)
    }

    /// Whether a change to the profile `name` is asked and not settled.
    /// Asked as a change is answered, after [`answer`](Self::answer), it
    /// says whether a later one is still to come: that one carries this
    /// one whole, and its outcome is the one to say.
    #[must_use]
    pub fn has_change(&self, name: &str) -> bool {
        self.by_profile
            .get(name)
            .is_some_and(|progress| progress.changes > 0)
    }

    /// Has a selection on `from` follow its rename to `to`, once `to`
    /// is listed.
    pub fn follow(&mut self, from: &str, to: &str) {
        self.followed = Some((from.to_string(), to.to_string()));
    }

    /// Whether a selection waits to follow a rename.
    #[must_use]
    pub fn is_following(&self) -> bool {
        self.followed.is_some()
    }

    /// The profile a selection is on once the profiles `listed` says
    /// are listed are shown, having been on `was`: the same, or the name
    /// a rename gave it, once that name is listed. A rename is
    /// remembered only while the selection waits on the name it had and
    /// that name is listed: one the selection has left isn't followed,
    /// and none is left over to move a later selection.
    pub fn selection_after(&mut self, was: &str, listed: impl Fn(&str) -> bool) -> String {
        match self.followed.take() {
            Some((from, to)) if from == was && listed(&to) => to,
            Some((from, to)) if from == was && listed(&from) => {
                self.followed = Some((from, to));
                was.to_string()
            }
            _ => was.to_string(),
        }
    }

    /// Notes that the rename of `from` to `to` was refused, with the
    /// selection on `selected`. One that went ahead to the new name
    /// goes back to the old, once that is listed; one still on the old
    /// name waits for the new no longer; one waiting on another
    /// profile's rename is left to it.
    pub fn rename_refused(&mut self, selected: &str, from: &str, to: &str) {
        if selected == to {
            self.followed = Some((to.to_string(), from.to_string()));
        } else if self.followed.as_ref().is_some_and(|(_, new)| new == to) {
            self.followed = None;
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
        self.followed = None;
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
        assert_eq!(put("couch").said_on_rows(), ["couch"]);
        assert_eq!(Request::Start(name()).said_on_rows(), ["couch"]);
        assert_eq!(Request::Delete(name()).said_on_rows(), ["couch"]);
        assert_eq!(copy.said_on_rows(), ["couch"]);
        assert_eq!(rename.said_on_rows(), ["den", "couch"]);
        let mut under_way = UnderWay::default();
        for request in [
            Request::Stop(name()),
            Request::Select {
                setup: name(),
                node: "mux".to_string(),
                choice: "assist".to_string(),
            },
            Request::Identify("address:aa".to_string()),
            Request::Forget("address:aa".to_string()),
            Request::Reload,
        ] {
            assert!(request.said_on_rows().is_empty(), "{request:?}");
            under_way.ask(&request, true);
        }
        assert!(under_way.is_empty());
    }

    fn rename(from: &str, to: &str) -> Request {
        Request::Rename {
            from: from.to_string(),
            to: to.to_string(),
            toml: String::new(),
        }
    }

    #[test]
    fn a_profile_asked_to_go_is_going_until_that_is_answered() {
        let mut under_way = UnderWay::default();
        let delete = Request::Delete("den".to_string());
        under_way.ask(&put("den"), false);
        assert!(!under_way.is_going("den"));
        under_way.ask(&delete, false);
        assert!(under_way.is_going("den"));
        // The change asked before it lands first, and it is going still.
        under_way.answer(&put("den"));
        assert!(under_way.is_going("den"));
        under_way.answer(&delete);
        assert!(!under_way.is_going("den"));
        assert!(under_way.is_empty());
        // A rename is of both names, and only the old one goes.
        let moved = rename("den", "couch");
        under_way.ask(&moved, false);
        assert!(under_way.is_going("den") && !under_way.is_going("couch"));
        assert_eq!(under_way.status("couch"), Some(Status::Saving));
        under_way.answer(&moved);
        assert!(under_way.is_empty());
    }

    #[test]
    fn only_the_last_change_asked_of_a_profile_is_the_one_to_say() {
        let mut under_way = UnderWay::default();
        assert!(!under_way.has_change("den"));
        under_way.ask(&put("den"), false);
        under_way.ask(&put("den"), false);
        under_way.ask(&Request::Start("den".to_string()), false);
        // The first answered: a later one is still to come.
        under_way.answer(&put("den"));
        assert!(under_way.has_change("den"));
        // The last: none is, though a start still is on its way.
        under_way.answer(&put("den"));
        assert!(!under_way.has_change("den"));
        assert_eq!(under_way.status("den"), Some(Status::Saving));
        assert!(!under_way.has_change("couch"));
    }

    #[test]
    fn a_selection_follows_a_rename_once_the_new_name_is_listed() {
        let listed = |names: &'static [&'static str]| move |name: &str| names.contains(&name);
        let mut under_way = UnderWay::default();
        // Nothing followed: the selection stays.
        assert_eq!(under_way.selection_after("den", listed(&["den"])), "den");

        // It waits on the old name until the new one is listed.
        under_way.follow("den", "study");
        assert_eq!(under_way.selection_after("den", listed(&["den"])), "den");
        assert!(under_way.is_following());
        assert_eq!(
            under_way.selection_after("den", listed(&["den", "study"])),
            "study"
        );
        assert!(!under_way.is_following());

        // One that has moved elsewhere is left where it went, and
        // nothing is left to move a later selection.
        under_way.follow("study", "nook");
        assert_eq!(
            under_way.selection_after("loft", listed(&["loft", "nook"])),
            "loft"
        );
        assert!(!under_way.is_following());

        // An old name that goes before the new one is listed is a
        // profile that went.
        under_way.follow("nook", "shed");
        assert_eq!(under_way.selection_after("nook", listed(&["loft"])), "nook");
        assert!(!under_way.is_following());

        // Refused with the selection gone ahead to the new name: it
        // goes back once the old one is listed.
        under_way.rename_refused("attic", "loft", "attic");
        assert_eq!(
            under_way.selection_after("attic", listed(&["loft"])),
            "loft"
        );
        // Refused with the selection still waiting on the old name: it
        // waits no longer. Another profile's refusal ends no wait.
        under_way.follow("den", "study");
        under_way.rename_refused("den", "loft", "attic");
        assert!(under_way.is_following());
        under_way.rename_refused("den", "den", "study");
        assert!(!under_way.is_following());
        under_way.follow("den", "study");
        under_way.clear();
        assert!(!under_way.is_following());
    }
}
