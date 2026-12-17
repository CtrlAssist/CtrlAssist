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
//! The watch has a thread of its own, which sleeps until logind or the
//! daemon has something for it.

#![expect(
    unsafe_code,
    reason = "systemd's login library is C; each call is one operation with its contract stated"
)]

use std::ffi::{c_char, c_int};
use std::io;
use std::os::fd::{AsFd, BorrowedFd, OwnedFd};
use std::thread::JoinHandle;

use rustix::event::{EventfdFlags, PollFd, PollFlags, eventfd, poll};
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
        let monitor = Monitor::new()?;
        monitor.fd()?;
        let wake = eventfd(0, EventfdFlags::CLOEXEC | EventfdFlags::NONBLOCK)?;
        let stop = wake.try_clone()?;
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
                    let mut fds = [
                        PollFd::new(&fd, PollFlags::IN),
                        PollFd::new(&stop, PollFlags::IN),
                    ];
                    match poll(&mut fds, None) {
                        Ok(_) => {}
                        Err(rustix::io::Errno::INTR) => continue,
                        // Any other stays, and waiting again would spin.
                        Err(error) => return gone(error.into()),
                    }
                    if !fds[1].revents().is_empty() {
                        return;
                    }
                    if let Err(error) = monitor.flush() {
                        return gone(error);
                    }
                    if seen.send(Seen::SeatChanged).is_err() {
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

    /// Where logind keeps its seats, the watch starts, says nothing of a
    /// seat that hasn't changed, and stops when dropped, its thread with
    /// it. Where there is no logind, as in a build's sandbox, there is
    /// nothing to watch and it says so.
    #[test]
    fn the_watch_starts_and_stops_and_says_nothing_unprompted() {
        let (seen, mut heard) = unbounded_channel();
        match SeatWatch::start(seen) {
            Ok(watch) => {
                assert!(heard.try_recv().is_err());
                drop(watch);
                // Its sender went with its thread.
                assert!(heard.blocking_recv().is_none() || heard.is_closed());
            }
            Err(error) => assert!(
                !std::path::Path::new("/run/systemd/seats").exists(),
                "{error}"
            ),
        }
    }
}
