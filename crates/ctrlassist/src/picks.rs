//! Picks that a client shows as made before the daemon publishes them.
//!
//! A pick is the profile's whole text, worked out from the profile as
//! the client shows it. Without this module, a view read before the
//! daemon published a pick would undo the pick on screen, and the next
//! pick would be built on the profile without it. The client therefore
//! [records](PendingPicks::record) each pick, and
//! [shows](PendingPicks::apply_to) the last one in place of what the
//! daemon keeps, until the daemon keeps the same.

use std::collections::BTreeMap;

use crate::Profile;

/// The picks made on one profile that the daemon hasn't all published.
#[derive(Debug)]
struct ProfilePicks {
    /// The profile's text as it was kept before these picks.
    was: String,
    /// The text each pick sent, oldest first. The last is the one shown.
    sent: Vec<String>,
}

/// The picks a client has made that the daemon hasn't all published, by
/// profile.
#[derive(Debug, Default)]
pub struct PendingPicks {
    /// The picks held for each profile whose picks the daemon hasn't all
    /// published yet, by the profile's name.
    held: BTreeMap<String, ProfilePicks>,
    /// The number of picks on each profile that the daemon hasn't
    /// answered yet. The daemon takes a profile's picks in turn, so once
    /// none is left it keeps the last.
    unanswered: BTreeMap<String, usize>,
}

impl PendingPicks {
    /// Records a pick on the profile `name` that leaves its text as
    /// `toml`, and that is being sent to the daemon now.
    ///
    /// `was` is the profile's text as the client showed it before the
    /// pick. It is kept only if this is the first pick held for the
    /// profile.
    pub fn record(&mut self, name: &str, was: &str, toml: &str) {
        self.held
            .entry(name.to_string())
            .or_insert_with(|| ProfilePicks {
                was: was.to_string(),
                sent: Vec::new(),
            })
            .sent
            .push(toml.to_string());
        *self.unanswered.entry(name.to_string()).or_default() += 1;
    }

    /// Records that the daemon has answered a pick on the profile
    /// `name`, whatever the answer was, so one fewer is still
    /// unanswered.
    pub fn mark_answered(&mut self, name: &str) {
        if let Some(left) = self.unanswered.get_mut(name) {
            *left = left.saturating_sub(1);
            if *left == 0 {
                self.unanswered.remove(name);
            }
        }
    }

    /// Discards the picks held for the profile `name`, after the daemon
    /// has refused one. The profile is shown as the daemon keeps it
    /// again.
    pub fn discard(&mut self, name: &str) {
        self.held.remove(name);
    }

    /// Replaces each of `profiles`, given as the daemon keeps them, with
    /// the last pick held for it, and discards the picks that no longer
    /// need to be held.
    ///
    /// The picks discarded are:
    ///
    /// - those the daemon has all published;
    /// - those of a profile that is gone;
    /// - those of a profile that was changed from elsewhere, whose
    ///   change stands.
    pub fn apply_to(&mut self, profiles: &mut [Profile]) {
        let unanswered = &self.unanswered;
        self.held.retain(|name, picks| {
            let Some(kept) = profiles.iter_mut().find(|kept| kept.name == *name) else {
                return false;
            };
            let Some((last, earlier)) = picks.sent.split_last() else {
                return false;
            };
            // If the profile is as the last pick left it, every pick
            // has arrived. The exception is a last pick that leaves the
            // text as it was before the picks, or as an earlier pick
            // left it, such as a pick that undoes another. Then every
            // pick has arrived only once all have been answered.
            let arrived = kept.toml == *last
                && (!unanswered.contains_key(name)
                    || (*last != picks.was && !earlier.contains(last)));
            // If the profile is as it was, or as an earlier pick left
            // it, the last pick is still to come. Any other text is a
            // change made elsewhere, which stands.
            if arrived || (kept.toml != picks.was && !picks.sent.contains(&kept.toml)) {
                return false;
            }
            kept.toml.clone_from(last);
            kept.unset = ctrlassist_protocol::profile::Profile::unchosen_pads(last);
            true
        });
    }

    /// Returns whether no picks are held for any profile.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.held.is_empty()
    }

    /// Returns whether the daemon has answered every pick.
    #[must_use]
    pub fn all_answered(&self) -> bool {
        self.unanswered.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WAS: &str = "mode = \"priority\"\n";
    const FIRST: &str = "mode = \"average\"\n";
    const SECOND: &str = "mode = \"average\"\nprimary = \"model:054c:0ce6\"\n";

    fn kept(toml: &str) -> Vec<Profile> {
        vec![Profile {
            name: "den".to_string(),
            toml: toml.to_string(),
            problem: None,
            unset: Vec::new(),
        }]
    }

    /// Returns the text `picks` shows for the profile the daemon keeps
    /// as `toml`.
    fn shown(picks: &mut PendingPicks, toml: &str) -> String {
        let mut profiles = kept(toml);
        picks.apply_to(&mut profiles);
        profiles.remove(0).toml
    }

    #[test]
    fn the_last_pick_is_shown_until_the_daemon_keeps_it() {
        let mut picks = PendingPicks::default();
        assert_eq!(shown(&mut picks, WAS), WAS);
        picks.record("den", WAS, FIRST);
        picks.record("den", FIRST, SECOND);
        // The last pick is shown in place of the profile as it was, and
        // as the first pick left it.
        assert_eq!(shown(&mut picks, WAS), SECOND);
        picks.mark_answered("den");
        assert_eq!(shown(&mut picks, FIRST), SECOND);
        // The pads still to be chosen are those of the text shown.
        let mut profiles = kept(FIRST);
        picks.apply_to(&mut profiles);
        assert_eq!(profiles[0].unset, ["assist"]);
        // Once the daemon keeps the text of the last pick, no pick is
        // held, whatever is read afterward.
        assert_eq!(shown(&mut picks, SECOND), SECOND);
        picks.mark_answered("den");
        assert!(picks.is_empty() && picks.all_answered());
        assert_eq!(shown(&mut picks, WAS), WAS);
    }

    #[test]
    fn a_pick_that_undoes_another_is_held_until_both_are_answered() {
        let mut picks = PendingPicks::default();
        picks.record("den", WAS, FIRST);
        picks.record("den", FIRST, WAS);
        // The text the last pick sent is also the text before the
        // picks, so reading it settles nothing while a pick is
        // unanswered.
        assert_eq!(shown(&mut picks, WAS), WAS);
        assert_eq!(shown(&mut picks, FIRST), WAS);
        picks.mark_answered("den");
        picks.mark_answered("den");
        assert_eq!(shown(&mut picks, WAS), WAS);
        assert!(picks.is_empty() && picks.all_answered());
    }

    #[test]
    fn a_hold_ends_with_a_refusal_a_change_from_elsewhere_or_the_profile() {
        let elsewhere = "mode = \"toggle\"\n";
        let mut picks = PendingPicks::default();
        picks.record("den", WAS, FIRST);
        picks.mark_answered("den");
        picks.discard("den");
        assert!(picks.is_empty() && picks.all_answered());
        assert_eq!(shown(&mut picks, WAS), WAS);

        picks.record("den", WAS, FIRST);
        assert_eq!(shown(&mut picks, elsewhere), elsewhere);
        assert_eq!(shown(&mut picks, WAS), WAS);
        picks.mark_answered("den");

        picks.record("den", WAS, FIRST);
        picks.apply_to(&mut []);
        picks.mark_answered("den");
        assert!(picks.is_empty() && picks.all_answered());
    }
}
