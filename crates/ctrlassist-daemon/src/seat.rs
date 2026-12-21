//! Hearing a seat change hands, so that the daemon asks again which pads
//! its user may open.
//!
//! logind gives a seat's devices to the user of the session in front of
//! it: it sets the ACL on each node as that session comes to the front
//! and takes it off as another does, and udev reports nothing of either.
//! So a pad closed to the daemon's user as it connected, as to a daemon
//! started before its user was at the seat, opens with no event of the
//! pad's to say so. What says so is logind's own record of its seats,
//! which changes after the ACLs are set, and which systemd's login
//! library watches without a D-Bus connection.
//!
//! uinput and uhid, through which virtual pads are made, are the seat's
//! too, and logind may set their ACLs after it has written that record:
//! a change of either node's mode or ACL, which inotify hears on `/dev`,
//! is taken as a seat changing hands as well.
//!
//! The watch has a thread of its own, which sleeps until logind or the
//! daemon has something for it.

#![expect(
    unsafe_code,
    reason = "systemd's login library is C; each call is one operation with its contract stated"
)]

use std::ffi::{c_char, c_int};
use std::io;
use std::mem::MaybeUninit;
use std::os::fd::{AsFd, BorrowedFd, OwnedFd};
use std::thread::JoinHandle;

use rustix::event::{EventfdFlags, PollFd, PollFlags, eventfd, poll};
use rustix::fs::inotify::{self, CreateFlags, ReadFlags, WatchFlags};
use tokio::sync::mpsc::UnboundedSender;
use tracing::warn;

use crate::hotplug::Seen;

/// The login library's monitor, which only it looks inside.
#[repr(C)]
struct Opaque {
    _private: [u8; 0],
}

#[link(name = "systemd")]
unsafe extern "C" {
    fn sd_login_monitor_new(category: *const c_char, monitor: *mut *mut Opaque) -> c_int;
    fn sd_login_monitor_unref(monitor: *mut Opaque) -> *mut Opaque;
    fn sd_login_monitor_flush(monitor: *mut Opaque) -> c_int;
    fn sd_login_monitor_get_fd(monitor: *mut Opaque) -> c_int;
}

/// A monitor of logind's seats, freed when dropped.
struct Monitor(*mut Opaque);

// SAFETY: the monitor is a descriptor and nothing shared; it is made on
// one thread and used and dropped on another, never by two at once.
unsafe impl Send for Monitor {}

impl Monitor {
    fn new() -> io::Result<Self> {
        let mut monitor = std::ptr::null_mut();
        // SAFETY: the category is a NUL-terminated string, and the monitor
        // is written only on success, which a result of zero or more says.
        let result = unsafe { sd_login_monitor_new(c"seat".as_ptr(), &raw mut monitor) };
        if result < 0 || monitor.is_null() {
            return Err(io::Error::from_raw_os_error(-result));
        }
        Ok(Self(monitor))
    }

    /// The descriptor that reads ready when a seat has changed. It is
    /// the monitor's, and lives as long as the monitor does.
    fn fd(&self) -> io::Result<BorrowedFd<'_>> {
        // SAFETY: the monitor is one this type made and hasn't freed.
        let fd = unsafe { sd_login_monitor_get_fd(self.0) };
        if fd < 0 {
            return Err(io::Error::from_raw_os_error(-fd));
        }
        // SAFETY: the library returned an open descriptor of the
        // monitor's own, which stays open until the monitor is freed,
        // and the borrow doesn't outlive `self`.
        Ok(unsafe { BorrowedFd::borrow_raw(fd) })
    }

    /// Takes what the descriptor read ready for, so that it does again
    /// only for a later change.
    fn flush(&self) -> io::Result<()> {
        // SAFETY: the monitor is one this type made and hasn't freed.
        let result = unsafe { sd_login_monitor_flush(self.0) };
        if result < 0 {
            return Err(io::Error::from_raw_os_error(-result));
        }
        Ok(())
    }
}

impl Drop for Monitor {
    fn drop(&mut self) {
        // SAFETY: the monitor is one this type made, freed exactly once.
        unsafe { sd_login_monitor_unref(self.0) };
    }
}

/// The folder of the nodes virtual pads are made through, and their names
/// there: the seat gives its user both as it gives them its pads.
const MAKERS: (&str, [&str; 2]) = ("/dev", ["uinput", "uhid"]);

/// A watch on a change of the mode or ACL of some files in one folder. It
/// is the folder that is watched, which anyone may read: a file can be
/// watched only by one who may read it, as the daemon's user may not read
/// uinput or uhid until the seat is theirs.
#[derive(Debug)]
struct Attributes {
    watch: OwnedFd,
    names: Vec<String>,
}

impl Attributes {
    /// Watches the files `names` in the folder `dir`; none where the
    /// folder can't be watched.
    fn new(dir: &str, names: &[&str]) -> Option<Self> {
        let watch = inotify::init(CreateFlags::CLOEXEC | CreateFlags::NONBLOCK).ok()?;
        inotify::add_watch(&watch, dir, WatchFlags::ATTRIB | WatchFlags::ONLYDIR).ok()?;
        Some(Self {
            watch,
            names: names.iter().map(|name| (*name).to_string()).collect(),
        })
    }

    /// Takes what the watch read ready for: whether any of it was of one
    /// of the files, or events were lost.
    fn changed(&self) -> io::Result<bool> {
        let mut changed = false;
        let mut buffer = [MaybeUninit::uninit(); 4096];
        let mut events = inotify::Reader::new(&self.watch, &mut buffer);
        loop {
            match events.next() {
                Ok(event) => {
                    let named = event.file_name().is_some_and(|name| {
                        self.names
                            .iter()
                            .any(|ours| name.to_bytes() == ours.as_bytes())
                    });
                    changed |= named || event.events().contains(ReadFlags::QUEUE_OVERFLOW);
                }
                // Never interrupted: the read doesn't block.
                Err(rustix::io::Errno::WOULDBLOCK) => return Ok(changed),
                Err(error) => return Err(error.into()),
            }
        }
    }
}

/// The running watch on logind's seats.
#[must_use = "dropping the watch stops it, and a seat changing hands is no longer heard"]
#[derive(Debug)]
pub(crate) struct SeatWatch {
    wake: OwnedFd,
    thread: Option<JoinHandle<()>>,
}

impl SeatWatch {
    /// Starts watching logind's seats, and says each change to `seen`.
    /// The watch is in place once this returns.
    pub(crate) fn start(seen: UnboundedSender<Seen>) -> io::Result<Self> {
        Self::watching(seen, MAKERS.0, &MAKERS.1)
    }

    /// Starts watching logind's seats and the files `makers` of the
    /// folder `dir` as uinput and uhid are watched.
    fn watching(seen: UnboundedSender<Seen>, dir: &str, makers: &[&str]) -> io::Result<Self> {
        let monitor = Monitor::new()?;
        monitor.fd()?;
        let wake = eventfd(0, EventfdFlags::CLOEXEC | EventfdFlags::NONBLOCK)?;
        let stop = wake.try_clone()?;
        let mut makers = Attributes::new(dir, makers);
        let thread = std::thread::Builder::new()
            .name("seats".into())
            .spawn(move || {
                let gone = |error: io::Error| {
                    warn!(%error, "logind's seats can't be watched any more; a seat changing hands isn't heard");
                };
                loop {
                    let fd = match monitor.fd() {
                        Ok(fd) => fd,
                        Err(error) => return gone(error),
                    };
                    let mut fds = vec![
                        PollFd::new(&fd, PollFlags::IN),
                        PollFd::new(&stop, PollFlags::IN),
                    ];
                    if let Some(makers) = &makers {
                        fds.push(PollFd::new(&makers.watch, PollFlags::IN));
                    }
                    match poll(&mut fds, None) {
                        Ok(_) => {}
                        Err(rustix::io::Errno::INTR) => continue,
                        // Any other stays, and waiting again would spin.
                        Err(error) => return gone(error.into()),
                    }
                    if !fds[1].revents().is_empty() {
                        return;
                    }
                    let seat = !fds[0].revents().is_empty();
                    let ready = fds.get(2).is_some_and(|fd| !fd.revents().is_empty());
                    drop(fds);
                    if seat && let Err(error) = monitor.flush() {
                        return gone(error);
                    }
                    let mut granted = false;
                    if ready && let Some(watch) = &makers {
                        match watch.changed() {
                            Ok(changed) => granted = changed,
                            Err(error) => {
                                warn!(%error, "uinput and uhid can't be watched any more; their being given to this user is heard only as a seat changes hands");
                                makers = None;
                            }
                        }
                    }
                    // Not where only another of the folder's files changed.
                    if (seat || granted) && seen.send(Seen::SeatChanged).is_err() {
                        return;
                    }
                }
            })?;
        Ok(Self {
            wake,
            thread: Some(thread),
        })
    }
}

impl Drop for SeatWatch {
    fn drop(&mut self) {
        let _ = rustix::io::write(self.wake.as_fd(), &1u64.to_ne_bytes());
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use tokio::sync::mpsc::unbounded_channel;

    use super::*;

    /// Whether `watch` reads ready now.
    fn ready(watch: &Attributes) -> bool {
        let mut fds = [PollFd::new(&watch.watch, PollFlags::IN)];
        poll(&mut fds, Some(&rustix::time::Timespec::default())).unwrap() > 0
    }

    /// A change of a watched file's mode is heard, though the file can't
    /// be read, and once taken isn't heard again until the next; another
    /// file of the folder is read past and isn't heard. A folder that
    /// isn't there is no watch.
    #[test]
    fn a_file_s_mode_changing_is_heard_even_unread() {
        use std::fs::{Permissions, set_permissions, write};
        use std::os::unix::fs::PermissionsExt as _;

        let dir = tempfile::tempdir().unwrap();
        let (ours, other) = (dir.path().join("uinput"), dir.path().join("tty"));
        write(&ours, b"").unwrap();
        write(&other, b"").unwrap();
        set_permissions(&ours, Permissions::from_mode(0o000)).unwrap();
        let folder = dir.path().to_str().unwrap();
        assert!(Attributes::new(&format!("{folder}/missing"), &["uinput"]).is_none());

        let watch = Attributes::new(folder, &["uinput", "uhid"]).unwrap();
        assert!(!ready(&watch));
        set_permissions(&other, Permissions::from_mode(0o600)).unwrap();
        assert!(ready(&watch));
        assert!(!watch.changed().unwrap(), "another file's");
        assert!(!ready(&watch));
        set_permissions(&ours, Permissions::from_mode(0o600)).unwrap();
        assert!(ready(&watch));
        assert!(watch.changed().unwrap());
        assert!(!ready(&watch));
    }

    /// Where logind keeps its seats, the watch starts, says nothing of a
    /// seat that hasn't changed, and stops when dropped, its thread with
    /// it. Where there is no logind, as in a build's sandbox, there is
    /// nothing to watch and it says so.
    #[test]
    fn the_watch_starts_and_stops_and_says_nothing_unprompted() {
        let (seen, mut heard) = unbounded_channel();
        if let Some(watch) = started(SeatWatch::start(seen)) {
            assert!(heard.try_recv().is_err());
            drop(watch);
            // Its sender went with its thread.
            assert!(heard.blocking_recv().is_none() || heard.is_closed());
        }
    }

    /// The watch a start gave, or none where there is no logind, as in a
    /// build's sandbox, whose start then can only fail.
    fn started(start: io::Result<SeatWatch>) -> Option<SeatWatch> {
        let logind = std::path::Path::new("/run/systemd/seats").exists();
        start.inspect_err(|error| assert!(!logind, "{error}")).ok()
    }

    /// The watch says a watched file's mode changing as a seat changing
    /// hands, and reads past another file's. Where there is no logind
    /// there is no watch, as above.
    #[test]
    fn a_maker_s_mode_changing_is_said_as_a_seat_changing_hands() {
        use std::fs::{Permissions, set_permissions, write};
        use std::os::unix::fs::PermissionsExt as _;

        let dir = tempfile::tempdir().unwrap();
        let (ours, other) = (dir.path().join("uinput"), dir.path().join("tty"));
        write(&ours, b"").unwrap();
        write(&other, b"").unwrap();
        let (seen, mut heard) = unbounded_channel();
        let folder = dir.path().to_str().unwrap();
        if let Some(watch) = started(SeatWatch::watching(seen, folder, &["uinput"])) {
            set_permissions(&other, Permissions::from_mode(0o600)).unwrap();
            set_permissions(&ours, Permissions::from_mode(0o600)).unwrap();
            assert!(matches!(heard.blocking_recv(), Some(Seen::SeatChanged)));
            drop(watch);
            // The other file's change, read no later than ours, said nothing.
            assert!(heard.try_recv().is_err());
        }
    }
}
