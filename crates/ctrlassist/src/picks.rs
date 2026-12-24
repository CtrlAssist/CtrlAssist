//! PendingPicks a client shows as made before the daemon publishes them. A pick
//! is the profile's whole text, worked out from the profile as the
//! client shows it; a view read before the daemon published the pick
//! would undo it, and the next pick would be built on the profile
//! without it. So the client [holds](PendingPicks::record) each pick and
//! [shows](PendingPicks::apply_to) the last over what the daemon keeps, until the
//! daemon keeps the same.

use std::collections::BTreeMap;

use crate::Profile;

/// The picks made at one profile that the daemon hasn't all published.
#[derive(Debug)]
struct ProfilePicks {
    /// The profile's text as it was kept before them.
    was: String,
    /// The text each of them sent, oldest first: the last is the one
    /// shown.
    sent: Vec<String>,
}

/// The picks a client has made and the daemon hasn't all published, by
/// profile.
#[derive(Debug, Default)]
pub struct PendingPicks {
    /// The profiles picked at whose picks the daemon hasn't all
    /// published yet.
    held: BTreeMap<String, ProfilePicks>,
    /// How many picks at each profile the daemon hasn't answered yet. It
    /// takes a profile's in turn, so with none left it keeps the last.
    unanswered: BTreeMap<String, usize>,
}

impl PendingPicks {
    /// Holds a pick at the profile `name` that leaves it as `toml`,
    /// which is asked of the daemon now. `was` is the profile's text as
    /// the client showed it before the pick, kept where this is the
    /// first pick held there.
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

    /// Takes the daemon's answer to a pick at the profile `name`,
    /// whatever it was: one fewer of them is still to be answered.
    pub fn mark_answered(&mut self, name: &str) {
        if let Some(left) = self.unanswered.get_mut(name) {
            *left = left.saturating_sub(1);
            if *left == 0 {
                self.unanswered.remove(name);
            }
        }
    }

    /// Lets go of what is held of the profile `name`, the daemon having
    /// refused a pick there: it is shown as the daemon keeps it again.
    pub fn discard(&mut self, name: &str) {
        self.held.remove(name);
    }

    /// Shows the last pick held of each of `profiles`, as the daemon
    /// keeps them, in place of what it keeps, and lets go of the picks
    /// that needn't be held any longer: those the daemon has all
    /// published, those of a profile that is gone, and those of a
    /// profile changed from elsewhere, whose change stands.
    pub fn apply_to(&mut self, profiles: &mut [Profile]) {
        let unanswered = &self.unanswered;
        self.held.retain(|name, picks| {
            let Some(kept) = profiles.iter_mut().find(|kept| kept.name == *name) else {
                return false;
            };
            let Some((last, earlier)) = picks.sent.split_last() else {
                return false;
            };
            // As the last pick left it, all has arrived, unless that is
            // also how it was or how an earlier pick left it, as after a
            // pick that undoes another: then all has arrived only once
            // every pick has been answered.
            let arrived = kept.toml == *last
                && (!unanswered.contains_key(name)
                    || (*last != picks.was && !earlier.contains(last)));
            // As it was, or as an earlier pick left it, the last is
            // still to come. Anything else is someone else's change,
            // which stands.
            if arrived || (kept.toml != picks.was && !picks.sent.contains(&kept.toml)) {
                return false;
            }
            kept.toml.clone_from(last);
            kept.unset = ctrlassist_protocol::profile::Profile::unchosen_pads(last);
            true
        });
    }

    /// Whether nothing is held of any profile.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.held.is_empty()
    }

    /// Whether the daemon has answered every pick.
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

    /// What `picks` shows of the profile the daemon keeps as `toml`.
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
        // Over the profile as it was, and as the first pick left it.
        assert_eq!(shown(&mut picks, WAS), SECOND);
        picks.mark_answered("den");
        assert_eq!(shown(&mut picks, FIRST), SECOND);
        // The pads still to choose are the shown text's.
        let mut profiles = kept(FIRST);
        picks.apply_to(&mut profiles);
        assert_eq!(profiles[0].unset, ["assist"]);
        // Kept as the last left it, nothing is held, whatever is seen
        // after.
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
        // The text the last pick sent is also how it was: seeing it
        // settles nothing while a pick is unanswered.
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
