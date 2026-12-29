//! Writing to a pad off the input thread.
//!
//! What a pad is sent can wait on something the input thread must never
//! wait on. A write to a USB pad's raw node is a synchronous transfer:
//! the kernel sends it at the pad's next interval and waits, up to five
//! seconds for a pad that stalls, whatever the descriptor's flags. An
//! update of a pad's kernel effect, for a pad another program makes
//! through uinput, waits until that program answers, up to 30 seconds;
//! and every write and request on a pad's event node waits while anyone
//! else's request holds that node, as such an update does. So each pad
//! that is sent anything has a thread of its own that sends it: whole
//! output reports to its raw node, or its rumble level to its one kernel
//! effect. The input thread only leaves what the pad should be sent in
//! a one-slot mailbox and wakes the writer: neither waits for the other,
//! and nothing is allocated. What the input thread passes is everything
//! the games have set, not a change, so a newer one takes the place of
//! one not yet written and loses nothing; what a report asks once is
//! gathered beside it until it is written. Every report written carries
//! the latest rumble level, so a level and the games' settings that
//! change together are written once, together.
//!
//! A Steam Controller's writer also writes when nothing has changed, as
//! the pad's protocol asks: lizard mode off, with its motion sensors on,
//! once as it starts ([`steam::take_over`]), and its rumble again every
//! [`steam::RUMBLE_AGAIN`] while it is not at rest. It sleeps until the
//! rumble is next due, or something changes; the input thread knows
//! nothing of either.

use std::collections::VecDeque;
use std::fs::File;
use std::io::{self, Write};
use std::os::fd::{AsFd, OwnedFd};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU8, AtomicU32, Ordering};
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::thread::{JoinHandle, Thread};
use std::time::Instant;

use ctrlassist_core::Level;
use evdev::{FFEffect, FFEffectData, FFEffectKind, FFReplay, FFTrigger};

use crate::dualsense::{Composer, GAME_SIZE, Kind, Once};
use crate::mailbox::Mailbox;
use crate::queue::{self, Receiver, Sender};
use crate::sound::{Block, Felt, HapticsSource, Sound, Way};
use crate::steam::Haptic;
use crate::{hidraw, steam};

/// The mailbox's size in words: a game's report, then one for the level
/// and the count of game reports.
const WORDS: usize = GAME_SIZE / 8 + 1;

/// What a pad should be sent.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Wanted {
    /// The games' settings last passed to it, with nothing asked once.
    game: [u8; GAME_SIZE],
    /// How many game reports have been passed, counting round: the last
    /// is yet to be written if its count isn't the one last written.
    games: u32,
    /// The level its motors should be at.
    level: Level,
}

impl Wanted {
    fn to_words(self) -> [u64; WORDS] {
        let mut words = [0u64; WORDS];
        for (word, bytes) in words.iter_mut().zip(self.game.as_chunks::<8>().0) {
            *word = u64::from_le_bytes(*bytes);
        }
        if let Some(last) = words.last_mut() {
            *last = u64::from(self.level.strong)
                | (u64::from(self.level.weak) << 16)
                | (u64::from(self.games) << 32);
        }
        words
    }

    fn from_words(words: [u64; WORDS]) -> Self {
        let mut game = [0u8; GAME_SIZE];
        for (bytes, word) in game.as_chunks_mut::<8>().0.iter_mut().zip(words) {
            *bytes = word.to_le_bytes();
        }
        let last = words.last().copied().unwrap_or(0);
        Self {
            game,
            games: (last >> 32) as u32,
            level: Level {
                strong: last as u16,
                weak: (last >> 16) as u16,
            },
        }
    }
}

/// What the input thread's side and the writer share.
struct Shared {
    mailbox: Mailbox<WORDS>,
    /// Set once the input thread's side is dropped: the writer writes
    /// what is left and ends.
    stop: AtomicBool,
    /// The error number of a write the pad refused, until it is said.
    refused: AtomicI32,
    /// Set once the writer has panicked: it writes nothing more, and
    /// every later thing the pad is told fails.
    broken: AtomicBool,
    /// What was asked once and not yet taken, as [`Once`]'s bits: added
    /// after the settings it came with are put, and taken by the writer
    /// between two looks at the mailbox (see [`write_out`]).
    once: AtomicU32,
    /// The lights flashed over the games', to tell the pad by: 0 while
    /// none are, [`FLASH_ON`] or [`FLASH_OFF`].
    flash: AtomicU8,
    /// Something handed over to go after the pad's last write: dropped
    /// by the writer as it ends, and never by whoever let the pad go.
    after: Mutex<Option<Box<dyn Send>>>,
    /// Said once the writer has left the pad at rest.
    rested: Arc<Done>,
}

const FLASH_ON: u8 = 1;
const FLASH_OFF: u8 = 2;

/// Whether a writer has left its pad at rest, and a way to wait for it.
#[derive(Debug, Default)]
struct Done {
    rested: Mutex<bool>,
    said: Condvar,
}

/// Says the writer has left the pad at rest as it is dropped: after the
/// rest is written, or as a panic unwinds past it, so that nobody waits
/// for a writer that has gone.
struct Finish(Arc<Done>);

impl Drop for Finish {
    fn drop(&mut self) {
        *self.0.rested.lock().unwrap_or_else(PoisonError::into_inner) = true;
        self.0.said.notify_all();
    }
}

/// What a pad's writer writes, and so what [`Rested::wait`] waits for.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[non_exhaustive]
pub enum Writes {
    /// Nothing: the pad is sent nothing, or its writer couldn't be
    /// started. There is nothing to wait for.
    Nothing,
    /// Whole output reports to the pad's raw node: a DualSense or a
    /// DualShock 4 given its raw node. Its last report turns off what a
    /// game set beyond rumble, a DualSense's trigger effects among them,
    /// which a re-bind of the pad's driver doesn't: so this is the write
    /// that someone about to have the driver re-bound waits for. On USB,
    /// that write done is the pad at rest; over Bluetooth, only the rest
    /// on its way (see [`Rested`]).
    ///
    /// A Steam Controller given its raw node too: its rumble reports, the
    /// last of them stopping its motors. Its raw node closed is what has
    /// the kernel's driver give the pad its input devices back.
    Reports,
    /// Levels to the pad's one kernel effect. Its last act erases the
    /// effect, which the kernel stops first.
    Effect,
}

/// Says when the writer of a pad that has been let go has left the pad
/// at rest, and waits for it. Got from [`Pad::rested`](crate::Pad::rested)
/// or [`Pad::let_go`](crate::Pad::let_go).
///
/// What waiting covers is by what the writer [writes](Self::writes):
///
/// - For [`Writes::Reports`], the writer has written what was left and
///   then the report that leaves the pad at rest, each written or refused
///   as by a pad that has gone, and has closed the raw node: nothing is
///   written to the pad after. Written means what the kernel's write
///   means on the pad's transport. On USB the write waits until the pad
///   has taken the report, up to the kernel's five seconds for a pad
///   that stalls, so the pad is at rest. Over Bluetooth it doesn't wait:
///   through the kernel's own Bluetooth HID the report is queued for the
///   session's thread to send, and through BlueZ's uhid it is handed to
///   BlueZ, so the pad is at rest once that is sent. A re-bind of the
///   driver straight after may drop what the kernel has queued, which is
///   suspected and not yet seen (the project's concern,
///   `docs/concerns/rest-over-bluetooth.md`).
/// - For [`Writes::Effect`], the writer has sent the level left and
///   erased the effect. For a pad another program makes through uinput,
///   which has stopped answering, the update under way and the erase can
///   take 30 seconds each. Not covered: the pad's grab let go and its
///   event node closed, which come after on the same thread and can take
///   30 seconds more.
/// - For [`Writes::Nothing`], it is done at once.
///
/// The writer starts on what is left once the pad is dropped, so a wait
/// for a pad that is never dropped never ends. Waiting is a choice:
/// dropping this changes nothing, and never waits. It is bounded by
/// nothing but what the writer is doing, as above; a writer that panics
/// is done once it has tried the rest.
#[derive(Clone, Debug)]
pub struct Rested {
    done: Option<Arc<Done>>,
    writes: Writes,
}

impl Rested {
    /// For a pad with no writer: done already.
    pub(crate) fn already() -> Self {
        Self {
            done: None,
            writes: Writes::Nothing,
        }
    }

    /// What the writer writes, which says what [`wait`](Self::wait)
    /// waits for.
    #[must_use]
    pub fn writes(&self) -> Writes {
        self.writes
    }

    /// Whether the writer has left the pad at rest.
    #[must_use]
    pub fn is_done(&self) -> bool {
        self.done
            .as_ref()
            .is_none_or(|done| *done.rested.lock().unwrap_or_else(PoisonError::into_inner))
    }

    /// Waits until the writer has left the pad at rest. Blocks the
    /// calling thread, for as long as the writer takes; see [`Rested`].
    pub fn wait(&self) {
        let Some(done) = &self.done else {
            return;
        };
        let mut rested = done.rested.lock().unwrap_or_else(PoisonError::into_inner);
        while !*rested {
            rested = done
                .said
                .wait(rested)
                .unwrap_or_else(PoisonError::into_inner);
        }
    }
}

/// Where a writer writes: what it does with what the pad should be sent,
/// and how it leaves the pad.
pub(crate) trait Target: Send + 'static {
    /// Sends the pad `level`, with the games' settings where they changed
    /// since they were last sent, and what is asked `once`.
    fn send(&mut self, game: Option<&[u8; GAME_SIZE]>, level: Level, once: Once) -> io::Result<()>;

    /// When the pad next wants a write that nothing tells it, as its own
    /// protocol asks: none while it wants nothing until it is told.
    fn due(&self) -> Option<Instant> {
        None
    }

    /// Writes what is due by `now`. A write the pad refuses is its own
    /// business: it is tried again when next due, if the pad is still
    /// there, and the input thread is told nothing of it.
    fn keep_up(&mut self, _now: Instant) {}

    /// Writes what has come for the pad by a way of its own, beside
    /// what the mailbox holds: each time the writer looks. Nothing, for
    /// a pad with no such way. Says whether it took any, after which the
    /// writer looks at everything again before it sleeps: what woke it
    /// meanwhile may have been spent on the way.
    fn drain(&mut self) -> bool {
        false
    }

    /// Shows the pad's lights all on or all off, over what the games set,
    /// for as long as it is told so; told none, gives the lights back.
    /// Nothing, for a pad whose lights aren't written here.
    fn flash(&mut self, _on: Option<bool>) -> io::Result<()> {
        Ok(())
    }

    /// Leaves the pad as no game had it. The writer's last act on it.
    fn rest(self);
}

/// A PlayStation pad's raw HID node: the pad is sent whole output
/// reports. Left with its motors stopped, a DualSense's trigger effects
/// off, and the lights its kernel driver keeps (see
/// [`Kind::driver_lights`]).
struct RawNode<W> {
    out: W,
    kind: Kind,
    composer: Composer,
    /// The HID device the node is of, whose LED devices say what its
    /// driver shows: read as the writer ends.
    device: Option<PathBuf>,
    /// What a DualSense on Bluetooth is to play, from whoever has its
    /// sound, and the count of the reports that carry it: none for a pad
    /// nothing feeds.
    blocks: Option<Receiver<Block>>,
    sound: Sound,
    /// What a game wrote a virtual DualSense on Bluetooth in front of the
    /// pad for its actuators, from the input thread, and where it comes
    /// from as against the sound, which the profile says: none for a pad
    /// nothing feeds.
    game: Option<(Receiver<Felt>, Arc<AtomicU8>)>,
    /// The game's blocks that wait for the sound's that come next, each to
    /// go into one of them, the oldest first.
    waiting: VecDeque<Felt>,
    /// How many of the game's blocks have come since the last of the
    /// sound's: while fewer than [`SOUND_WAITING`] have, the sound's are
    /// coming, and the game's wait for them. It starts at that many, before
    /// any of the sound's has come.
    unanswered: usize,
    /// How many more of the sound's blocks count the game as writing.
    game_writing: u8,
    /// The way out of the pad it was last set to: none before any sound.
    way: Option<Way>,
    /// The level its motors were last sent.
    level: Level,
    /// Whether the node has said the pad has gone (`ENODEV`), after which
    /// no sound is written there.
    gone: bool,
}

/// How many reports' worth of sound wait between whoever has it and a
/// pad's writer: some 40 ms. A writer held up longer, by a pad slow to
/// take a write, loses what comes meanwhile, and the pad never falls
/// further behind its game than this.
const SOUND_WAITING: usize = 4;

/// How many of the sound's blocks after one of the game's the game counts
/// as writing, for the sound to be kept off the actuators where the profile
/// has the game's first: the two come at much the same pace, so two leaves
/// room for one that comes a little late.
const GAME_WRITING: u8 = 2;

impl<W: Write + Send + 'static> RawNode<W> {
    fn new(out: W, kind: Kind, device: Option<PathBuf>) -> Self {
        Self {
            out,
            kind,
            composer: Composer::new(kind),
            device,
            blocks: None,
            sound: Sound::default(),
            game: None,
            waiting: VecDeque::new(),
            unanswered: SOUND_WAITING,
            game_writing: 0,
            way: None,
            level: Level::default(),
            gone: false,
        }
    }

    /// The same node, sent the sound that comes by `blocks`.
    fn with_sound(mut self, blocks: Receiver<Block>) -> Self {
        self.blocks = Some(blocks);
        self
    }

    /// The same node, sent what a game writes for its actuators by `game`,
    /// the profile's choice of where they come from by `source`.
    fn with_game(mut self, game: Receiver<Felt>, source: Arc<AtomicU8>) -> Self {
        self.game = Some((game, source));
        self
    }

    /// Writes one block, unless it has nothing to feel or hear, and notes
    /// a pad that has gone.
    fn write_block(&mut self, block: &Block) {
        if self.gone || (block.heard.is_none() && block.felt.iter().all(|sample| *sample == 0)) {
            return;
        }
        self.gone = self.play(block).is_err_and(|error| {
            error.raw_os_error() == Some(rustix::io::Errno::NODEV.raw_os_error())
        });
    }

    /// Writes one block of sound, the pad set to the way it is to be heard
    /// by first where it was at the other.
    fn play(&mut self, block: &Block) -> io::Result<()> {
        let Some((way, heard)) = &block.heard else {
            return self.out.write_all(&self.sound.felt(&block.felt));
        };
        if self.way != Some(*way) {
            let (report, length) = self.composer.route(*way, self.level);
            self.out
                .write_all(report.get(..length).unwrap_or(&report))?;
            self.way = Some(*way);
        }
        self.out
            .write_all(&self.sound.heard(&block.felt, *way, heard))
    }
}

impl<W: Write + Send + 'static> Target for RawNode<W> {
    fn send(&mut self, game: Option<&[u8; GAME_SIZE]>, level: Level, once: Once) -> io::Result<()> {
        self.level = level;
        let (report, length) = self.composer.compose(game, level, once);
        self.out.write_all(report.get(..length).unwrap_or(&report))
    }

    /// Sound is written as it comes, in reports of its own beside the
    /// ones the mailbox has written. One the pad refuses is past by the
    /// time another could be, so it isn't tried again.
    ///
    /// It comes from two places, each at its own pace: what a game writes
    /// the virtual pad in front for the actuators, and the sound of the
    /// virtual pad's sink. One report is written for each block of
    /// whichever comes, never one of each, which would be twice what the
    /// pad takes. While the sound's are coming, a block of the game's
    /// waits for the next of them and goes into it, as the profile's
    /// choice of where the actuators' haptics come from says. The two come
    /// at much the same pace but not in turn, the sound's often several at
    /// once as the sound server sends them, so as many as
    /// [`SOUND_WAITING`] of the game's may come between two of the sound's
    /// and wait; no more than that wait at once, the oldest let go. One
    /// more with none of the sound's between is the sound stopped: those
    /// that waited are written as they are, in order, and so is each of
    /// the game's that comes until the sound's come again, as before any
    /// has. Nothing waits on a clock.
    fn drain(&mut self) -> bool {
        let mut took = false;
        let source = self
            .game
            .as_ref()
            .map_or(HapticsSource::Sound, |(_, source)| {
                HapticsSource::of_number(source.load(Ordering::Relaxed))
            });
        while let Some(felt) = self.game.as_ref().and_then(|(game, _)| game.try_recv()) {
            took = true;
            if source == HapticsSource::Sound {
                continue;
            }
            self.game_writing = GAME_WRITING;
            if self.unanswered < SOUND_WAITING {
                self.unanswered += 1;
                if self.waiting.len() >= SOUND_WAITING {
                    self.waiting.pop_front();
                }
                self.waiting.push_back(felt);
            } else {
                while let Some(waited) = self.waiting.pop_front() {
                    self.write_block(&Block {
                        felt: waited,
                        heard: None,
                    });
                }
                self.write_block(&Block { felt, heard: None });
            }
        }
        while let Some(block) = self.blocks.as_ref().and_then(Receiver::try_recv) {
            took = true;
            let game = self.waiting.pop_front();
            let felt = source.felt(&block.felt, game.as_ref(), self.game_writing > 0);
            self.game_writing = self.game_writing.saturating_sub(1);
            self.unanswered = 0;
            self.write_block(&Block {
                felt,
                heard: block.heard,
            });
        }
        took
    }

    /// The lights given back are the games', and the driver's where no
    /// game has set them: the driver's are read only then.
    fn flash(&mut self, on: Option<bool>) -> io::Result<()> {
        self.composer.flash(on);
        let (report, length) = if on.is_some() {
            self.composer.compose(None, self.level, Once::default())
        } else {
            let mut lights = self.composer.games_lights();
            let whole = match self.kind {
                Kind::DualSense { .. } => lights.color.is_some() && lights.players.is_some(),
                Kind::DualShock4 { .. } => lights.color.is_some(),
            };
            if !whole {
                let driver = self.kind.driver_lights(self.device.as_deref());
                lights.color = lights.color.or(driver.color);
                lights.players = lights.players.or(driver.players);
            }
            self.composer.show(lights, self.level)
        };
        self.out.write_all(report.get(..length).unwrap_or(&report))
    }

    fn rest(mut self) {
        let lights = self.kind.driver_lights(self.device.as_deref());
        let (rest, length) = self.composer.rest(lights);
        let _ = self.out.write_all(rest.get(..length).unwrap_or(&rest));
    }
}

/// What a Steam Controller's raw node is written: output reports, and
/// feature reports, which are requests on the node.
pub(crate) trait SteamOut: Send + 'static {
    /// Writes an output report, its number first.
    fn output(&mut self, report: &[u8]) -> io::Result<()>;
    /// Sets a feature report, its number first.
    fn feature(&mut self, report: &[u8]) -> io::Result<()>;
    /// The time, read as a write has returned: what the next write of
    /// its kind is counted from.
    fn ended(&self) -> Instant {
        Instant::now()
    }
}

impl SteamOut for File {
    fn output(&mut self, report: &[u8]) -> io::Result<()> {
        self.write_all(report)
    }

    fn feature(&mut self, report: &[u8]) -> io::Result<()> {
        hidraw::set_feature(self.as_fd(), report)
    }
}

/// A Steam Controller's raw node: the pad is sent its rumble level as
/// output report `0x80`, and nothing a game sets beyond rumble.
///
/// The pad's protocol asks two things of whoever holds the node (see
/// `steam.rs`). Its rumble again every [`steam::RUMBLE_AGAIN`] while it
/// isn't at rest, since the pad stops by itself shortly after the last:
/// an interval that is the pad's own and not CtrlAssist's, counted from
/// when the last rumble report returned. And lizard mode off, which is
/// asked once, as the writer starts, the kernel's way
/// ([`steam::take_over`]): the pad's keys and pointer cleared, lizard
/// mode and the pad's watchdog off, and its motion sensors on. With the
/// watchdog off there is nothing to say again, so no interval is kept
/// for it, and the requests, each of which waits on the pad holding a
/// lock every raw node on the machine needs (`minors_rwsem`, taken
/// across `hidraw_ioctl`), are made as the pad is taken and not while it
/// is played.
///
/// A request the pad refuses is not tried again by a clock. The kernel's
/// driver tries a feature report again on `EPIPE`, up to 50 times 20 ms
/// apart, because "the wireless controller fails with EPIPE"
/// (`steam_send_report_id`, `hid-steam.c:549-562`); here the requests
/// are made again, from the first, with the next level the pad is sent.
/// Whether a pad behind a Puck or over Bluetooth refuses so only a real
/// one can show.
///
/// Nothing is written to put lizard mode back as the pad is let go: the
/// raw node closed, as it is however the daemon ends, has the kernel's
/// driver set the pad up as it was, its watchdog with it
/// (`steam_work_connect_cb`, `hid-steam.c:1460-1484`).
///
/// Rumble is the plain level every pad is sent. The pad's richer haptics
/// ([`Haptic`]: a pulse on either trackpad, a tone, a built-in effect,
/// sound for its actuators) come by a way of their own, from a virtual
/// Steam Controller alone: a game's force feedback, the router's levels
/// and a virtual DualSense's output report have nothing to carry them.
/// They are events, each written once, whole, as it came
/// ([`drain`](Target::drain)).
struct SteamNode<O> {
    out: O,
    /// The level the motors were last sent.
    level: Level,
    /// When the rumble is due again: none while the motors are at rest.
    rumble_due: Option<Instant>,
    /// Whether the pad has been taken out of lizard mode.
    taken: Taken,
    /// Whether the node has said the pad has gone (`ENODEV`): nothing
    /// written there will reach it again, so nothing is due.
    gone: bool,
    /// The haptic reports the pad is to be sent, from the input thread:
    /// none for a node nothing sends any.
    haptics: Option<Receiver<Haptic>>,
}

/// How many haptic reports wait between the input thread and a pad's
/// writer, and how many of those the writer keeps to write when it finds
/// more waiting than that: the newest, in their order. A hand should
/// feel what was last asked, so a writer that was held up, by a pad slow
/// to take a write, lets the oldest go. Past the first number the input
/// thread, which never waits, has nowhere to put one more, and that one
/// is lost instead.
const HAPTICS_WAITING: usize = 64;
const HAPTICS_WRITTEN: usize = 16;

/// How far a Steam Controller's node is with [`steam::take_over`].
#[derive(Clone, Copy, PartialEq, Debug)]
enum Taken {
    /// Due, as the writer starts.
    Due(Instant),
    /// Asked and refused: asked again with the next level the pad is sent.
    Refused,
    /// Asked, and the pad took it.
    Done,
}

impl<O: SteamOut> SteamNode<O> {
    /// The node of a pad starting to be held at `now`: lizard mode off is
    /// due at once.
    fn new(out: O, now: Instant) -> Self {
        Self {
            out,
            level: Level::default(),
            rumble_due: None,
            taken: Taken::Due(now),
            gone: false,
            haptics: None,
        }
    }

    /// The same node, sent the haptic reports that come by `haptics`.
    fn with_haptics(mut self, haptics: Receiver<Haptic>) -> Self {
        self.haptics = Some(haptics);
        self
    }

    /// Notes what a write said of the pad.
    fn heard(&mut self, result: &io::Result<()>) {
        if let Err(error) = result
            && error.raw_os_error() == Some(rustix::io::Errno::NODEV.raw_os_error())
        {
            self.gone = true;
        }
    }

    /// Takes the pad out of lizard mode: each request of
    /// [`steam::take_over`] in turn, stopping at one the pad refuses.
    fn take_over(&mut self) {
        self.taken = Taken::Done;
        for request in steam::take_over() {
            let result = self.out.feature(&request);
            self.heard(&result);
            if result.is_err() {
                self.taken = Taken::Refused;
                return;
            }
        }
    }

    /// Sends the motors `level` at `now`, if it isn't what they were last
    /// sent. A pad that refused to be taken out of lizard mode is asked
    /// again first.
    fn rumble_at(&mut self, level: Level, now: Instant) -> io::Result<()> {
        if level == self.level {
            return Ok(());
        }
        if self.taken == Taken::Refused && !self.gone {
            self.take_over();
        }
        self.level = level;
        self.write_rumble(now)
    }

    /// Writes the level the motors are at, and has it due again while it
    /// isn't at rest. A write refused is tried again when due, as a level
    /// at rest needs no write again: the pad stops by itself.
    fn write_rumble(&mut self, now: Instant) -> io::Result<()> {
        let result = self.out.output(&steam::rumble(self.level));
        self.heard(&result);
        // From when the write returned, so that one the pad was slow to
        // take is followed by a whole interval and not by another at once.
        let ended = self.out.ended().max(now);
        self.rumble_due = (self.level != Level::default())
            .then(|| ended.checked_add(steam::RUMBLE_AGAIN))
            .flatten();
        result
    }
}

impl<O: SteamOut> Target for SteamNode<O> {
    fn send(&mut self, _: Option<&[u8; GAME_SIZE]>, level: Level, _: Once) -> io::Result<()> {
        self.rumble_at(level, Instant::now())
    }

    fn due(&self) -> Option<Instant> {
        if self.gone {
            return None;
        }
        match (self.rumble_due, self.taken) {
            (Some(rumble), Taken::Due(taking)) => Some(rumble.min(taking)),
            (None, Taken::Due(taking)) => Some(taking),
            (rumble, Taken::Refused | Taken::Done) => rumble,
        }
    }

    fn keep_up(&mut self, now: Instant) {
        if matches!(self.taken, Taken::Due(due) if due <= now) {
            self.take_over();
        }
        if self.rumble_due.is_some_and(|due| due <= now) {
            let _ = self.write_rumble(now);
        }
    }

    fn drain(&mut self) -> bool {
        let Some(haptics) = &self.haptics else {
            return false;
        };
        // All that wait, the newest kept where there are too many.
        let mut kept = [None; HAPTICS_WRITTEN];
        let mut count = 0usize;
        while let Some(haptic) = haptics.try_recv() {
            if let Some(place) = kept.get_mut(count % HAPTICS_WRITTEN) {
                *place = Some(haptic);
            }
            count = count.wrapping_add(1);
        }
        let first = count.saturating_sub(HAPTICS_WRITTEN);
        for at in first..count {
            let Some(Some(haptic)) = kept.get(at % HAPTICS_WRITTEN) else {
                continue;
            };
            if self.gone {
                break;
            }
            let result = self.out.output(haptic.as_bytes());
            self.heard(&result);
        }
        count != 0
    }

    fn rest(mut self) {
        if !self.gone {
            let _ = self.out.output(&steam::rumble(Level::default()));
        }
    }
}

/// A rumble at `level` with no length: it runs until it is changed or
/// stopped. When each rumble ends is the router's business.
pub(crate) fn endless(level: Level) -> FFEffectData {
    FFEffectData {
        direction: 0,
        trigger: FFTrigger::default(),
        replay: FFReplay {
            length: 0,
            delay: 0,
        },
        kind: FFEffectKind::Rumble {
            strong_magnitude: level.strong,
            weak_magnitude: level.weak,
        },
    }
}

/// The one kernel effect a pad holds however many games rumble it,
/// uploaded at rest as the pad was opened: a new level updates it in
/// place and plays it, with no gap and no second slot, and a level of
/// nothing stops it. Left erased, which stops it.
struct KernelEffect {
    effect: FFEffect,
    /// The level it is at, zero while it is stopped.
    level: Level,
}

impl Target for KernelEffect {
    fn send(&mut self, _: Option<&[u8; GAME_SIZE]>, level: Level, _: Once) -> io::Result<()> {
        if level == self.level {
            return Ok(());
        }
        if level == Level::default() {
            self.effect.stop()?;
        } else {
            // Played again as well as updated: a memless driver, as a
            // rumble-only pad's is, goes on at the new strength either
            // way, and another program's uinput pad may act only on a
            // play.
            self.effect.update(endless(level))?;
            self.effect.play(1)?;
        }
        self.level = level;
        Ok(())
    }

    fn rest(self) {
        // Dropping the effect erases it, and the kernel stops an effect
        // before it erases it, whatever the pad's driver then answers: so
        // the pad's last write is a level of nothing. For a pad another
        // program makes, the erase waits for that program; here, that
        // holds nobody else.
        drop(self.effect);
    }
}

/// What a pad is sent, as the input thread tells it: its rumble level,
/// and for a PlayStation pad given its raw node, what the games set on
/// a virtual DualSense. A DualSense gets the game's report as it is,
/// lights and trigger effects; a DualShock 4 gets the lightbar's color.
/// Rumble then goes that way too, and not through the kernel's own
/// effects, so every report written carries the level the pad should be
/// at. A Steam Controller given its raw node is sent its level there, and
/// nothing the games set beyond rumble (see [`SteamNode`]). Any other pad
/// that can rumble is sent its level through its one kernel effect.
///
/// The writes are made by a thread of the pad's own, at ordinary
/// priority. Dropping this has it write what is left, then leave the pad
/// as no game had it (see [`Target::rest`]), and then end; whoever drops
/// this doesn't wait for any of it. A writer that panics leaves the pad
/// at rest at once, and everything the pad is told after fails.
pub(crate) struct Output {
    shared: Arc<Shared>,
    writer: Thread,
    /// What this writes to.
    to: To,
    wanted: Wanted,
    /// What was asked once and not yet put.
    once: Once,
    /// Whether what is wanted is kept back until it is let go.
    held: bool,
    /// Whether what is wanted changed while kept back.
    changed: bool,
    /// Where a Steam Controller's haptic reports go to its writer.
    haptics: Option<Sender<Haptic>>,
    /// Where a Bluetooth DualSense's sound goes to its writer, until
    /// whoever has that takes it.
    sound: Option<SoundFeed>,
    /// Where what a game writes a virtual DualSense in front of a Bluetooth
    /// DualSense for its actuators goes to the pad's writer, and the
    /// profile's choice of where the actuators' haptics come from.
    game: Option<(Sender<Felt>, Arc<AtomicU8>)>,
}

/// Where the sound for a DualSense on Bluetooth goes, which has no sound
/// card for it: taken from its [`Pad`](crate::Pad::take_sound) by whoever
/// has the sound, and used from that thread while the pad is played on
/// another. The pad's writer sends it on. Once the pad is dropped it goes
/// nowhere.
#[must_use = "dropping it leaves the pad with no way to be sent sound"]
pub struct SoundFeed {
    blocks: Sender<Block>,
    /// Whether the pad last said headphones are plugged into it.
    headphones: Arc<AtomicBool>,
}

impl std::fmt::Debug for SoundFeed {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SoundFeed").finish_non_exhaustive()
    }
}

impl SoundFeed {
    /// Which way what is heard should go now: to the headphones while any
    /// are plugged into the pad, and else to its speaker.
    #[must_use]
    pub fn way(&self) -> Way {
        if self.headphones.load(Ordering::Relaxed) {
            Way::Headphones
        } else {
            Way::Speaker
        }
    }

    /// Plays 10.7 ms of sound on the pad. `felt` is for its actuators: 32
    /// frames at 3 kHz of the left's sample and then the right's. `heard`
    /// is the way it is to be heard by and one frame of Opus, 10 ms of two
    /// channels at 48 kHz, CELT alone, at a constant 160 kbit/s: none where
    /// there is nothing to hear.
    ///
    /// Waits for nothing. Nothing is sent where there is nothing to feel
    /// either, since sound costs the pad some of the reports it sends; and
    /// some is lost if it comes faster than the pad takes it.
    pub fn play(&self, felt: &[i8; 64], heard: Option<(Way, &[u8; 200])>) {
        if heard.is_some() || felt.iter().any(|sample| *sample != 0) {
            let _ = self.blocks.send(Block {
                felt: *felt,
                heard: heard.map(|(way, heard)| (way, *heard)),
            });
        }
    }
}

/// What a writer writes to.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum To {
    /// A pad's one kernel effect.
    Effect,
    /// The raw node of a PlayStation pad of this kind, sent whole output
    /// reports.
    Reports(Kind),
    /// A Steam Controller's raw node, sent its rumble.
    Steam,
}

impl Output {
    /// Takes the raw node of a pad of `kind`, one this knows how to write
    /// to: a DualSense's or a DualShock 4's, over USB or Bluetooth.
    /// `headphones` is where it is kept whether any are plugged into the
    /// pad.
    pub(crate) fn raw(raw: OwnedFd, kind: Kind, headphones: Arc<AtomicBool>) -> io::Result<Self> {
        // The HID device the node is of, whose LED devices say what its
        // driver shows: read as the writer ends, off the input thread.
        let device = rustix::fs::fstat(&raw).ok().map(|stat| {
            let (major, minor) = (
                rustix::fs::major(stat.st_rdev),
                rustix::fs::minor(stat.st_rdev),
            );
            PathBuf::from(format!("/sys/dev/char/{major}:{minor}/device"))
        });
        let target = RawNode::new(File::from(raw), kind, device);
        let Kind::DualSense {
            bluetooth: true, ..
        } = kind
        else {
            let (output, _) = Self::start(target, To::Reports(kind), "pad-output")?;
            return Ok(output);
        };
        let (unbound, blocks) = queue::queue(SOUND_WAITING);
        let (unbound_game, game) = queue::queue(SOUND_WAITING);
        let source = Arc::new(AtomicU8::new(HapticsSource::default().number()));
        let target = target
            .with_sound(blocks)
            .with_game(game, Arc::clone(&source));
        let (mut output, _) = Self::start(target, To::Reports(kind), "pad-output")?;
        output.sound = Some(SoundFeed {
            blocks: unbound.to(output.writer.clone()),
            headphones,
        });
        output.game = Some((unbound_game.to(output.writer.clone()), source));
        Ok(output)
    }

    /// Takes a Steam Controller's raw node. Its writer sets lizard mode
    /// off as it starts.
    pub(crate) fn steam(raw: OwnedFd) -> io::Result<Self> {
        let (unbound, haptics) = queue::queue(HAPTICS_WAITING);
        let target = SteamNode::new(File::from(raw), Instant::now()).with_haptics(haptics);
        let (mut output, _) = Self::start(target, To::Steam, "pad-output")?;
        output.haptics = Some(unbound.to(output.writer.clone()));
        Ok(output)
    }

    /// Sends a Steam Controller a haptic report a reader wrote a virtual
    /// one, whole, without waiting for the pad. A pad of another kind
    /// ignores it, and so does one whose writer has more waiting than it
    /// has room for.
    pub(crate) fn haptic(&self, haptic: Haptic) {
        if let Some(haptics) = &self.haptics {
            let _ = haptics.send(haptic);
        }
    }

    /// Sends a DualSense on Bluetooth what a game wrote the virtual pad in
    /// front of it for the actuators, 32 frames at 3 kHz, without waiting
    /// for the pad. A pad of another kind ignores it, and so does one whose
    /// writer has more waiting than it has room for.
    pub(crate) fn felt(&self, felt: &Felt) {
        if let Some((game, _)) = &self.game {
            let _ = game.send(*felt);
        }
    }

    /// Has a DualSense on Bluetooth take its actuators' haptics from where
    /// `source` says, from its next block on. A pad of another kind ignores
    /// it.
    pub(crate) fn set_haptics_source(&self, source: HapticsSource) {
        if let Some((_, place)) = &self.game {
            place.store(source.number(), Ordering::Relaxed);
        }
    }

    /// Where the pad's sound goes, the first time this is asked of a
    /// DualSense on Bluetooth.
    pub(crate) fn take_sound(&mut self) -> Option<SoundFeed> {
        self.sound.take()
    }

    /// Takes a pad's one kernel effect, uploaded at rest.
    pub(crate) fn effect(effect: FFEffect) -> io::Result<Self> {
        let target = KernelEffect {
            effect,
            level: Level::default(),
        };
        let (output, _) = Self::start(target, To::Effect, "pad-rumble")?;
        Ok(output)
    }

    /// Starts a writer, named `name`, on `target`, which writes `to`.
    fn start<T: Target>(target: T, to: To, name: &str) -> io::Result<(Self, JoinHandle<()>)> {
        Self::start_with(target, to, name, || {})
    }

    /// As [`start`](Self::start), with `between` called by the writer between
    /// its look in the mailbox and its taking what was asked once: for a
    /// test to hold it there.
    fn start_with<T: Target>(
        mut target: T,
        to: To,
        name: &str,
        between: impl Fn() + Send + 'static,
    ) -> io::Result<(Self, JoinHandle<()>)> {
        let shared = Arc::new(Shared {
            mailbox: Mailbox::new(),
            stop: AtomicBool::new(false),
            refused: AtomicI32::new(0),
            broken: AtomicBool::new(false),
            once: AtomicU32::new(0),
            flash: AtomicU8::new(0),
            after: Mutex::new(None),
            rested: Arc::new(Done::default()),
        });
        let writer = {
            let shared = Arc::clone(&shared);
            std::thread::Builder::new()
                .name(name.to_string())
                .spawn(move || {
                    // Said however this thread goes from here.
                    let finish = Finish(Arc::clone(&shared.rested));
                    // A writer that panics writes nothing more, and says
                    // so at everything the pad is told after.
                    let wrote = catch_unwind(AssertUnwindSafe(|| {
                        write_out(&shared, &mut target, &between);
                    }));
                    if wrote.is_err() {
                        shared.broken.store(true, Ordering::Release);
                    }
                    // What the pad is left with, after whatever was left:
                    // at once, if the writer broke off.
                    if catch_unwind(AssertUnwindSafe(move || target.rest())).is_err() {
                        shared.broken.store(true, Ordering::Release);
                    }
                    // The pad's last write is made, and its raw node, if
                    // that is what was written, closed.
                    drop(finish);
                    // What was handed over goes here, once it has been:
                    // as the pad is let go, which a writer that broke off
                    // waits for.
                    while !shared.stop.load(Ordering::Acquire) {
                        std::thread::park();
                    }
                    let after = shared
                        .after
                        .lock()
                        .unwrap_or_else(PoisonError::into_inner)
                        .take();
                    drop(after);
                })?
        };
        let output = Self {
            shared,
            writer: writer.thread().clone(),
            to,
            wanted: Wanted {
                game: [0; GAME_SIZE],
                games: 0,
                level: Level::default(),
            },
            once: Once::default(),
            held: false,
            changed: false,
            haptics: None,
            sound: None,
            game: None,
        };
        Ok((output, writer))
    }

    /// Whether this writes to a raw node.
    pub(crate) fn is_raw(&self) -> bool {
        self.to != To::Effect
    }

    /// Whether this writes whole output reports, which carry what the
    /// games set on a virtual DualSense.
    pub(crate) fn takes_reports(&self) -> bool {
        matches!(self.to, To::Reports(_))
    }

    /// Says when the writer has left the pad at rest, after this is
    /// dropped.
    pub(crate) fn rested(&self) -> Rested {
        Rested {
            done: Some(Arc::clone(&self.shared.rested)),
            writes: if self.is_raw() {
                Writes::Reports
            } else {
                Writes::Effect
            },
        }
    }

    /// Makes the pad's motors run at `level`, with nothing else changed.
    ///
    /// Fails if the pad refused a write since a refusal was last said.
    pub(crate) fn rumble(&mut self, level: Level) -> io::Result<()> {
        if level == self.wanted.level {
            return Ok(());
        }
        self.wanted.level = level;
        self.change();
        self.refusal()
    }

    /// Sends the pad what the games have set on a virtual DualSense, as
    /// one report, with the rumble the pad should be at in place of the
    /// report's: the whole of it for a DualSense, with what it asks once,
    /// and for a DualShock 4 the lightbar's color, if it is set. The same
    /// settings again are nothing new, and so is anything for a pad that
    /// is sent only its level: through a kernel effect, or a Steam
    /// Controller, whose lights and triggers are nothing a DualSense's
    /// report sets.
    ///
    /// Fails if the pad refused a write since a refusal was last said.
    pub(crate) fn pass(&mut self, report: &[u8]) -> io::Result<()> {
        let To::Reports(kind) = self.to else {
            return Ok(());
        };
        let mut game = [0u8; GAME_SIZE];
        for (place, byte) in game.iter_mut().zip(report) {
            *place = *byte;
        }
        if !kind.wants(&game) {
            return Ok(());
        }
        let once = match kind {
            Kind::DualSense { .. } => Once::of(&game),
            Kind::DualShock4 { .. } => Once::default(),
        };
        let game = Once::strip(game);
        if game == self.wanted.game && once.is_empty() {
            return self.refusal();
        }
        if game != self.wanted.game {
            self.wanted.game = game;
            self.wanted.games = self.wanted.games.wrapping_add(1);
        }
        self.once = self.once.then(once);
        self.change();
        self.refusal()
    }

    /// Shows the pad's lights all on or all off, over what the games set
    /// and until told otherwise; told none, gives them back: the games',
    /// or its driver's where no game set them. A pad whose lights aren't
    /// written here is told nothing.
    pub(crate) fn flash(&mut self, on: Option<bool>) {
        if !self.takes_reports() {
            return;
        }
        let flash = match on {
            Some(true) => FLASH_ON,
            Some(false) => FLASH_OFF,
            None => 0,
        };
        if self.shared.flash.swap(flash, Ordering::AcqRel) != flash {
            self.writer.unpark();
        }
    }

    /// Turns a DualSense's trigger effects off, where what it was last
    /// passed has one on: for a pad no game's settings go to any more,
    /// which would else stay as stiff as the last one left it. Its lights
    /// and the rest stay. A pad with none on is written nothing.
    pub(crate) fn free_triggers(&mut self) {
        if let To::Reports(Kind::DualSense { .. }) = self.to
            && let Some(freed) = crate::dualsense::triggers_freed(&self.wanted.game)
        {
            self.wanted.game = freed;
            self.wanted.games = self.wanted.games.wrapping_add(1);
            self.change();
        }
    }

    /// Keeps back what the pad is told until [`release`](Self::release),
    /// so that a level and a report told together are written once.
    pub(crate) fn hold(&mut self) {
        self.held = true;
    }

    /// Has what was kept back written.
    pub(crate) fn release(&mut self) {
        self.held = false;
        if std::mem::take(&mut self.changed) {
            self.publish();
        }
    }

    /// Hands the writer `after`, to drop once it has left the pad at
    /// rest, as it ends, so that whoever drops this never waits on it.
    pub(crate) fn leave_after(&mut self, after: Box<dyn Send>) {
        *self
            .shared
            .after
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = Some(after);
    }

    fn change(&mut self) {
        if self.held {
            self.changed = true;
        } else {
            self.publish();
        }
    }

    fn publish(&mut self) {
        self.shared.mailbox.put(self.wanted.to_words());
        let once = std::mem::take(&mut self.once);
        if !once.is_empty() {
            // The writer only ever empties it, so this goes round again
            // only when it just has.
            let mut was = self.shared.once.load(Ordering::Acquire);
            loop {
                let now = Once::from_bits(was).then(once).bits();
                match self.shared.once.compare_exchange_weak(
                    was,
                    now,
                    Ordering::AcqRel,
                    Ordering::Acquire,
                ) {
                    Ok(_) => break,
                    Err(seen) => was = seen,
                }
            }
        }
        self.writer.unpark();
    }

    /// Says a write the pad refused, or a writer that has broken off.
    /// Called on the input thread, so neither error allocates: an error
    /// number and a bare kind are held in place, where a message would be
    /// boxed, at every call once the writer has broken off.
    fn refusal(&self) -> io::Result<()> {
        match self.shared.refused.swap(0, Ordering::Relaxed) {
            0 if self.shared.broken.load(Ordering::Acquire) => {
                Err(io::Error::from(io::ErrorKind::Other))
            }
            0 => Ok(()),
            errno => Err(io::Error::from_raw_os_error(errno)),
        }
    }
}

impl Drop for Output {
    fn drop(&mut self) {
        if std::mem::take(&mut self.changed) {
            self.publish();
        }
        self.shared.stop.store(true, Ordering::Release);
        self.writer.unpark();
    }
}

/// The writer: sends what is wanted each time it changes, and what the
/// pad's protocol asks of it when that is due, and sleeps between. Ends
/// once the input thread's side is gone and what it left is sent; what
/// would have been due after that isn't written.
///
/// What is asked once is written with its own settings or later ones,
/// possibly in the report just after its own; never after settings put
/// after it. The input thread puts the settings, then adds what they ask
/// once; this looks in the mailbox, then takes what was asked once, then
/// looks at the mailbox's sequence again, and writes only if it hasn't
/// moved. Taken by the swap, anything asked once was added after its own
/// settings were put, and the swap's acquiring it makes that put's
/// sequence seen by the look after: unmoved, it is the one read, so those
/// settings or later ones are what is written with it. Moved, what was
/// taken is kept and the mailbox looked in again. Not yet added as its
/// own settings were read, it is taken at the next look, and goes in the
/// report after theirs. And settings put after something asked once were
/// put after it was added, so a look that reads them is followed by a
/// swap that sees it, if it isn't already kept: it goes with them.
///
/// A write the pad refuses is said to the input thread, and isn't tried
/// again by itself: a pad that refuses one write may refuse the next at
/// once, for as long as it likes. What it carried goes with the next
/// write, which the next change brings: what it asked once is kept for
/// that write, and the games' settings are taken as not written, so that
/// write carries them again. So a pad that stalls for a moment, as one
/// on USB that times out, loses no setting until a game next changes it.
/// A pad that has gone, whose node answers every write so, is kept
/// nothing: nothing written there again will reach it.
fn write_out<T: Target>(shared: &Shared, target: &mut T, between: &impl Fn()) {
    // The sequence last written or refused, and the count of the game
    // reports whose settings the pad took last.
    let (mut written, mut games) = (0u64, 0u32);
    // What was asked once, taken and not yet written.
    let mut once = Once::default();
    // What a refused write asked once: carried by the next write, and no
    // reason for one by itself.
    let mut unsent = Once::default();
    // The flash last shown.
    let mut flashed = 0u8;
    let gone = rustix::io::Errno::NODEV.raw_os_error();
    loop {
        // Before the mailbox is looked in, so that what was put before
        // the stop is written.
        let stopping = shared.stop.load(Ordering::Acquire);
        let drained = target.drain();
        // A blink the pad refuses is past by the next. The lights given
        // back have no next: refused by a pad that is still there, they
        // are written again at the next look.
        let flash = shared.flash.load(Ordering::Acquire);
        if flash != flashed {
            let shown = target.flash(match flash {
                FLASH_ON => Some(true),
                FLASH_OFF => Some(false),
                _ => None,
            });
            let owed = flash == 0 && shown.is_err_and(|error| error.raw_os_error() != Some(gone));
            if !owed {
                flashed = flash;
            }
        }
        let (sequence, words) = shared.mailbox.get();
        between();
        once = once.then(Once::from_bits(shared.once.swap(0, Ordering::AcqRel)));
        if shared.mailbox.sequence() != sequence {
            // Put since the look: what was just taken may have come with
            // what was put, which is to be read first.
            continue;
        }
        if sequence != written || !once.is_empty() {
            written = sequence;
            let wanted = Wanted::from_words(words);
            let game = (wanted.games != games).then_some(&wanted.game);
            let asked = std::mem::take(&mut unsent).then(std::mem::take(&mut once));
            match target.send(game, wanted.level, asked) {
                Ok(()) => games = wanted.games,
                Err(error) => {
                    let errno = error
                        .raw_os_error()
                        .unwrap_or(rustix::io::Errno::IO.raw_os_error());
                    shared.refused.store(errno, Ordering::Relaxed);
                    if errno == gone {
                        games = wanted.games;
                    } else {
                        unsent = asked;
                    }
                }
            }
            // What the pad's protocol has due goes before the next change:
            // changes that come faster than writes are made would put it
            // off for as long as they came.
            let now = Instant::now();
            if !stopping && target.due().is_some_and(|due| due <= now) {
                target.keep_up(now);
            }
            continue;
        }
        if stopping {
            return;
        }
        if drained {
            continue;
        }
        // Woken by every put; a wake with nothing new only looks again.
        // A pad whose protocol asks for writes of its own is woken for
        // the next of those too, which it then makes.
        match target.due() {
            None => std::thread::park(),
            Some(due) => {
                let now = Instant::now();
                match due.checked_duration_since(now) {
                    Some(wait) if !wait.is_zero() => std::thread::park_timeout(wait),
                    _ => target.keep_up(now),
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;

    const USB: Kind = Kind::DualSense {
        newer: true,
        bluetooth: false,
    };

    fn level(strong: u16, weak: u16) -> Level {
        Level { strong, weak }
    }

    /// A game's report that sets the lightbar's color.
    fn lights(red: u8) -> [u8; GAME_SIZE] {
        let mut report = [0u8; GAME_SIZE];
        report[0] = 0x02;
        (report[2], report[45], report[46], report[47]) = (0x04, red, 0x22, 0x33);
        report
    }

    /// Stands in for a raw node: says each report written, and if gated,
    /// doesn't finish the write until the test says so, and how: taken,
    /// as zero, or refused with that error number. Ungated, it refuses
    /// every write with `refuse`, if given.
    struct Recorder {
        written: mpsc::Sender<Vec<u8>>,
        gate: Option<mpsc::Receiver<i32>>,
        refuse: Option<i32>,
    }

    impl Write for Recorder {
        fn write(&mut self, report: &[u8]) -> io::Result<usize> {
            self.written.send(report.to_vec()).unwrap();
            let errno = match &self.gate {
                Some(gate) => gate.recv().unwrap(),
                None => self.refuse.unwrap_or(0),
            };
            match errno {
                0 => Ok(report.len()),
                errno => Err(io::Error::from_raw_os_error(errno)),
            }
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    fn recorded(
        gated: bool,
        refuse: Option<i32>,
    ) -> (
        Output,
        JoinHandle<()>,
        mpsc::Receiver<Vec<u8>>,
        mpsc::Sender<i32>,
    ) {
        let (written, reports) = mpsc::channel();
        let (open, gate) = mpsc::channel();
        let recorder = Recorder {
            written,
            gate: gated.then_some(gate),
            refuse,
        };
        let (unbound, blocks) = queue::queue(SOUND_WAITING);
        let target = RawNode::new(recorder, USB, None).with_sound(blocks);
        let (mut output, writer) = Output::start(target, To::Reports(USB), "pad-output").unwrap();
        output.sound = Some(SoundFeed {
            blocks: unbound.to(output.writer.clone()),
            headphones: Arc::default(),
        });
        (output, writer, reports, open)
    }

    /// A Bluetooth DualSense's writer takes what a game writes for the
    /// actuators beside the sound's, one report for each block of
    /// whichever comes: the game's as it is while none of the sound's
    /// come, and into the next of the sound's, by the profile's choice,
    /// while they do, though several of either come together. The sound's
    /// own come back once the game has stopped for two of them; and once
    /// more of the game's come than wait, with none of the sound's between,
    /// the game's are written as they are, in order.
    #[test]
    fn the_game_s_haptics_and_the_sound_s_make_one_report_for_each_block() {
        let (written, reports) = mpsc::channel();
        let recorder = Recorder {
            written,
            gate: None,
            refuse: None,
        };
        let (unbound_sound, blocks) = queue::queue(SOUND_WAITING);
        let (unbound_game, game) = queue::queue(SOUND_WAITING);
        let source = Arc::new(AtomicU8::new(HapticsSource::Auto.number()));
        let mut node = RawNode::new(recorder, USB, None)
            .with_sound(blocks)
            .with_game(game, Arc::clone(&source));
        let sound = unbound_sound.to(std::thread::current());
        let game = unbound_game.to(std::thread::current());
        let block = |sample: i8| Block {
            felt: [sample; 64],
            heard: None,
        };
        // The first of each report's actuators' samples.
        let written = || {
            reports
                .try_iter()
                .map(|report| report[10] as i8)
                .collect::<Vec<_>>()
        };

        // The game alone: each written as it comes.
        game.send([1; 64]).unwrap();
        game.send([2; 64]).unwrap();
        node.drain();
        assert_eq!(written(), [1, 2]);

        // The sound's coming too, while the game writes: the sound's own
        // kept off the actuators, and each of the game's going into the
        // next of the sound's.
        sound.send(block(10)).unwrap();
        node.drain();
        assert_eq!(written(), [] as [i8; 0], "nothing of the game's waited");
        game.send([3; 64]).unwrap();
        sound.send(block(11)).unwrap();
        node.drain();
        assert_eq!(written(), [3]);
        // The game stops: two of the sound's later, its own come back.
        sound.send(block(12)).unwrap();
        sound.send(block(13)).unwrap();
        node.drain();
        assert_eq!(written(), [13]);

        // Both summed, as far as eight bits go.
        source.store(HapticsSource::Both.number(), Ordering::Relaxed);
        game.send([4; 64]).unwrap();
        sound.send(block(20)).unwrap();
        node.drain();
        game.send([100; 64]).unwrap();
        sound.send(block(100)).unwrap();
        node.drain();
        assert_eq!(written(), [24, 127]);

        // The sound's alone: the game's let go.
        source.store(HapticsSource::Sound.number(), Ordering::Relaxed);
        game.send([5; 64]).unwrap();
        sound.send(block(30)).unwrap();
        node.drain();
        assert_eq!(written(), [30]);

        // The game's alone: the sound's actuators silent, and nothing
        // written for a block of the sound's with nothing else in it.
        source.store(HapticsSource::Game.number(), Ordering::Relaxed);
        sound.send(block(40)).unwrap();
        node.drain();
        assert_eq!(written(), [] as [i8; 0]);
        game.send([6; 64]).unwrap();
        sound.send(block(41)).unwrap();
        node.drain();
        assert_eq!(written(), [6]);

        // Two of the game's, and then two of the sound's at once, as the
        // sound server sends them: each of the game's goes into one.
        source.store(HapticsSource::Auto.number(), Ordering::Relaxed);
        game.send([7; 64]).unwrap();
        node.drain();
        game.send([8; 64]).unwrap();
        node.drain();
        assert_eq!(written(), [] as [i8; 0], "both wait for the sound's");
        sound.send(block(42)).unwrap();
        sound.send(block(43)).unwrap();
        node.drain();
        assert_eq!(written(), [7, 8]);

        // More of the game's than wait, with none of the sound's between:
        // the sound's have stopped, and every one is written, in order,
        // and each after them as it comes.
        for sample in 9..=13 {
            game.send([sample; 64]).unwrap();
            node.drain();
        }
        assert_eq!(written(), [9, 10, 11, 12, 13]);
        game.send([14; 64]).unwrap();
        node.drain();
        assert_eq!(written(), [14]);
    }

    /// What a pad is to feel goes in reports of its own, numbered apart
    /// from the others, silence not at all; and the rest goes on.
    #[test]
    fn sound_is_written_beside_the_rest_and_silence_is_not() {
        let (mut output, writer, reports, open) = recorded(true, None);
        let feed = output.take_sound().unwrap();
        assert!(output.take_sound().is_none(), "taken once");
        let next = |errno| {
            let report: Vec<u8> = reports.recv().unwrap();
            open.send(errno).unwrap();
            report
        };
        feed.play(&[0; 64], None);
        feed.play(&[1; 64], None);
        let first = next(0);
        assert_eq!((first[0], first[1], first[10]), (0x32, 0x00, 1));
        output.pass(&lights(0xee)).unwrap();
        assert_eq!(next(0)[0], 0x02, "a game's lights");

        // Refused once, it isn't written again, and the next is.
        feed.play(&[2; 64], None);
        assert_eq!(next(libc::EIO)[10], 2);
        feed.play(&[3; 64], None);
        let third = next(0);
        assert_eq!((third[1], third[10]), (0x20, 3));

        // More than waits, while a write is held up: the first stay.
        feed.play(&[4; 64], None);
        assert_eq!(reports.recv().unwrap()[10], 4);
        for sample in 5..12 {
            feed.play(&[sample; 64], None);
        }
        open.send(0).unwrap();
        assert_eq!([0; SOUND_WAITING].map(|_| next(0)[10]), [5, 6, 7, 8]);

        // A pad that has gone is written no more of it.
        feed.play(&[12; 64], None);
        assert_eq!(next(libc::ENODEV)[10], 12);
        feed.play(&[13; 64], None);
        drop(output);
        assert_eq!(next(0)[0], 0x02, "what leaves the pad at rest");
        writer.join().unwrap();
        assert!(reports.try_recv().is_err());
        feed.play(&[14; 64], None);
    }

    /// What is heard goes with what is felt, and the pad is told which way
    /// as it begins and as headphones are plugged in or out, its rumble
    /// kept; and not again between.
    #[test]
    fn the_pad_is_set_to_the_way_out_its_jack_asks() {
        let (mut output, writer, reports, _) = recorded(false, None);
        let feed = output.take_sound().unwrap();
        output.rumble(level(0x8000, 0)).unwrap();
        assert_eq!(reports.recv().unwrap()[4], 0x80);

        let numbers = |reports: &mpsc::Receiver<Vec<u8>>, count| -> Vec<u8> {
            (0..count).map(|_| reports.recv().unwrap()[0]).collect()
        };
        assert_eq!(feed.way(), Way::Speaker);
        feed.play(&[0; 64], Some((feed.way(), &[9; 200])));
        let route = reports.recv().unwrap();
        assert_eq!((route[0], route[4], route[8]), (0x02, 0x80, 0x30));
        let heard = reports.recv().unwrap();
        assert_eq!((heard[0], heard[77], heard[79]), (0x36, 0x93, 9));
        feed.play(&[0; 64], Some((feed.way(), &[9; 200])));
        feed.play(&[1; 64], None);
        assert_eq!(numbers(&reports, 2), [0x36, 0x32]);

        feed.headphones.store(true, Ordering::Relaxed);
        feed.play(&[0; 64], Some((feed.way(), &[9; 200])));
        let route = reports.recv().unwrap();
        assert_eq!((route[0], route[4], route[8]), (0x02, 0x80, 0));
        assert_eq!(reports.recv().unwrap()[77], 0x96);
        drop(output);
        writer.join().unwrap();
    }

    /// A pad no game speaks to any more has its trigger effects turned
    /// off, with the lights it was last given, and once: free already, or
    /// never given any, it is written nothing. Given them again, they are
    /// written again.
    /// A pad told apart shows its lights all on and all off over the
    /// games', whatever a game sets and whatever its motors are told
    /// meanwhile, and then the games' again: the color one set while it
    /// flashed, and no player LEDs, none having been set and this pad
    /// having no driver to ask.
    #[test]
    fn a_flash_is_shown_over_the_games_lights_which_are_then_given_back() {
        let (mut output, writer, reports, _) = recorded(false, None);
        output.pass(&lights(0xee)).unwrap();
        assert_eq!(reports.recv().unwrap()[45], 0xee);

        output.flash(Some(true));
        let on = reports.recv().unwrap();
        assert_eq!(on[2] & 0x14, 0x14, "the lightbar and the player LEDs");
        assert_eq!((on[44], &on[45..48]), (0x1f, &[0xff; 3][..]));
        output.pass(&lights(0x11)).unwrap();
        assert_eq!(reports.recv().unwrap()[45], 0xff, "a game's color waits");
        // Told the same again, it writes nothing.
        output.flash(Some(true));

        output.flash(Some(false));
        let off = reports.recv().unwrap();
        assert_eq!((off[44], &off[45..48]), (0, &[0; 3][..]));
        output.rumble(level(0x8000, 0)).unwrap();
        let buzzed = reports.recv().unwrap();
        assert_eq!((buzzed[4], buzzed[45]), (0x80, 0), "still dark");

        output.flash(None);
        let back = reports.recv().unwrap();
        assert_eq!(back[45..48], [0x11, 0x22, 0x33], "the game's last color");
        assert_eq!(back[2] & 0x10, 0, "no player LEDs are known");
        assert_eq!(back[4], 0x80, "and its motors as they were");
        output.flash(None);
        drop(output);
        writer.join().unwrap();
        assert!(is_rest(&reports.recv().unwrap()));
        assert!(reports.recv().is_err(), "nothing else was written");
    }

    /// A pad no game has lit is given back its driver's lights: here the
    /// color the driver gives every DualSense, there being none to read.
    #[test]
    fn a_flash_on_a_pad_no_game_lit_gives_back_the_driver_s_lights() {
        let (mut output, writer, reports, _) = recorded(false, None);
        output.flash(Some(true));
        assert_eq!(reports.recv().unwrap()[45..48], [0xff; 3]);
        output.flash(None);
        assert_eq!(reports.recv().unwrap()[45..48], [0, 0, 128]);
        // A pad let go while it flashes is left at rest, not lit.
        output.flash(Some(true));
        assert_eq!(reports.recv().unwrap()[45..48], [0xff; 3]);
        drop(output);
        writer.join().unwrap();
        let rest = reports.recv().unwrap();
        assert!(is_rest(&rest));
        assert_eq!(rest[45..48], [0, 0, 128]);
    }

    /// The lights a pad refuses as they are given back are written again
    /// with whatever it is told next, there being no blink after to put
    /// them right.
    ///
    /// The gate takes a wake meant for the writer while the writer waits
    /// at it, and the writer looks at everything again only after writing
    /// a level: so a level is written before the flash is next changed,
    /// and before the pad is let go.
    #[test]
    fn lights_a_pad_refuses_as_they_are_given_back_are_written_again() {
        let (mut output, writer, reports, open) = recorded(true, None);
        let next = |errno| {
            let report: Vec<u8> = reports.recv().unwrap();
            open.send(errno).unwrap();
            report
        };
        output.flash(Some(true));
        assert_eq!(next(0)[45..48], [0xff; 3]);
        output.rumble(level(0x4000, 0)).unwrap();
        assert_eq!(next(0)[4], 0x40);
        output.flash(None);
        let refused = next(rustix::io::Errno::TIMEDOUT.raw_os_error());
        assert_eq!(refused[45..48], [0, 0, 128]);
        // The level it is told next wakes the writer, which writes the
        // lights again before it or after, as the two fall, and once.
        output.rumble(level(0x8000, 0)).unwrap();
        let mut after = [next(0), next(0)];
        after.sort_by_key(|report| report[2] & 0x04);
        let [buzzed, back] = after;
        assert_eq!((buzzed[2] & 0x04, buzzed[4]), (0, 0x80));
        assert_eq!((back[2] & 0x04, &back[45..48]), (0x04, &[0, 0, 128][..]));
        output.rumble(level(0, 0)).unwrap();
        let stopped = next(0);
        assert_eq!((stopped[2] & 0x04, stopped[4]), (0, 0), "not a third time");
        drop(output);
        assert!(is_rest(&next(0)));
        writer.join().unwrap();
    }

    #[test]
    fn a_pad_s_triggers_are_let_go_once_and_its_lights_kept() {
        let (mut output, writer, reports, _) = recorded(false, None);
        output.free_triggers();
        output.pass(&lights(0xee)).unwrap();
        assert_eq!(reports.recv().unwrap()[45], 0xee);
        output.free_triggers();

        let mut stiff = lights(0x11);
        stiff[1] = 0x04 | 0x08;
        (stiff[11], stiff[12]) = (0x21, 0x07);
        (stiff[22], stiff[23]) = (0x26, 0x09);
        output.pass(&stiff).unwrap();
        // Neither call before this had anything to write.
        assert_eq!(reports.recv().unwrap()[11..13], [0x21, 0x07]);

        output.free_triggers();
        let freed = reports.recv().unwrap();
        assert_eq!(freed[1] & 0x0c, 0x0c, "both are marked");
        assert_eq!((freed[11], freed[12], freed[22], freed[23]), (5, 0, 5, 0));
        assert_eq!((freed[2], freed[45]), (0x04, 0x11), "the color stays");
        output.free_triggers();

        output.pass(&stiff).unwrap();
        assert_eq!(reports.recv().unwrap()[11..13], [0x21, 0x07]);
        drop(output);
        writer.join().unwrap();
    }

    #[test]
    fn what_is_wanted_comes_out_of_the_mailbox_as_it_went_in() {
        let wanted = Wanted {
            game: std::array::from_fn(|at| at as u8),
            games: 0xdead_beef,
            level: level(0x8000, 0x0102),
        };
        assert_eq!(Wanted::from_words(wanted.to_words()), wanted);
        let mailbox = Mailbox::new();
        assert_eq!(mailbox.get().0, 0, "nothing put yet");
        mailbox.put(wanted.to_words());
        let (sequence, words) = mailbox.get();
        assert_eq!((sequence, Wanted::from_words(words)), (2, wanted));
    }

    /// Read while being put, what comes out is always one put whole, on
    /// the machine the test runs on. On x86, which neither reorders one
    /// thread's stores nor its loads, this can't catch a fence left out:
    /// that the fences are right for a weaker machine rests on the
    /// sequence lock's argument in `put` and `get`, not on this. A model
    /// checker such as loom would show it, but is a new dependency for
    /// one test.
    #[test]
    fn the_mailbox_is_never_read_half_put_on_this_machine() {
        let mailbox = Arc::new(Mailbox::new());
        let putting = {
            let mailbox = Arc::clone(&mailbox);
            std::thread::spawn(move || {
                for round in 1..=200_000u64 {
                    mailbox.put([round; WORDS]);
                }
            })
        };
        let mut last = 0;
        while last < 200_000 {
            let (_, words) = mailbox.get();
            assert!(words.iter().all(|word| *word == words[0]), "{words:?}");
            assert!(words[0] >= last, "never older than what was read");
            last = words[0];
        }
        putting.join().unwrap();
    }

    /// The trigger effects off, the motors stopped and the driver's own
    /// lights: what a DualSense is left with, here with nothing in sysfs
    /// to say its player LEDs, which are then left as they are.
    fn is_rest(report: &[u8]) -> bool {
        report.len() == 48
            && (report[1], report[2], report[39]) == (0x0c, 0x04, 0)
            && (report[11], report[22]) == (0x05, 0x05)
            && report[3..5] == [0, 0]
            && report[45..48] == [0, 0, 128]
    }

    /// A level and a report told together are one write carrying both;
    /// once the input thread's side is dropped, the writer writes what
    /// is left, then the pad's rest, and ends.
    #[test]
    fn a_level_and_a_report_told_together_are_written_once() {
        let (mut output, writer, reports, _) = recorded(false, None);
        output.hold();
        output.pass(&lights(0x11)).unwrap();
        output.rumble(level(0x8000, 0x4000)).unwrap();
        output.release();
        let report = reports.recv().unwrap();
        assert_eq!(report.len(), 48);
        assert_eq!((report[1], report[39]), (0x02, 0x04), "rumble marked");
        assert_eq!(report[3..5], [0x40, 0x80]);
        assert_eq!(report[45..48], [0x11, 0x22, 0x33], "and the lights");
        // The same level again is nothing new.
        output.rumble(level(0x8000, 0x4000)).unwrap();
        output.rumble(Level::default()).unwrap();
        drop(output);
        writer.join().unwrap();
        let rest: Vec<Vec<u8>> = reports.try_iter().collect();
        assert_eq!(rest.len(), 2, "{rest:?}");
        let stop = &rest[0];
        assert_eq!((stop[1], stop[39], stop[3], stop[4]), (0, 0, 0, 0));
        assert_eq!(stop[45], 0, "a level alone changes nothing else");
        assert!(is_rest(&rest[1]), "{rest:?}");
    }

    /// Dropped with its motors running and a trigger effect set, the
    /// pad's last write stops the one and turns off the other.
    #[test]
    fn a_pad_let_go_is_left_at_rest() {
        let (mut output, writer, reports, _) = recorded(false, None);
        let mut trigger = lights(0x11);
        (trigger[1], trigger[11], trigger[12]) = (0x04, 0x01, 0x80);
        output.pass(&trigger).unwrap();
        output.rumble(level(0x8000, 0x4000)).unwrap();
        drop(output);
        writer.join().unwrap();
        let written: Vec<Vec<u8>> = reports.try_iter().collect();
        let last = written.last().unwrap();
        assert!(is_rest(last), "{written:?}");
        assert_eq!(last[12], 0, "nothing of the effect is left");
        // A DualShock 4 is left with its rumble stopped and the color its
        // driver keeps, or with its color as it was where that's unknown.
        let mut ds4 = Composer::new(Kind::DualShock4 { bluetooth: false });
        let lights = crate::dualsense::Lights {
            color: Some([0, 0, 0x40]),
            players: None,
        };
        let (report, length) = ds4.rest(lights);
        assert_eq!(report[..length][..9], [0x05, 0x03, 0, 0, 0, 0, 0, 0, 0x40]);
        let (report, _) = ds4.rest(crate::dualsense::Lights::default());
        assert_eq!(report[1], 0x01, "the motors alone");
        // A DualSense's player LEDs, where known, are the driver's.
        let mut usb = Composer::new(USB);
        let lights = crate::dualsense::Lights {
            color: Some([0, 0, 128]),
            players: Some(0x04),
        };
        let (report, _) = usb.rest(lights);
        assert_eq!((report[2], report[44]), (0x14, 0x04));
    }

    /// While a write is under way, what the input thread says replaces
    /// what it said before: the newest report is written, once, with the
    /// newest level.
    #[test]
    fn a_newer_report_takes_the_place_of_one_not_yet_written() {
        let (mut output, writer, reports, open) = recorded(true, None);
        output.rumble(level(0x1000, 0)).unwrap();
        let first = reports.recv().unwrap();
        assert_eq!((first[4], first[45]), (0x10, 0), "the level alone");
        // The writer is in its first write, held there by the gate.
        output.pass(&lights(0xaa)).unwrap();
        output.pass(&lights(0xbb)).unwrap();
        output.rumble(level(0x2000, 0)).unwrap();
        open.send(0).unwrap();
        let second = reports.recv().unwrap();
        assert_eq!((second[4], second[45]), (0x20, 0xbb), "{second:?}");
        drop(output);
        open.send(0).unwrap();
        open.send(0).unwrap();
        writer.join().unwrap();
        let rest: Vec<Vec<u8>> = reports.try_iter().collect();
        assert!(
            rest.len() == 1 && is_rest(&rest[0]),
            "only the rest: {rest:?}"
        );
    }

    /// Settings that replace others not yet written lose nothing, being
    /// everything the games set; what two asked once, one each, is
    /// gathered until a write carries both; and the same settings again
    /// write nothing.
    #[test]
    fn what_is_asked_once_is_gathered_until_it_is_written() {
        let (mut output, writer, reports, open) = recorded(true, None);
        output.pass(&lights(0x11)).unwrap();
        let first = reports.recv().unwrap();
        assert_eq!(first[45], 0x11);
        // The writer is held in its first write. The LEDs are given back,
        // then the lightbar set up, and the newer settings, which ask
        // neither, come after.
        let mut release = [0u8; GAME_SIZE];
        (release[0], release[2]) = (0x02, 0x08);
        output.pass(&release).unwrap();
        let mut setup = [0u8; GAME_SIZE];
        (setup[0], setup[39], setup[42]) = (0x02, 0x02, 0x02);
        output.pass(&setup).unwrap();
        let mut trigger = release;
        (trigger[1], trigger[2], trigger[11]) = (0x04, 0, 0x01);
        output.pass(&trigger).unwrap();
        open.send(0).unwrap();
        let second = reports.recv().unwrap();
        assert_eq!((second[1], second[2], second[11]), (0x04, 0x08, 0x01));
        assert_eq!((second[39] & 0x02, second[42]), (0x02, 0x02), "both");
        open.send(0).unwrap();
        // The same settings again are nothing new.
        output.pass(&trigger).unwrap();
        output.rumble(level(0x1000, 0)).unwrap();
        let third = reports.recv().unwrap();
        assert_eq!(
            (third[2], third[4]),
            (0, 0x10),
            "the level alone: {third:?}"
        );
        open.send(0).unwrap();
        drop(output);
        open.send(0).unwrap();
        writer.join().unwrap();
    }

    /// What is asked once is never written after settings that followed
    /// it. The writer is held between its two looks, at the mailbox and
    /// at what was asked once, while the lights are let go and then a
    /// color set: the first report with the color lets the lights go too,
    /// and nothing after lets them go again.
    #[test]
    fn what_is_asked_once_never_follows_the_settings_after_it() {
        let (written, reports) = mpsc::channel();
        let recorder = Recorder {
            written,
            gate: None,
            refuse: None,
        };
        let (arrived, held) = mpsc::channel();
        let (go, gate) = mpsc::channel::<()>();
        let gate = Mutex::new(gate);
        let armed = AtomicBool::new(true);
        let between = move || {
            if armed.swap(false, Ordering::SeqCst) {
                arrived.send(()).unwrap();
                gate.lock().unwrap().recv().unwrap();
            }
        };
        let target = RawNode::new(recorder, USB, None);
        let (mut output, writer) =
            Output::start_with(target, To::Reports(USB), "pad-output", between).unwrap();
        // The writer's first look, held between its two reads.
        held.recv().unwrap();
        let mut release = [0u8; GAME_SIZE];
        (release[0], release[2]) = (0x02, 0x08);
        output.pass(&release).unwrap();
        output.pass(&lights(0xbb)).unwrap();
        go.send(()).unwrap();
        drop(output);
        writer.join().unwrap();
        let written: Vec<Vec<u8>> = reports.try_iter().collect();
        let lets_go = |report: &Vec<u8>| report[2] & 0x08 != 0;
        let colored = written
            .iter()
            .position(|report| report[45] == 0xbb)
            .expect("the color is written");
        assert!(lets_go(&written[colored]), "{written:?}");
        assert_eq!(
            written.iter().filter(|report| lets_go(report)).count(),
            1,
            "{written:?}"
        );
    }

    /// Whoever lets a pad go can wait, on another thread, until its last
    /// report is written: not while that write is held, and at once
    /// after, with nothing written to the pad after it.
    #[test]
    fn a_pad_let_go_is_rested_once_its_last_report_is_written() {
        let (mut output, writer, reports, open) = recorded(true, None);
        output.rumble(level(0x1000, 0)).unwrap();
        reports.recv().unwrap();
        // The writer is held in that write.
        let rested = output.rested();
        assert_eq!(rested.writes(), Writes::Reports);
        drop(output);
        let (said, waited) = mpsc::channel();
        let waiting = {
            let rested = rested.clone();
            std::thread::spawn(move || {
                rested.wait();
                said.send(()).unwrap();
            })
        };
        assert!(!rested.is_done());
        open.send(0).unwrap();
        // The rest, held as it is written.
        let rest = reports.recv().unwrap();
        assert!(is_rest(&rest), "{rest:?}");
        assert!(!rested.is_done(), "not until the rest is written");
        assert!(waited.try_recv().is_err());
        open.send(0).unwrap();
        waited.recv().unwrap();
        assert!(rested.is_done());
        waiting.join().unwrap();
        writer.join().unwrap();
        assert!(reports.try_recv().is_err(), "nothing after the rest");
        // Dropping a handle waits for nothing and changes nothing.
        drop(rested);
        // A pad with no writer is done already.
        let nothing = Rested::already();
        assert_eq!(nothing.writes(), Writes::Nothing);
        assert!(nothing.is_done());
        nothing.wait();
        fn shared<T: Send + Sync>(_: &T) {}
        shared(&nothing);
    }

    /// A write the pad refuses is said at the next thing it is told.
    #[test]
    fn a_refused_write_is_said_next_time() {
        let enodev = rustix::io::Errno::NODEV.raw_os_error();
        let (mut output, writer, reports, _) = recorded(false, Some(enodev));
        output.rumble(level(0x1000, 0)).unwrap();
        reports.recv().unwrap();
        // The refusal is noted just after the write was tried.
        while output.shared.refused.load(Ordering::Relaxed) == 0 {
            std::thread::yield_now();
        }
        let refused = output.rumble(level(0x2000, 0)).unwrap_err();
        assert_eq!(refused.raw_os_error(), Some(enodev));
        drop(output);
        writer.join().unwrap();
    }

    /// Waits until the writer has noted a refusal, just after the write
    /// it refused.
    fn noted(output: &Output) {
        while output.shared.refused.load(Ordering::Relaxed) == 0 {
            std::thread::yield_now();
        }
    }

    /// A write refused for a moment, as by a pad on USB that times out,
    /// is tried again by nothing but the next change, and loses nothing:
    /// that write carries what the refused one asked once, and the games'
    /// settings again. One refused by a pad that has gone is kept nothing.
    #[test]
    fn a_write_refused_for_a_moment_loses_nothing_and_one_gone_is_kept_nothing() {
        let timed_out = rustix::io::Errno::TIMEDOUT.raw_os_error();
        let enodev = rustix::io::Errno::NODEV.raw_os_error();
        let (mut output, writer, reports, open) = recorded(true, None);
        let lets_go = |report: &[u8]| report[2] & 0x08 != 0;
        // The lights set, and the LEDs given back first. They are told
        // while a write before them is still held, here and further on,
        // so that the writer finds the lights and what they ask once
        // together: looking between the two, as it may just after it
        // starts or after a write, it would write the lights first and
        // what they ask once in a report after.
        output.rumble(level(0x0800, 0)).unwrap();
        let before = reports.recv().unwrap();
        assert!(!lets_go(&before) && before[4] == 0x08, "{before:?}");
        let mut lit = lights(0x11);
        lit[2] |= 0x08;
        output.pass(&lit).unwrap();
        open.send(0).unwrap();
        let first = reports.recv().unwrap();
        assert!(lets_go(&first) && first[45] == 0x11, "{first:?}");
        open.send(timed_out).unwrap();
        noted(&output);
        // Not tried again: the next write is the next change's.
        let refused = output.rumble(level(0x1000, 0)).unwrap_err();
        assert_eq!(refused.raw_os_error(), Some(timed_out));
        let second = reports.recv().unwrap();
        assert_eq!(second[4], 0x10, "the change's, not one tried again");
        assert!(lets_go(&second) && second[45] == 0x11, "{second:?}");
        open.send(0).unwrap();
        // Taken, nothing of it is carried again.
        output.rumble(level(0x2000, 0)).unwrap();
        let third = reports.recv().unwrap();
        assert!(!lets_go(&third) && third[45] == 0, "{third:?}");

        // The pad has gone.
        let mut lit = lights(0x22);
        lit[2] |= 0x08;
        output.pass(&lit).unwrap();
        open.send(0).unwrap();
        let fourth = reports.recv().unwrap();
        assert!(lets_go(&fourth) && fourth[45] == 0x22, "{fourth:?}");
        open.send(enodev).unwrap();
        noted(&output);
        let refused = output.rumble(level(0x3000, 0)).unwrap_err();
        assert_eq!(refused.raw_os_error(), Some(enodev));
        let fifth = reports.recv().unwrap();
        assert!(!lets_go(&fifth) && fifth[45] == 0, "{fifth:?}");
        open.send(enodev).unwrap();
        drop(output);
        // The rest.
        assert!(is_rest(&reports.recv().unwrap()));
        open.send(enodev).unwrap();
        writer.join().unwrap();
    }

    /// What a pad sent only its level is told, as the writer says it.
    #[derive(PartialEq, Debug)]
    enum Told {
        Level(Level),
        Rest,
        /// What was left with the writer was dropped.
        After,
    }

    /// Stands in for a pad whose every write waits until the test says,
    /// as one another program makes waits for that program to answer.
    struct Stalling {
        told: mpsc::Sender<Told>,
        gate: mpsc::Receiver<()>,
    }

    impl Target for Stalling {
        fn send(&mut self, _: Option<&[u8; GAME_SIZE]>, level: Level, _: Once) -> io::Result<()> {
            self.told.send(Told::Level(level)).unwrap();
            self.gate.recv().unwrap();
            Ok(())
        }

        fn rest(self) {
            self.told.send(Told::Rest).unwrap();
        }
    }

    /// Handed over with the pad, and said to be dropped only once the pad
    /// is said to be at rest.
    struct Left(mpsc::Sender<Told>, Rested);

    impl Drop for Left {
        fn drop(&mut self) {
            assert!(self.1.is_done(), "dropped after the pad is said at rest");
            self.0.send(Told::After).unwrap();
        }
    }

    /// Stands in for a pad whose writer panics as it writes a level.
    struct Panicking {
        told: mpsc::Sender<(Told, Option<String>)>,
    }

    impl Target for Panicking {
        fn send(&mut self, _: Option<&[u8; GAME_SIZE]>, _: Level, _: Once) -> io::Result<()> {
            panic!("a writer that panics");
        }

        fn rest(self) {
            let thread = std::thread::current().name().map(str::to_string);
            self.told.send((Told::Rest, thread)).unwrap();
        }
    }

    struct LeftOn(mpsc::Sender<(Told, Option<String>)>);

    impl Drop for LeftOn {
        fn drop(&mut self) {
            let thread = std::thread::current().name().map(str::to_string);
            self.0.send((Told::After, thread)).unwrap();
        }
    }

    /// A writer that panics leaves the pad at rest at once, on its own
    /// thread; everything the pad is told after fails; and what is handed
    /// over as the pad is let go is still dropped there.
    #[test]
    fn a_writer_that_panics_says_so_and_still_leaves_the_pad_at_rest() {
        let (told_by, told) = mpsc::channel();
        let target = Panicking {
            told: told_by.clone(),
        };
        let (mut output, writer) = Output::start(target, To::Effect, "pad-rumble").unwrap();
        let rested = output.rested();
        assert_eq!(rested.writes(), Writes::Effect);
        // The writer breaks off as it writes this level, which it may
        // have done by the time the answer to it is looked at: it is
        // taken, or refused already as every level after it is.
        let _ = output.rumble(level(0x1000, 0));
        let writer_name = Some("pad-rumble".to_string());
        assert_eq!(told.recv().unwrap(), (Told::Rest, writer_name.clone()));
        // Said as soon as the rest is tried, the pad not yet let go.
        rested.wait();
        for _ in 0..2 {
            let refused = output.rumble(level(0x2000, 0)).unwrap_err();
            assert!(refused.raw_os_error().is_none(), "{refused}");
            assert_eq!(refused.kind(), io::ErrorKind::Other);
            // Made on the input thread: nothing boxed, as a message is.
            assert!(refused.get_ref().is_none(), "{refused:?}");
            output.rumble(level(0x1000, 0)).unwrap_err();
        }
        output.leave_after(Box::new(LeftOn(told_by)));
        drop(output);
        assert_eq!(told.recv().unwrap(), (Told::After, writer_name));
        writer.join().unwrap();
    }

    /// While a pad's write waits, whoever tells it a level, or drops it,
    /// goes on at once: the newest level is sent once the write is let
    /// go, then the pad is left at rest and said to be, and only then is
    /// what was left with the writer dropped.
    #[test]
    fn a_pad_whose_write_waits_holds_nobody_who_tells_it_or_drops_it() {
        let (told_by, told) = mpsc::channel();
        let (open, gate) = mpsc::channel();
        let target = Stalling {
            told: told_by.clone(),
            gate,
        };
        let (mut output, writer) = Output::start(target, To::Effect, "pad-rumble").unwrap();
        assert!(!output.is_raw());
        output.rumble(level(0x1000, 0)).unwrap();
        assert_eq!(told.recv().unwrap(), Told::Level(level(0x1000, 0)));
        // The writer is held in that write.
        output.rumble(level(0x2000, 0)).unwrap();
        output.rumble(level(0x3000, 0x3000)).unwrap();
        // Nothing for a pad that is sent only its level.
        output.pass(&lights(0x11)).unwrap();
        output.leave_after(Box::new(Left(told_by, output.rested())));
        drop(output);
        assert!(told.try_recv().is_err(), "{:?}", told.try_recv());
        open.send(()).unwrap();
        assert_eq!(told.recv().unwrap(), Told::Level(level(0x3000, 0x3000)));
        open.send(()).unwrap();
        assert_eq!(told.recv().unwrap(), Told::Rest);
        assert_eq!(told.recv().unwrap(), Told::After);
        writer.join().unwrap();
        assert!(told.try_recv().is_err(), "nothing after");
    }

    /// What a Steam Controller's node was written.
    #[derive(Clone, PartialEq, Debug)]
    enum Steam {
        Output(Vec<u8>),
        Feature(Vec<u8>),
    }

    /// Stands in for a Steam Controller's raw node: says each write, and
    /// refuses each with `refuse`, if set, as a node whose pad has gone
    /// refuses them with `ENODEV`.
    struct SteamRecorder {
        written: mpsc::Sender<Steam>,
        refuse: Arc<AtomicI32>,
        /// When its last write returned, by the test's clock: as it was
        /// made, before any time the test gives, unless the test says.
        ended: Arc<Mutex<Instant>>,
    }

    impl SteamRecorder {
        fn answer(&self) -> io::Result<()> {
            match self.refuse.load(Ordering::SeqCst) {
                0 => Ok(()),
                errno => Err(io::Error::from_raw_os_error(errno)),
            }
        }
    }

    impl SteamOut for SteamRecorder {
        fn output(&mut self, report: &[u8]) -> io::Result<()> {
            self.written.send(Steam::Output(report.to_vec())).unwrap();
            self.answer()
        }

        fn feature(&mut self, report: &[u8]) -> io::Result<()> {
            self.written.send(Steam::Feature(report.to_vec())).unwrap();
            self.answer()
        }

        fn ended(&self) -> Instant {
            *self.ended.lock().unwrap()
        }
    }

    fn steam_recorder() -> (SteamRecorder, mpsc::Receiver<Steam>, Arc<AtomicI32>) {
        let (recorder, steam, refuse, _) = clocked_recorder();
        (recorder, steam, refuse)
    }

    /// A recorder, and the time its writes return at, for the test to set.
    fn clocked_recorder() -> (
        SteamRecorder,
        mpsc::Receiver<Steam>,
        Arc<AtomicI32>,
        Arc<Mutex<Instant>>,
    ) {
        let (written, steam) = mpsc::channel();
        let refuse = Arc::new(AtomicI32::new(0));
        let ended = Arc::new(Mutex::new(Instant::now()));
        let recorder = SteamRecorder {
            written,
            refuse: Arc::clone(&refuse),
            ended: Arc::clone(&ended),
        };
        (recorder, steam, refuse, ended)
    }

    /// What the pad is asked as it is taken, in order.
    fn taken_over() -> [Steam; 2] {
        steam::take_over().map(|request| Steam::Feature(request.to_vec()))
    }

    /// The next two things written.
    fn next_two(written: &mpsc::Receiver<Steam>) -> [Steam; 2] {
        [written.try_recv().unwrap(), written.try_recv().unwrap()]
    }

    fn rumbled(level: Level) -> Steam {
        Steam::Output(steam::rumble(level).to_vec())
    }

    /// By the pad's own clock, as the writer's is read: lizard mode off
    /// once, at once, and never again; a level written as it changes and
    /// again every interval of its own while it isn't at rest; at rest,
    /// written once and nothing due at all.
    #[test]
    fn a_steam_controller_s_node_is_taken_out_of_lizard_mode_once_and_its_rumble_kept_going() {
        let (recorder, written, _) = steam_recorder();
        let start = Instant::now();
        let at = |ms: u64| start + std::time::Duration::from_millis(ms);
        let mut node = SteamNode::new(recorder, start);
        assert_eq!(node.due(), Some(start), "lizard mode off at once");
        node.keep_up(start);
        assert_eq!(next_two(&written), taken_over());
        assert_eq!(node.due(), None, "and nothing after");
        node.keep_up(at(60_000));
        assert!(written.try_recv().is_err());

        let on = level(0x8000, 0x4000);
        node.rumble_at(on, at(1000)).unwrap();
        assert_eq!(written.try_recv().unwrap(), rumbled(on));
        assert_eq!(node.due(), Some(at(1040)));
        node.rumble_at(on, at(1010)).unwrap();
        assert!(written.try_recv().is_err(), "the same level is nothing new");
        node.keep_up(at(1040));
        assert_eq!(written.try_recv().unwrap(), rumbled(on));
        assert_eq!(node.due(), Some(at(1080)));
        // A change is written at once, and due again from then.
        let other = level(0x1000, 0);
        node.rumble_at(other, at(1050)).unwrap();
        assert_eq!(written.try_recv().unwrap(), rumbled(other));
        assert_eq!(node.due(), Some(at(1090)));
        // At rest: once, and nothing is due.
        node.rumble_at(Level::default(), at(1060)).unwrap();
        assert_eq!(written.try_recv().unwrap(), rumbled(Level::default()));
        assert_eq!(node.due(), None);
        node.keep_up(at(60_000));
        assert!(written.try_recv().is_err());

        // Let go, the motors are stopped, whatever they were at.
        node.rest();
        assert_eq!(written.try_recv().unwrap(), rumbled(Level::default()));
        assert!(written.try_recv().is_err());
    }

    /// A level sent before the pad is taken out of lizard mode is written
    /// at once, and the writer looks next at the sooner of what is due:
    /// the level again, while that comes first, and then the take-over,
    /// the level still kept going after it.
    #[test]
    fn a_level_sent_before_the_take_over_is_kept_going_beside_it() {
        let (recorder, written, _) = steam_recorder();
        let start = Instant::now();
        let at = |ms: u64| start + std::time::Duration::from_millis(ms);
        let mut node = SteamNode::new(recorder, at(60));
        let on = level(0x8000, 0x4000);
        node.rumble_at(on, start).unwrap();
        assert_eq!(written.try_recv().unwrap(), rumbled(on));
        assert_eq!(node.due(), Some(at(40)), "the level again, first");
        node.keep_up(at(40));
        assert_eq!(written.try_recv().unwrap(), rumbled(on));
        assert!(written.try_recv().is_err(), "the take-over isn't due yet");
        assert_eq!(node.due(), Some(at(60)), "then the take-over");
        node.keep_up(at(60));
        assert_eq!(next_two(&written), taken_over());
        assert!(written.try_recv().is_err(), "the level isn't due yet");
        assert_eq!(node.due(), Some(at(80)), "and the level after it");
    }

    /// A pad that refuses to be taken out of lizard mode is asked no more
    /// by any clock: it is asked again, from the first request, with the
    /// next level it is sent, and once it takes them never again.
    #[test]
    fn a_steam_controller_that_refuses_is_asked_again_with_its_next_level() {
        let (recorder, written, refuse) = steam_recorder();
        let start = Instant::now();
        let at = |ms: u64| start + std::time::Duration::from_millis(ms);
        let mut node = SteamNode::new(recorder, start);
        refuse.store(rustix::io::Errno::PIPE.raw_os_error(), Ordering::SeqCst);
        node.keep_up(start);
        let [first, _] = taken_over();
        assert_eq!(written.try_recv().unwrap(), first, "the first, refused");
        assert!(written.try_recv().is_err(), "and not the second after it");
        assert_eq!(node.due(), None, "no clock asks again");
        node.keep_up(at(60_000));
        assert!(written.try_recv().is_err());

        refuse.store(0, Ordering::SeqCst);
        let on = level(0x8000, 0);
        node.rumble_at(on, at(60_010)).unwrap();
        assert_eq!(next_two(&written), taken_over());
        assert_eq!(written.try_recv().unwrap(), rumbled(on));
        node.rumble_at(Level::default(), at(60_020)).unwrap();
        assert_eq!(written.try_recv().unwrap(), rumbled(Level::default()));
        assert!(written.try_recv().is_err(), "taken, it is asked no more");
    }

    /// A write refused for a moment is tried again when next due; a pad
    /// that has gone is written nothing more, its node refusing all.
    #[test]
    fn a_steam_controller_that_has_gone_is_written_nothing_more() {
        let (recorder, written, refuse) = steam_recorder();
        let start = Instant::now();
        let at = |ms: u64| start + std::time::Duration::from_millis(ms);
        let mut node = SteamNode::new(recorder, start);
        node.keep_up(start);
        assert_eq!(next_two(&written), taken_over());
        refuse.store(rustix::io::Errno::TIMEDOUT.raw_os_error(), Ordering::SeqCst);
        let on = level(0x8000, 0);
        let refused = node.rumble_at(on, at(10)).unwrap_err();
        assert_eq!(
            refused.raw_os_error(),
            Some(rustix::io::Errno::TIMEDOUT.raw_os_error())
        );
        assert_eq!(written.try_recv().unwrap(), rumbled(on));
        assert_eq!(node.due(), Some(at(50)), "tried again when due");

        refuse.store(rustix::io::Errno::NODEV.raw_os_error(), Ordering::SeqCst);
        node.keep_up(at(50));
        assert_eq!(written.try_recv().unwrap(), rumbled(on));
        assert_eq!(node.due(), None, "nothing is due for a pad gone");
        node.rest();
        assert!(written.try_recv().is_err(), "nor is its rest written");
    }

    /// The writer itself: lizard mode off as it starts, with nothing told;
    /// a level, and the same level again, unbidden, while it runs; once at
    /// rest, nothing more; the motors stopped as it is let go; and nothing
    /// a game sets beyond rumble.
    #[test]
    fn a_steam_controller_s_writer_writes_what_its_protocol_asks_unbidden() {
        let (recorder, written, _) = steam_recorder();
        let target = SteamNode::new(recorder, Instant::now());
        let (mut output, writer) = Output::start(target, To::Steam, "pad-output").unwrap();
        assert!(output.is_raw() && !output.takes_reports());
        assert_eq!(output.rested().writes(), Writes::Reports);
        assert_eq!(
            [written.recv().unwrap(), written.recv().unwrap()],
            taken_over()
        );

        output.pass(&lights(0x11)).unwrap();
        let on = level(0x8000, 0x4000);
        output.rumble(on).unwrap();
        assert_eq!(written.recv().unwrap(), rumbled(on));
        // Again, and again: the writer's own, told nothing new.
        assert_eq!(written.recv().unwrap(), rumbled(on));
        assert_eq!(written.recv().unwrap(), rumbled(on));
        output.rumble(Level::default()).unwrap();
        // Whatever was due just before is the level that ran; then the
        // rest, once.
        let mut stopped = written.recv().unwrap();
        while stopped == rumbled(on) {
            stopped = written.recv().unwrap();
        }
        assert_eq!(stopped, rumbled(Level::default()));
        // At rest, nothing is due; a writer that went on rumbling would
        // have written by now.
        assert!(
            written
                .recv_timeout(std::time::Duration::from_millis(200))
                .is_err()
        );
        drop(output);
        writer.join().unwrap();
        let rest: Vec<Steam> = written.try_iter().collect();
        assert_eq!(rest, [rumbled(Level::default())]);
    }

    /// What a pad whose protocol asks for writes of its own was told.
    #[derive(PartialEq, Debug)]
    enum Done {
        Sent(Level),
        KeptUp,
    }

    /// Stands in for such a pad: something falls due as its first level
    /// is being written, which is held until the test lets it finish.
    struct Due {
        told: mpsc::Sender<Done>,
        gate: mpsc::Receiver<()>,
        due: Option<Instant>,
        sent: bool,
    }

    impl Target for Due {
        fn send(&mut self, _: Option<&[u8; GAME_SIZE]>, level: Level, _: Once) -> io::Result<()> {
            self.told.send(Done::Sent(level)).unwrap();
            if !std::mem::replace(&mut self.sent, true) {
                self.due = Some(Instant::now());
                self.gate.recv().unwrap();
            }
            Ok(())
        }

        fn due(&self) -> Option<Instant> {
            self.due
        }

        fn keep_up(&mut self, _: Instant) {
            self.due = None;
            self.told.send(Done::KeptUp).unwrap();
        }

        fn rest(self) {}
    }

    /// What falls due while a write is under way is written before the
    /// level told meanwhile: levels told faster than they are written
    /// can't put it off.
    #[test]
    fn what_falls_due_goes_before_the_next_change() {
        let (told_by, told) = mpsc::channel();
        let (open, gate) = mpsc::channel();
        let target = Due {
            told: told_by,
            gate,
            due: None,
            sent: false,
        };
        let (mut output, writer) = Output::start(target, To::Steam, "pad-output").unwrap();
        output.rumble(level(0x1000, 0)).unwrap();
        assert_eq!(told.recv().unwrap(), Done::Sent(level(0x1000, 0)));
        // The writer is held in that write, with something due.
        output.rumble(level(0x2000, 0)).unwrap();
        open.send(()).unwrap();
        assert_eq!(told.recv().unwrap(), Done::KeptUp);
        assert_eq!(told.recv().unwrap(), Done::Sent(level(0x2000, 0)));
        drop(output);
        writer.join().unwrap();
    }

    /// The haptic reports that come for a Steam Controller are written as
    /// they came, whole and in order, each time the writer looks; where
    /// more wait than the writer keeps, the newest are written and the
    /// oldest let go; and a pad that has gone is written none.
    #[test]
    fn a_steam_controller_s_haptic_reports_are_written_in_order_the_newest_kept() {
        let (recorder, written, refuse) = steam_recorder();
        let (unbound, haptics) = queue::queue(HAPTICS_WAITING);
        let sender = unbound.to(std::thread::current());
        let mut node = SteamNode::new(recorder, Instant::now()).with_haptics(haptics);
        let report = |number: u8| Haptic::of(&[0x81, number, 0, 0, 0, 0, 0, 0]).unwrap();
        node.drain();
        assert!(written.try_recv().is_err(), "nothing waits");

        let sound = Haptic::of(&[0x87; 64]).unwrap();
        sender.send(report(1)).unwrap();
        sender.send(sound).unwrap();
        node.drain();
        assert_eq!(
            written.try_recv().unwrap(),
            Steam::Output(report(1).as_bytes().to_vec())
        );
        assert_eq!(written.try_recv().unwrap(), Steam::Output(vec![0x87; 64]));
        assert!(written.try_recv().is_err());

        // More than the writer keeps: the newest, in their order.
        let many = u8::try_from(HAPTICS_WRITTEN + 4).unwrap();
        for number in 0..many {
            sender.send(report(number)).unwrap();
        }
        node.drain();
        let wrote: Vec<Steam> = written.try_iter().collect();
        let newest: Vec<Steam> = (4..many)
            .map(|number| Steam::Output(report(number).as_bytes().to_vec()))
            .collect();
        assert_eq!(wrote, newest);

        // Past what can wait, the sender is refused and never waits.
        for _ in 0..HAPTICS_WAITING {
            sender.send(report(0)).unwrap();
        }
        assert!(sender.send(report(1)).is_err());
        node.drain();
        assert_eq!(written.try_iter().count(), HAPTICS_WRITTEN);

        // Gone: the first write says so, and nothing follows it.
        refuse.store(rustix::io::Errno::NODEV.raw_os_error(), Ordering::SeqCst);
        sender.send(report(1)).unwrap();
        sender.send(report(2)).unwrap();
        node.drain();
        assert_eq!(written.try_iter().count(), 1);
    }

    /// By the pad's own clock: a rumble report the pad was slow to take
    /// is followed by a whole interval from when it returned, not by
    /// another at once.
    #[test]
    fn the_next_rumble_is_counted_from_when_the_last_returned() {
        let (recorder, written, _, ended) = clocked_recorder();
        let start = Instant::now();
        let at = |ms: u64| start + std::time::Duration::from_millis(ms);
        let mut node = SteamNode::new(recorder, start);
        node.keep_up(start);
        assert_eq!(next_two(&written), taken_over());
        // A rumble report that takes 100 ms is due 40 ms after it returns.
        *ended.lock().unwrap() = at(5100);
        node.rumble_at(level(0x8000, 0), at(5000)).unwrap();
        assert_eq!(written.try_recv().unwrap(), rumbled(level(0x8000, 0)));
        assert_eq!(node.due(), Some(at(5140)));
    }
}
