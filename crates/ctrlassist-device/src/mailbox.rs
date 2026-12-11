//! One slot holding the words last put, read whole without a lock: a
//! sequence lock over atomics. One thread puts and one or more read; the
//! one that puts never waits, takes no lock and makes no system call,
//! and one that reads tries again while a put is under way.

use std::sync::atomic::{AtomicU64, Ordering, fence};

/// How many times a reader spins on a put under way before it yields
/// between looks.
const SPINS: u32 = 8;

/// The slot: `WORDS` words and the count they were put under.
pub(crate) struct Mailbox<const WORDS: usize> {
    /// Odd while a put is under way; zero before the first.
    sequence: AtomicU64,
    words: [AtomicU64; WORDS],
}

impl<const WORDS: usize> Mailbox<WORDS> {
    pub(crate) fn new() -> Self {
        Self {
            sequence: AtomicU64::new(0),
            words: std::array::from_fn(|_| AtomicU64::new(0)),
        }
    }

    /// Puts `words` in place of what was there.
    pub(crate) fn put(&self, words: [u64; WORDS]) {
        let at = self.sequence.load(Ordering::Relaxed);
        self.sequence.store(at.wrapping_add(1), Ordering::Relaxed);
        // No word below can be seen before the sequence above is.
        fence(Ordering::Release);
        for (slot, word) in self.words.iter().zip(words) {
            slot.store(word, Ordering::Relaxed);
        }
        self.sequence.store(at.wrapping_add(2), Ordering::Release);
    }

    /// The sequence now: odd while a put is under way.
    pub(crate) fn sequence(&self) -> u64 {
        self.sequence.load(Ordering::Acquire)
    }

    /// The words last put, whole, and the sequence they were put under.
    ///
    /// A put takes a few dozen instructions, so a look that finds one
    /// under way spins a few times, then gives the processor up between
    /// looks: the one putting may have been put aside on this processor.
    pub(crate) fn get(&self) -> (u64, [u64; WORDS]) {
        let mut spins = 0u32;
        loop {
            let before = self.sequence.load(Ordering::Acquire);
            if before.is_multiple_of(2) {
                let mut words = [0u64; WORDS];
                for (word, slot) in words.iter_mut().zip(&self.words) {
                    *word = slot.load(Ordering::Relaxed);
                }
                // No word above can be seen after the sequence below is.
                fence(Ordering::Acquire);
                if self.sequence.load(Ordering::Relaxed) == before {
                    return (before, words);
                }
            }
            if spins < SPINS {
                spins += 1;
                std::hint::spin_loop();
            } else {
                std::thread::yield_now();
            }
        }
    }
}
