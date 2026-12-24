//! Lanes of work for a client that asks several things of the daemon at
//! once: what is asked on one lane, as of one profile, waits for what was
//! asked there before, and for nothing else, so that an answer that takes
//! long holds up nothing but what has to come after it. A stop is the
//! exception: it [cuts through](Lanes::preempt), since what is under way may
//! be the very thing that doesn't answer until it is stopped.

use std::collections::btree_map::Entry;
use std::collections::{BTreeMap, VecDeque};

/// What is under way on one lane, and what waits behind it.
#[derive(Debug)]
struct Lane<T> {
    /// How many are under way: one, and one more while a stop that cut
    /// through goes beside what it passed.
    under_way: usize,
    /// Whether a stop is among them, or was since the lane was last idle.
    cut: bool,
    /// What waits, each with whether it is a stop.
    waiting: VecDeque<(T, bool)>,
}

/// The lanes with something under way, each with what waits behind it.
/// The caller starts what [`take`](Self::enqueue), [`cut`](Self::preempt) and
/// [`finish`](Self::finish) hand back to be started, and says
/// [`finish`](Self::finish) for each as it ends.
#[derive(Debug)]
pub struct Lanes<K, T> {
    busy: BTreeMap<K, Lane<T>>,
}

impl<K, T> Default for Lanes<K, T> {
    fn default() -> Self {
        Self {
            busy: BTreeMap::new(),
        }
    }
}

impl<K: Ord, T> Lanes<K, T> {
    /// Takes `item` onto `lane`: handed back to be started now when
    /// nothing is under way there, and queued behind what is otherwise.
    pub fn enqueue(&mut self, lane: K, item: T) -> Option<T> {
        match self.busy.entry(lane) {
            Entry::Occupied(mut busy) => {
                busy.get_mut().waiting.push_back((item, false));
                None
            }
            Entry::Vacant(idle) => {
                idle.insert(Lane {
                    under_way: 1,
                    cut: false,
                    waiting: VecDeque::new(),
                });
                Some(item)
            }
        }
    }

    /// Takes the stop `item` onto `lane`, past what is there: handed
    /// back to be started now, beside what is under way, which may not
    /// answer until it is stopped. Of what waits, what `ends(it)` says
    /// the stop makes pointless is handed back first, to be settled
    /// without being done; the rest still waits, and for the stop too.
    /// A stop asked while another is under way, or after one cut through
    /// and before the lane was idle again, waits as anything does.
    pub fn preempt(&mut self, lane: K, item: T, ends: impl Fn(&T) -> bool) -> (Vec<T>, Option<T>) {
        match self.busy.entry(lane) {
            Entry::Occupied(mut busy) => {
                let busy = busy.get_mut();
                if busy.cut {
                    busy.waiting.push_back((item, true));
                    return (Vec::new(), None);
                }
                busy.cut = true;
                busy.under_way += 1;
                let mut ended = Vec::new();
                for (waited, stop) in std::mem::take(&mut busy.waiting) {
                    if ends(&waited) {
                        ended.push(waited);
                    } else {
                        busy.waiting.push_back((waited, stop));
                    }
                }
                (ended, Some(item))
            }
            Entry::Vacant(idle) => {
                idle.insert(Lane {
                    under_way: 1,
                    cut: true,
                    waiting: VecDeque::new(),
                });
                (Vec::new(), Some(item))
            }
        }
    }

    /// Whether a stop is under way on `lane`, or was since the lane was
    /// last idle: asked as something other than a stop ends there, it
    /// says a stop was sent past it.
    pub fn is_preempted(&self, lane: &K) -> bool {
        self.busy.get(lane).is_some_and(|busy| busy.cut)
    }

    /// One that was under way on `lane` is done: the next to start
    /// there, or none, a stop and what it passed being both awaited, and
    /// the lane being idle once nothing waits. Of what waits, one that
    /// `carried(it, next)` says the one after it carries whole is passed
    /// over, and handed back first, to be settled without being done.
    pub fn finish(&mut self, lane: &K, carried: impl Fn(&T, &T) -> bool) -> (Vec<T>, Option<T>) {
        let Some(busy) = self.busy.get_mut(lane) else {
            return (Vec::new(), None);
        };
        busy.under_way = busy.under_way.saturating_sub(1);
        if busy.under_way > 0 {
            return (Vec::new(), None);
        }
        busy.cut = false;
        let mut passed = Vec::new();
        while let Some((next, stop)) = busy.waiting.pop_front() {
            if busy
                .waiting
                .front()
                .is_some_and(|(after, _)| carried(&next, after))
            {
                passed.push(next);
                continue;
            }
            busy.under_way = 1;
            busy.cut = stop;
            return (passed, Some(next));
        }
        self.busy.remove(lane);
        (passed, None)
    }

    /// Whether nothing is under way or waiting on any lane.
    #[must_use]
    pub fn is_idle(&self) -> bool {
        self.busy.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Even numbers stand for changes, each carrying the one before it
    /// when that is a change too; odd ones for anything else.
    fn carried(a: &u32, b: &u32) -> bool {
        a.is_multiple_of(2) && b.is_multiple_of(2)
    }

    fn never(_: &u32, _: &u32) -> bool {
        false
    }

    #[test]
    fn a_lane_keeps_its_order_holds_no_other_and_passes_over_what_is_carried() {
        let mut lanes = Lanes::default();
        assert_eq!(lanes.enqueue("couch", 2), Some(2));
        assert_eq!(lanes.enqueue("couch", 4), None);
        assert_eq!(lanes.enqueue("couch", 6), None);
        assert_eq!(lanes.enqueue("couch", 7), None);
        assert_eq!(lanes.enqueue("couch", 8), None);
        // Another lane doesn't wait.
        assert_eq!(lanes.enqueue("desk", 10), Some(10));
        // 4 is carried by 6; the delete, 7, isn't passed over, nor is
        // the change after it, 8, carried by anything before.
        assert_eq!(lanes.finish(&"couch", carried), (vec![4], Some(6)));
        assert_eq!(lanes.finish(&"couch", carried), (vec![], Some(7)));
        assert_eq!(lanes.finish(&"couch", carried), (vec![], Some(8)));
        assert_eq!(lanes.finish(&"couch", carried), (vec![], None));
        assert!(!lanes.is_idle());
        assert_eq!(lanes.finish(&"desk", carried), (vec![], None));
        assert!(lanes.is_idle());
        assert_eq!(lanes.finish(&"desk", carried), (vec![], None));
        assert_eq!(lanes.enqueue("couch", 12), Some(12));
    }

    /// A stop, 0 here, starts beside what is under way; of what waits,
    /// the odd ones end with it and the rest waits for both.
    #[test]
    fn a_stop_cuts_through_and_what_waits_for_its_setup_ends() {
        let ends = |item: &u32| !item.is_multiple_of(2);
        let mut lanes = Lanes::default();
        assert_eq!(lanes.enqueue("couch", 1), Some(1));
        assert_eq!(lanes.enqueue("couch", 3), None);
        assert_eq!(lanes.enqueue("couch", 4), None);
        assert_eq!(lanes.enqueue("couch", 5), None);
        assert!(!lanes.is_preempted(&"couch"));
        assert_eq!(lanes.preempt("couch", 0, ends), (vec![3, 5], Some(0)));
        assert!(lanes.is_preempted(&"couch"));
        assert!(!lanes.is_preempted(&"desk"));
        // What is asked after the stop waits for it and for what it
        // passed, a second stop among it.
        assert_eq!(lanes.enqueue("couch", 7), None);
        assert_eq!(lanes.preempt("couch", 0, ends), (vec![], None));
        assert_eq!(lanes.finish(&"couch", never), (vec![], None));
        assert!(lanes.is_preempted(&"couch"), "until both are done");
        assert_eq!(lanes.finish(&"couch", never), (vec![], Some(4)));
        assert!(!lanes.is_preempted(&"couch"));
        assert_eq!(lanes.finish(&"couch", never), (vec![], Some(7)));
        assert_eq!(lanes.finish(&"couch", never), (vec![], Some(0)));
        assert_eq!(lanes.finish(&"couch", never), (vec![], None));
        assert!(lanes.is_idle());
    }

    /// A stop on an idle lane is under way as anything is, and each stop
    /// after it waits for the one before.
    #[test]
    fn a_stop_with_nothing_to_pass_starts_and_a_later_one_waits_for_it() {
        let ends = |_: &u32| true;
        let mut lanes = Lanes::default();
        assert_eq!(lanes.preempt("couch", 0, ends), (vec![], Some(0)));
        assert_eq!(lanes.preempt("couch", 0, ends), (vec![], None));
        assert_eq!(lanes.finish(&"couch", never), (vec![], Some(0)));
        assert!(lanes.is_preempted(&"couch"), "the second is a stop too");
        assert_eq!(lanes.preempt("couch", 0, ends), (vec![], None));
        assert_eq!(lanes.enqueue("couch", 1), None);
        assert_eq!(lanes.finish(&"couch", never), (vec![], Some(0)));
        assert_eq!(lanes.finish(&"couch", never), (vec![], Some(1)));
        assert!(!lanes.is_preempted(&"couch"));
        assert_eq!(lanes.finish(&"couch", never), (vec![], None));
        assert!(lanes.is_idle());
    }
}
