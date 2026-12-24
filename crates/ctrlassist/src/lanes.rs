//! Lanes of work, for a client that makes several requests of the daemon
//! at once.
//!
//! A request waits for the earlier requests on its own lane, such as
//! those for the same profile, and for nothing else. A request that
//! takes long to answer therefore delays only what has to come after it.
//!
//! A stop is the exception. It [goes ahead](Lanes::preempt) of what is
//! on its lane, because the request under way may be one that doesn't
//! answer until it is stopped.

use std::collections::btree_map::Entry;
use std::collections::{BTreeMap, VecDeque};

/// The items under way on one lane, and those waiting behind them.
#[derive(Debug)]
struct Lane<T> {
    /// The number of items under way. This is one, or two while a stop
    /// that went ahead runs beside the item it passed.
    under_way: usize,
    /// Whether a stop is among the items under way, or has been since
    /// nothing was last under way on the lane.
    preempted: bool,
    /// The waiting items, each with whether it is a stop.
    waiting: VecDeque<(T, bool)>,
}

/// The lanes that have something under way, each with the items waiting
/// behind it.
///
/// The caller starts each item that [`enqueue`](Self::enqueue),
/// [`preempt`](Self::preempt) and [`finish`](Self::finish) return to be
/// started, and calls [`finish`](Self::finish) as each one ends.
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
    /// Adds `item` to `lane`. Returns it, to be started now, if nothing
    /// is under way there; otherwise queues it behind what is.
    pub fn enqueue(&mut self, lane: K, item: T) -> Option<T> {
        match self.busy.entry(lane) {
            Entry::Occupied(mut busy) => {
                busy.get_mut().waiting.push_back((item, false));
                None
            }
            Entry::Vacant(idle) => {
                idle.insert(Lane {
                    under_way: 1,
                    preempted: false,
                    waiting: VecDeque::new(),
                });
                Some(item)
            }
        }
    }

    /// Adds the stop `item` to `lane`, ahead of what is there. Returns
    /// the waiting items the stop makes pointless, and the stop itself
    /// if it is to be started now.
    ///
    /// The stop starts beside the item under way, which may not answer
    /// until it is stopped. The waiting items for which `ends(item)` is
    /// true are removed from the lane and returned, for the caller to
    /// settle first, without doing them. The other items keep waiting,
    /// now for the stop as well.
    ///
    /// If another stop is under way, or one has gone ahead since
    /// nothing was last under way on the lane, this stop is queued like
    /// any other item.
    pub fn preempt(&mut self, lane: K, item: T, ends: impl Fn(&T) -> bool) -> (Vec<T>, Option<T>) {
        match self.busy.entry(lane) {
            Entry::Occupied(mut busy) => {
                let busy = busy.get_mut();
                if busy.preempted {
                    busy.waiting.push_back((item, true));
                    return (Vec::new(), None);
                }
                busy.preempted = true;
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
                    preempted: true,
                    waiting: VecDeque::new(),
                });
                (Vec::new(), Some(item))
            }
        }
    }

    /// Returns whether a stop is under way on `lane`, or has been since
    /// nothing was last under way there. When asked as an item other than a stop
    /// ends, this tells whether a stop was sent ahead of it.
    pub fn is_preempted(&self, lane: &K) -> bool {
        self.busy.get(lane).is_some_and(|busy| busy.preempted)
    }

    /// Records that one item under way on `lane` has ended. Returns the
    /// waiting items that were passed over, and the next item to start,
    /// if there is one.
    ///
    /// There is no next item while another is still under way, because a
    /// stop and the item it passed must both end first. The lane is idle
    /// once nothing is waiting either.
    ///
    /// A waiting item is passed over if `carried(item, next)` says that
    /// the item after it carries the whole of it. The items passed over
    /// are for the caller to settle first, without doing them.
    pub fn finish(&mut self, lane: &K, carried: impl Fn(&T, &T) -> bool) -> (Vec<T>, Option<T>) {
        let Some(busy) = self.busy.get_mut(lane) else {
            return (Vec::new(), None);
        };
        busy.under_way = busy.under_way.saturating_sub(1);
        if busy.under_way > 0 {
            return (Vec::new(), None);
        }
        busy.preempted = false;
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
            busy.preempted = stop;
            return (passed, Some(next));
        }
        self.busy.remove(lane);
        (passed, None)
    }

    /// Returns whether nothing is under way or waiting on any lane.
    #[must_use]
    pub fn is_idle(&self) -> bool {
        self.busy.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Returns whether `b` carries `a`. Even numbers stand for changes,
    /// each of which carries the one before it if that is a change too.
    /// Odd numbers stand for anything else.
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
        // 4 is passed over because 6, the change after it, carries it.
        // 6 isn't, because what follows it is 7, the delete, which
        // carries nothing. 7 and 8 then run in turn.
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

    /// Checks that a stop, 0 here, starts beside the item under way. Of
    /// the waiting items, the odd ones end with the stop, and the rest
    /// wait for both the stop and the item it passed.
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
        // What is added after the stop, a second stop included, waits
        // for the stop and for the item it passed.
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

    /// Checks that a stop on an idle lane is under way like any other
    /// item, and that each later stop waits for the one before it.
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
