//! The audio of the running setups: each virtual pad's sink and source in
//! PipeWire, linked to the pads its setup joins it to.
//!
//! The reactor says what is wanted, whole, whenever that changes, and a
//! thread of its own keeps PipeWire that way, saying back whether it can
//! and which pads have a sound card. It connects only while a setup wants
//! audio. PipeWire carries the sound from node to node by itself: no
//! sample passes through the daemon.
//!
//! Nothing here waits on a clock. PipeWire going is an event of the
//! connection, and its return one of its socket's directory.

mod carry;
mod client;
mod felt;
mod heard;
mod plugins;
mod route;
#[cfg(test)]
mod tests;
mod tone;

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::io;
use std::mem::MaybeUninit;
use std::os::fd::OwnedFd;
use std::os::unix::ffi::OsStrExt;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::JoinHandle;

use rustix::event::{EventfdFlags, PollFd, PollFlags, eventfd, poll};
use rustix::fs::inotify::{self, CreateFlags, WatchFlags};
use tokio::sync::mpsc::UnboundedSender;
use tracing::{error, info, warn};

use crate::hotplug::Seen;
use client::{Ended, Session};

pub(crate) use carry::{Feed, Plays};
pub(crate) use plugins::point_at_plugins;
pub(crate) use route::{Voice, Wanted};
pub(crate) use tone::{Into as Tone, Turn, Turns};

/// Where the thread looks for what isn't its own.
#[derive(Debug)]
struct Machine {
    /// Where PipeWire's server listens.
    server: PathBuf,
    /// Where PipeWire's PulseAudio server does.
    sound_server: PathBuf,
    /// Where the kernel's devices are: `/sys`, but in a test.
    sysfs: PathBuf,
    #[cfg(test)]
    rigged: tests::Rigged,
}

/// How the audio is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Said {
    /// No setup wants any.
    Idle,
    /// PipeWire is there.
    On {
        /// Whether each pad wanted has a sound card, by id: a pad that
        /// isn't here hasn't been looked at.
        cards: BTreeMap<String, bool>,
    },
    /// There is none, and why.
    Off(String),
}

/// What the reactor wants of the thread.
#[derive(Debug, Default)]
struct Asked {
    wanted: Wanted,
    /// Whether the thread hasn't taken it yet.
    fresh: bool,
    stop: bool,
}

/// Where the reactor leaves what it wants, and wakes the thread.
#[derive(Debug)]
struct Inbox {
    asked: Mutex<Asked>,
    wake: OwnedFd,
}

impl Inbox {
    fn new() -> io::Result<Self> {
        Ok(Self {
            asked: Mutex::default(),
            wake: eventfd(0, EventfdFlags::CLOEXEC | EventfdFlags::NONBLOCK)?,
        })
    }

    fn change(&self, change: impl FnOnce(&mut Asked)) {
        change(&mut self.asked.lock().unwrap_or_else(PoisonError::into_inner));
        // Full only if it has been written to without end and never
        // read, and then it wakes the thread all the same.
        let _ = rustix::io::write(&self.wake, &1u64.to_ne_bytes());
    }

    /// What is wanted now, where that is new: none of it, once the
    /// thread is to stop.
    fn take(&self) -> Option<Option<Wanted>> {
        let mut asked = self.asked.lock().unwrap_or_else(PoisonError::into_inner);
        if asked.stop {
            return Some(None);
        }
        std::mem::take(&mut asked.fresh).then(|| Some(asked.wanted.clone()))
    }

    /// What is wanted now, new or not, or none once the thread is to
    /// stop. It is left to be taken.
    fn wanted(&self) -> Option<Wanted> {
        let mut asked = self.asked.lock().unwrap_or_else(PoisonError::into_inner);
        asked.fresh = true;
        (!asked.stop).then(|| asked.wanted.clone())
    }

    /// The descriptor that becomes readable as something is asked.
    fn wake(&self) -> io::Result<OwnedFd> {
        self.wake.try_clone()
    }

    /// Sleeps until something is asked, or `server` may be back.
    fn sleep(&self, server: Option<&ServerWatch>) -> io::Result<()> {
        loop {
            let mut fds = vec![PollFd::new(&self.wake, PollFlags::IN)];
            fds.extend(server.map(|server| PollFd::new(&server.inotify, PollFlags::IN)));
            match poll(&mut fds, None) {
                Ok(_) => {}
                Err(rustix::io::Errno::INTR) => continue,
                Err(error) => return Err(error.into()),
            }
            let woken = !fds[0].revents().is_empty();
            if woken {
                let _ = rustix::io::read(&self.wake, &mut [0u8; 8]);
            }
            if woken || server.is_some_and(ServerWatch::heard) {
                return Ok(());
            }
        }
    }
}

/// Hears PipeWire's server make its socket.
#[derive(Debug)]
struct ServerWatch {
    inotify: OwnedFd,
    name: OsString,
}

impl ServerWatch {
    /// Watches the directory of `socket`.
    fn new(socket: &Path) -> io::Result<Self> {
        let (Some(dir), Some(name)) = (socket.parent(), socket.file_name()) else {
            return Err(io::Error::from(io::ErrorKind::InvalidInput));
        };
        let inotify = inotify::init(CreateFlags::CLOEXEC | CreateFlags::NONBLOCK)?;
        let flags = WatchFlags::CREATE | WatchFlags::MOVED_TO | WatchFlags::ATTRIB;
        inotify::add_watch(&inotify, dir, flags)?;
        Ok(Self {
            inotify,
            name: name.to_os_string(),
        })
    }

    /// Reads what the kernel has queued, and returns whether the server
    /// may be there where it wasn't. The socket takes connections a
    /// moment after its file is made, and a connection made between the
    /// two is refused; but the server makes a second socket after that,
    /// named as the first with `-manager` after it, so any file whose name
    /// begins as the socket's counts.
    fn heard(&self) -> bool {
        let mut heard = false;
        let mut buffer = [MaybeUninit::uninit(); 4096];
        let mut events = inotify::Reader::new(&self.inotify, &mut buffer);
        loop {
            match events.next() {
                Ok(event) => {
                    heard |= event.events().contains(inotify::ReadFlags::QUEUE_OVERFLOW)
                        || event
                            .file_name()
                            .is_some_and(|name| name.to_bytes().starts_with(self.name.as_bytes()));
                }
                Err(rustix::io::Errno::INTR) => {}
                Err(_) => return heard,
            }
        }
    }
}

/// Where PipeWire's server listens for this user, as its own clients look
/// for it: by `remote`, a name or a path, in `runtime`, the directory of
/// the user's session.
fn server_socket(remote: Option<OsString>, runtime: Option<OsString>) -> Option<PathBuf> {
    let set = |value: Option<OsString>| value.filter(|value| !value.is_empty());
    let remote = PathBuf::from(set(remote).unwrap_or_else(|| "pipewire-0".into()));
    if remote.is_absolute() {
        return Some(remote);
    }
    Some(PathBuf::from(set(runtime)?).join(remote))
}

/// [`server_socket`] by the environment.
pub(crate) fn server_for_user() -> Option<PathBuf> {
    let set = |name: &str| std::env::var_os(name).filter(|value| !value.is_empty());
    server_socket(
        set("PIPEWIRE_REMOTE"),
        set("PIPEWIRE_RUNTIME_DIR").or_else(|| set("XDG_RUNTIME_DIR")),
    )
}

/// Where PipeWire's PulseAudio server listens for this user: where
/// `PULSE_SERVER` names a socket, and else in the directory of the user's
/// session, as PipeWire's own `server` is.
fn sound_server_for_user(server: &Path) -> PathBuf {
    let named = std::env::var("PULSE_SERVER").ok();
    if let Some(named) = named
        .as_deref()
        .and_then(|named| named.strip_prefix("unix:"))
    {
        return PathBuf::from(named);
    }
    let runtime = std::env::var_os("XDG_RUNTIME_DIR").filter(|dir| !dir.is_empty());
    let runtime = runtime.map(PathBuf::from);
    let beside = || server.parent().map(Path::to_path_buf).unwrap_or_default();
    runtime.unwrap_or_else(beside).join("pulse/native")
}

/// What a panic said.
fn message(panic: &(dyn std::any::Any + Send)) -> String {
    panic
        .downcast_ref::<&str>()
        .map(ToString::to_string)
        .or_else(|| panic.downcast_ref::<String>().cloned())
        .unwrap_or_else(|| "it didn't say why".to_string())
}

/// One session from its opening to its closing, with a panic anywhere in
/// it caught: the client is young, and one in it would otherwise end the
/// audio without a word.
fn session(machine: &Machine, inbox: &Inbox, say: &mut dyn FnMut(Said)) -> Result<Ended, String> {
    // Kept outside what is caught, so that nothing of the client's is
    // dropped while a panic unwinds: a second one there would end the
    // daemon.
    let mut open = None;
    let ended = catch_unwind(AssertUnwindSafe(|| {
        pipewire_native::init();
        match Session::open(machine, inbox) {
            Ok(session) => open.insert(session).run(inbox, say),
            Err(error) => Ended::Unreached(error.to_string()),
        }
    }));
    let closed = catch_unwind(AssertUnwindSafe(|| {
        if let Some(session) = open {
            session.close();
        }
    }));
    match (ended, closed) {
        (Ok(ended), Ok(())) => Ok(ended),
        (Err(panic), _) | (_, Err(panic)) => Err(message(&*panic)),
    }
}

/// Keeps PipeWire as it is wanted, until told to stop.
fn keep(machine: &Machine, inbox: &Inbox, say: &mut dyn FnMut(Said)) -> io::Result<()> {
    // The attempt the client last failed at.
    let mut failed = None;
    loop {
        let Some(wanted) = inbox.wanted() else {
            return Ok(());
        };
        if wanted.voices.is_empty() {
            say(Said::Idle);
            inbox.sleep(None)?;
            continue;
        }
        if failed == Some(wanted.attempt) {
            inbox.sleep(None)?;
            continue;
        }
        // Before the server is looked for, so that one that comes just
        // after is heard.
        let watch = ServerWatch::new(&machine.server)
            .inspect_err(|error| {
                warn!(socket = %machine.server.display(), %error, "PipeWire's socket can't be watched for; it is looked for again only when a setup changes");
            })
            .ok();
        match session(machine, inbox, say) {
            Ok(Ended::Told) => {}
            Ok(Ended::Lost(why)) => {
                info!(why, "PipeWire went away");
                say(Said::Off("PipeWire went away".to_string()));
            }
            Ok(Ended::Unreached(why)) => {
                say(Said::Off(format!("PipeWire can't be reached: {why}")));
                inbox.sleep(watch.as_ref())?;
            }
            Err(panic) => {
                error!(
                    panic,
                    "the PipeWire client failed; audio is off until a setup with audio starts or changes"
                );
                say(Said::Off(format!("the PipeWire client failed: {panic}")));
                failed = Some(wanted.attempt);
            }
        }
    }
}

/// Plays the tone a pad is told by on a pad that is fed, at its `turn`,
/// which takes no server, and waits for none of it.
pub(crate) fn feed_tone(feed: Feed, turn: Arc<Turn>) {
    if let Err(error) = tone::play(Tone::Feed(feed, turn), PathBuf::new(), PathBuf::new()) {
        warn!(%error, "no thread could be started to play a tone");
    }
}

/// The running audio thread.
#[must_use = "dropping it ends the audio, and takes every virtual pad's sink and source away"]
#[derive(Debug)]
pub(crate) struct AudioThread {
    inbox: Arc<Inbox>,
    thread: Option<JoinHandle<()>>,
    /// Where PipeWire's PulseAudio server listens, and where the kernel's
    /// devices are: what a tone is played by.
    sound_server: PathBuf,
    sysfs: PathBuf,
}

impl AudioThread {
    /// Starts it, for the user's own server, which listens at `server`.
    /// What it says goes to `seen`, each time it changes.
    pub(crate) fn start(server: PathBuf, seen: UnboundedSender<Seen>) -> io::Result<Self> {
        let sound_server = sound_server_for_user(&server);
        Self::on(Self::machine(server, sound_server), seen, None)
    }

    /// Starts it, for the server of a stream's session, which listens at
    /// `server`: what it says goes to `seen` with that socket. What a sink
    /// of it plays is carried from the session's own PulseAudio server,
    /// beside it, as Moonshine runs both in the session's folder.
    pub(crate) fn for_stream(server: PathBuf, seen: UnboundedSender<Seen>) -> io::Result<Self> {
        let beside = server.parent().map(Path::to_path_buf).unwrap_or_default();
        let sound_server = beside.join("pulse/native");
        Self::on(
            Self::machine(server.clone(), sound_server),
            seen,
            Some(server),
        )
    }

    fn machine(server: PathBuf, sound_server: PathBuf) -> Machine {
        Machine {
            server,
            sound_server,
            sysfs: PathBuf::from("/sys"),
            #[cfg(test)]
            rigged: tests::Rigged::default(),
        }
    }

    /// Starts it on `machine`; what it says is said with `stream`, the
    /// socket of the stream's session's server it serves, if it does.
    fn on(
        machine: Machine,
        seen: UnboundedSender<Seen>,
        stream: Option<PathBuf>,
    ) -> io::Result<Self> {
        let inbox = Arc::new(Inbox::new()?);
        let asked = Arc::clone(&inbox);
        let (sound_server, sysfs) = (machine.sound_server.clone(), machine.sysfs.clone());
        let thread = std::thread::Builder::new()
            .name("audio".into())
            .spawn(move || {
                let mut last = Said::Idle;
                let mut say = |said: Said| {
                    if said != last {
                        last = said.clone();
                        let _ = seen.send(Seen::Audio(stream.clone(), said));
                    }
                };
                if let Err(error) = keep(&machine, &asked, &mut say) {
                    error!(%error, "the audio thread can't go on");
                    say(Said::Off(error.to_string()));
                }
            })?;
        Ok(Self {
            inbox,
            thread: Some(thread),
            sound_server,
            sysfs,
        })
    }

    /// Plays the tone a pad is told by where `into` says, and waits for
    /// none of it: one that can't be played is said in the log.
    pub(crate) fn tone(&self, into: Tone) {
        if let Err(error) = tone::play(into, self.sound_server.clone(), self.sysfs.clone()) {
            warn!(%error, "no thread could be started to play a tone");
        }
    }

    /// What is wanted from now on, whole.
    pub(crate) fn want(&self, wanted: Wanted) {
        self.inbox.change(|asked| {
            asked.wanted = wanted;
            asked.fresh = true;
        });
    }
}

impl Drop for AudioThread {
    fn drop(&mut self) {
        self.inbox.change(|asked| asked.stop = true);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}
