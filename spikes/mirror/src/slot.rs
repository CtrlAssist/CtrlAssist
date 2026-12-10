//! One slot holding the words last put, read whole without a lock: the
//! device crate's mailbox for a pad's output (`output.rs`), copied and
//! widened to a pad state. One thread puts and never waits; whoever
//! reads tries again while a put is under way.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering, fence};
use std::thread::Thread;

/// A pad state's 128 bytes as words, and one more for when it was put.
pub(crate) const WORDS: usize = 17;

pub(crate) struct Slot {
    /// Odd while a put is under way; zero before the first.
    sequence: AtomicU64,
    words: [AtomicU64; WORDS],
    /// Whether the taker sleeps until the next put.
    parked: AtomicBool,
}

impl Slot {
    pub(crate) fn new() -> Self {
        Self {
            sequence: AtomicU64::new(0),
            words: std::array::from_fn(|_| AtomicU64::new(0)),
            parked: AtomicBool::new(false),
        }
    }

    /// Puts `words` in place of what was there. No loop, no lock, no
    /// system call.
    pub(crate) fn put(&self, words: [u64; WORDS]) {
        let at = self.sequence.load(Ordering::Relaxed);
        self.sequence.store(at.wrapping_add(1), Ordering::Relaxed);
        fence(Ordering::Release);
        for (slot, word) in self.words.iter().zip(words) {
            slot.store(word, Ordering::Relaxed);
        }
        self.sequence.store(at.wrapping_add(2), Ordering::Release);
    }

    /// As [`put`](Self::put), then wakes `taker` if it sleeps: a system
    /// call only then.
    pub(crate) fn put_and_wake(&self, words: [u64; WORDS], taker: &Thread) {
        self.put(words);
        if self.parked.swap(false, Ordering::AcqRel) {
            taker.unpark();
        }
    }

    pub(crate) fn sequence(&self) -> u64 {
        self.sequence.load(Ordering::Acquire)
    }

    /// The words last put, whole, the sequence they were put under, and
    /// how many looks found a put under way.
    pub(crate) fn get(&self) -> (u64, [u64; WORDS], u32) {
        let mut again = 0u32;
        loop {
            let before = self.sequence.load(Ordering::Acquire);
            if before.is_multiple_of(2) {
                let mut words = [0u64; WORDS];
                for (word, slot) in words.iter_mut().zip(&self.words) {
                    *word = slot.load(Ordering::Relaxed);
                }
                fence(Ordering::Acquire);
                if self.sequence.load(Ordering::Relaxed) == before {
                    return (before, words, again);
                }
            }
            again += 1;
            std::hint::spin_loop();
        }
    }

    /// Sleeps until a put after `seen`, or until `stop` is set and the
    /// thread woken. Called by the one taker.
    pub(crate) fn wait_past(&self, seen: u64, stop: &AtomicBool) {
        while self.sequence() == seen && !stop.load(Ordering::Acquire) {
            self.parked.store(true, Ordering::Release);
            if self.sequence() != seen || stop.load(Ordering::Acquire) {
                self.parked.store(false, Ordering::Release);
                return;
            }
            std::thread::park();
        }
    }
}
