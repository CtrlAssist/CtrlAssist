//! An inotify watch for a socket's file being created, for a process
//! waiting to connect to that socket: the daemon waiting for the hiding
//! service's, and a client waiting for the daemon's.
//!
//! A socket's file is created when the socket is bound, and nothing
//! else tells a waiting process that it can connect. The watch is
//! therefore on the socket's directory, for the file being created,
//! moved there or touched. systemd touches a socket unit's file once
//! the socket is listening.
//!
//! The directory may not exist yet, such as before a package is
//! installed or before a daemon has first run, and it may be deleted
//! and created again. In that case the nearest existing directory above
//! it is watched for the next directory down being created, and the
//! watch then moves down to that one. Watching never creates anything.
//!
//! This module is only the watch, which never blocks. Its holder waits
//! on its descriptor, with a thread's poll or an async runtime's.

use std::io;
use std::mem::MaybeUninit;
use std::os::fd::{AsFd, AsRawFd, BorrowedFd, OwnedFd, RawFd};
use std::os::unix::ffi::OsStrExt;
use std::path::{Component, Path, PathBuf};

use rustix::fs::inotify::{self, CreateFlags, ReadFlags, WatchFlags};
use tracing::{debug, warn};

/// A watch for a socket's file being created.
#[derive(Debug)]
pub struct SocketWatch {
    inotify: OwnedFd,
    socket: PathBuf,
    /// The watched directory and the id of its watch. The directory is
    /// the socket's own, or the nearest existing one above it. `None`
    /// if no directory could be watched, in which case no event is ever
    /// received.
    dir: Option<(i32, PathBuf)>,
}

/// The outcome of one read of the watch.
#[derive(Debug, Default)]
struct WatchEvents {
    /// Whether the socket may now accept connections where it didn't
    /// before.
    created: bool,
    /// Whether the watch has to be placed again: on the directory
    /// below, which was created; on one above, because the watched one
    /// is gone; or from scratch, because events were lost.
    move_watch: bool,
}

impl SocketWatch {
    /// Creates a watch for the socket at `socket` being created.
    ///
    /// A relative path is resolved against the working directory, as it
    /// is when connecting to the socket. Without that, a bare file name
    /// would have an empty parent directory, which can't be watched.
    ///
    /// A directory that can't be watched is not an error:
    /// [`Self::is_active`] tells whether anything is watched.
    ///
    /// # Errors
    ///
    /// Fails if the kernel can't provide an inotify instance.
    pub fn new(socket: &Path) -> io::Result<Self> {
        let socket = std::path::absolute(socket).unwrap_or_else(|_| socket.to_path_buf());
        let mut watch = Self {
            inotify: inotify::init(CreateFlags::CLOEXEC | CreateFlags::NONBLOCK)?,
            socket,
            dir: None,
        };
        watch.place();
        Ok(watch)
    }

    /// Watches the socket's directory, or the nearest existing
    /// directory above it. Returns whether the socket's file exists
    /// now, because no event reports a file created before the watch
    /// was.
    fn place(&mut self) -> bool {
        loop {
            let there = self.place_once();
            // No event reports a directory that was created after the
            // attempt to watch it and before the one above was watched,
            // nor anything then created in it. Placing the watch again
            // moves it down to that directory.
            if !self.is_next_dir_present() {
                return there;
            }
        }
    }

    /// Returns whether the watch is on a directory above the socket's
    /// own while the next directory down, toward the socket, already
    /// exists.
    fn is_next_dir_present(&self) -> bool {
        let Some((_, watch)) = &self.dir else {
            return false;
        };
        Some(watch.as_path()) != self.socket.parent()
            && self
                .next_down(watch)
                .is_some_and(|name| watch.join(std::ffi::OsStr::from_bytes(name)).is_dir())
    }

    /// Makes one attempt to place the watch, on the socket's directory
    /// or the nearest existing one above it. Returns whether the
    /// socket's file exists now.
    fn place_once(&mut self) -> bool {
        if let Some((watch, _)) = self.dir.take() {
            // This fails if the directory was deleted, because its watch
            // is then already gone.
            let _ = inotify::remove_watch(&self.inotify, watch);
        }
        let own = self.socket.parent();
        let mut dir = own;
        while let Some(at) = dir {
            let mut flags = WatchFlags::CREATE
                | WatchFlags::MOVED_TO
                | WatchFlags::DELETE_SELF
                | WatchFlags::MOVE_SELF
                | WatchFlags::ONLYDIR;
            if Some(at) == own {
                flags |= WatchFlags::ATTRIB;
            }
            match inotify::add_watch(&self.inotify, at, flags) {
                Ok(watch) => {
                    debug!(dir = %at.display(), socket = %self.socket.display(), "watching for a socket");
                    self.dir = Some((watch, at.to_path_buf()));
                    break;
                }
                // The directory doesn't exist yet, so the one above is
                // watched for it being created.
                Err(rustix::io::Errno::NOENT | rustix::io::Errno::NOTDIR) => {}
                // The directory exists but can't be watched, for example
                // for lack of permission or because no watches are left.
                // A watch on the one above would wait for it to be
                // created, which never happens.
                Err(error) => {
                    warn!(dir = %at.display(), socket = %self.socket.display(), %error, "can't watch a directory for a socket; the watch won't report the socket being created later");
                    return self.socket.symlink_metadata().is_ok();
                }
            }
            dir = at.parent();
        }
        if self.dir.is_none() {
            warn!(socket = %self.socket.display(), "can't watch a socket's directory or any above it; the watch won't report the socket being created later");
        }
        self.socket.symlink_metadata().is_ok()
    }

    /// Returns the name of the entry expected to be created next in the
    /// directory `watch`: the socket itself, if that is the socket's
    /// own directory, or otherwise the next directory down toward it.
    fn next_down(&self, watch: &Path) -> Option<&[u8]> {
        let below = self.socket.strip_prefix(watch).ok()?;
        match below.components().next()? {
            Component::Normal(name) => Some(name.as_bytes()),
            _ => None,
        }
    }

    /// Records in `seen` what `event` means for the socket and the
    /// watch.
    fn record_event(&self, event: &inotify::Event<'_>, seen: &mut WatchEvents) {
        let events = event.events();
        if events.contains(ReadFlags::QUEUE_OVERFLOW) {
            // Any event may have been lost, including the one for the
            // socket being created.
            seen.created = true;
            seen.move_watch = true;
            return;
        }
        let Some((watch, dir)) = &self.dir else {
            return;
        };
        // The event is from an earlier watch that has been given up.
        if event.wd() != *watch {
            return;
        }
        if events.intersects(ReadFlags::DELETE_SELF | ReadFlags::MOVE_SELF | ReadFlags::IGNORED) {
            seen.move_watch = true;
            return;
        }
        let Some(name) = event.file_name() else {
            return;
        };
        if self.next_down(dir) != Some(name.to_bytes()) {
            return;
        }
        let own = self.socket.parent() == Some(dir.as_path());
        if own && events.intersects(ReadFlags::CREATE | ReadFlags::MOVED_TO | ReadFlags::ATTRIB) {
            seen.created = true;
        } else if !own && events.intersects(ReadFlags::CREATE | ReadFlags::MOVED_TO) {
            seen.move_watch = true;
        }
    }

    /// Returns whether any directory is watched. If none could be, the
    /// creation of the socket's file is never reported.
    #[must_use]
    pub fn is_active(&self) -> bool {
        self.dir.is_some()
    }

    /// Reads the events the kernel has queued, and moves the watch if
    /// they call for it. Returns whether the socket may now accept
    /// connections where it didn't before, which is the case when:
    ///
    /// - its file was created, moved into place or touched, as systemd
    ///   touches it once the socket is listening;
    /// - its file was found to exist when the watch moved down to its
    ///   directory;
    /// - events were lost.
    ///
    /// Never blocks: the watch's descriptor is readable when there is
    /// something to read.
    ///
    /// # Errors
    ///
    /// Fails if the watch can't be read.
    pub fn read(&mut self) -> io::Result<bool> {
        let mut seen = WatchEvents::default();
        let mut buffer = [MaybeUninit::uninit(); 4096];
        let mut events = inotify::Reader::new(&self.inotify, &mut buffer);
        loop {
            match events.next() {
                Ok(event) => self.record_event(&event, &mut seen),
                Err(rustix::io::Errno::WOULDBLOCK) => break,
                Err(rustix::io::Errno::INTR) => {}
                Err(error) => return Err(error.into()),
            }
        }
        if seen.move_watch {
            seen.created |= self.place();
        }
        Ok(seen.created)
    }
}

impl AsFd for SocketWatch {
    fn as_fd(&self) -> BorrowedFd<'_> {
        self.inotify.as_fd()
    }
}

impl AsRawFd for SocketWatch {
    fn as_raw_fd(&self) -> RawFd {
        self.inotify.as_raw_fd()
    }
}

#[cfg(test)]
mod tests {
    use rustix::event::{PollFd, PollFlags, Timespec, poll};
    use rustix::fs::{AtFlags, CWD, Timestamps, UTIME_NOW, utimensat};
    use rustix::net::{AddressFamily, SocketAddrUnix, SocketType, bind, connect, listen, socket};

    use super::*;

    /// How long a test waits for an event. A test that expects no event
    /// waits for the whole of it, and would miss one that came later.
    const SETTLE: Timespec = Timespec {
        tv_sec: 0,
        tv_nsec: 200_000_000,
    };

    fn a_dir() -> tempfile::TempDir {
        tempfile::Builder::new()
            .prefix("ca")
            .tempdir_in("/tmp")
            .unwrap()
    }

    /// Returns whether the watch reports the socket created, within a
    /// moment.
    fn reports(watch: &mut SocketWatch) -> bool {
        loop {
            let mut fds = [PollFd::new(&watch.inotify, PollFlags::IN)];
            if poll(&mut fds, Some(&SETTLE)).unwrap() == 0 {
                return false;
            }
            if watch.read().unwrap() {
                return true;
            }
        }
    }

    /// Returns a socket that is bound at `path` and not yet listening,
    /// as systemd's is between its bind and its listen.
    fn bound(path: &Path) -> OwnedFd {
        let listener = socket(AddressFamily::UNIX, SocketType::SEQPACKET, None).unwrap();
        bind(&listener, &SocketAddrUnix::new(path).unwrap()).unwrap();
        listener
    }

    fn connects(path: &Path) -> bool {
        let client = socket(AddressFamily::UNIX, SocketType::SEQPACKET, None).unwrap();
        connect(&client, &SocketAddrUnix::new(path).unwrap()).is_ok()
    }

    /// Touches `path`, as systemd does once its socket listens.
    fn touch(path: &Path) {
        let now = Timespec {
            tv_sec: 0,
            tv_nsec: UTIME_NOW,
        };
        let times = Timestamps {
            last_access: now,
            last_modification: now,
        };
        utimensat(CWD, path, &times, AtFlags::empty()).unwrap();
    }

    /// Checks that the watch reports a socket being created, and
    /// reports it again when its file is touched after it starts
    /// listening. A connection is refused between the bind and the
    /// listen, and accepted after the touch. Nothing else in the
    /// directory is reported.
    #[test]
    fn a_socket_made_and_then_listened_on_is_heard_each_time() {
        let dir = a_dir();
        let path = dir.path().join("hider.sock");
        let mut watch = SocketWatch::new(&path).unwrap();
        assert!(!reports(&mut watch), "nothing yet");
        std::fs::write(dir.path().join("other"), "").unwrap();
        touch(&dir.path().join("other"));
        assert!(!reports(&mut watch), "another file is not reported");
        let listener = bound(&path);
        assert!(reports(&mut watch), "the socket was created");
        assert!(!connects(&path), "not listening yet");
        listen(&listener, 1).unwrap();
        touch(&path);
        assert!(reports(&mut watch), "touched once it listens");
        assert!(connects(&path));
    }

    /// Checks that if the socket's directory doesn't exist yet, the
    /// directory above it is watched until it is created, and that a
    /// directory deleted and created again is watched afresh.
    #[test]
    fn a_directory_made_later_or_made_again_is_watched_once_it_is() {
        let dir = a_dir();
        let own = dir.path().join("ctrlassist");
        let path = own.join("hider.sock");
        let mut watch = SocketWatch::new(&path).unwrap();
        std::fs::create_dir(dir.path().join("elsewhere")).unwrap();
        assert!(!reports(&mut watch), "another directory is not reported");
        std::fs::create_dir(&own).unwrap();
        assert!(!reports(&mut watch), "the directory alone is not reported");
        let listener = bound(&path);
        assert!(reports(&mut watch), "created in the new directory");

        drop(listener);
        std::fs::remove_dir_all(&own).unwrap();
        assert!(!reports(&mut watch), "a removal is not reported");
        std::fs::create_dir(&own).unwrap();
        let _listener = bound(&path);
        assert!(reports(&mut watch), "created there again");
    }

    /// Checks that placing the watch finds a directory that was created
    /// after the attempt to watch it and before the one above was
    /// watched, which no event reports. A directory that doesn't exist,
    /// or the socket's own, isn't taken for such a directory.
    #[test]
    fn a_directory_made_as_the_watch_is_placed_is_seen_there() {
        let dir = a_dir();
        let own = dir.path().join("ctrlassist");
        let path = own.join("zenoh.sock");
        let mut watch = SocketWatch::new(&path).unwrap();
        assert_eq!(watch.dir.as_ref().unwrap().1, dir.path());
        assert!(!watch.is_next_dir_present(), "not created yet");
        std::fs::create_dir(&own).unwrap();
        assert!(watch.is_next_dir_present());
        assert!(!watch.place(), "no socket in it yet");
        assert_eq!(watch.dir.as_ref().unwrap().1, own);
        assert!(!watch.is_next_dir_present(), "on the socket's own");
        let _listener = bound(&path);
        assert!(
            reports(&mut watch),
            "and a socket created in it is reported"
        );
    }

    /// Checks that a socket created before its directory's watch is in
    /// place, such as one created together with the directory, is found
    /// when the watch moves there.
    #[test]
    fn a_socket_made_with_its_directory_is_found_there() {
        let dir = a_dir();
        let own = dir.path().join("ctrlassist");
        let path = own.join("hider.sock");
        let mut watch = SocketWatch::new(&path).unwrap();
        std::fs::create_dir(&own).unwrap();
        let _listener = bound(&path);
        assert!(reports(&mut watch));
    }

    /// Checks that a socket given by a bare file name is watched for in
    /// the working directory, which is where connecting to it finds it.
    #[test]
    fn a_socket_given_relative_is_watched_for_where_it_is_connected_to() {
        let watch = SocketWatch::new(Path::new("hider.sock")).unwrap();
        let here = std::env::current_dir().unwrap();
        assert_eq!(watch.socket, here.join("hider.sock"));
        assert_eq!(watch.dir.map(|(_, dir)| dir), Some(here));
    }

    /// Checks that a socket's directory that exists but can't be
    /// watched, here for lack of permission to read it, isn't waited
    /// for from the directory above, because it would never be created
    /// there. Nothing is watched.
    #[test]
    fn a_directory_there_that_can_t_be_watched_is_not_waited_for_from_above() {
        use std::os::unix::fs::PermissionsExt;

        let dir = a_dir();
        let own = dir.path().join("ctrlassist");
        std::fs::create_dir(&own).unwrap();
        std::fs::set_permissions(&own, std::fs::Permissions::from_mode(0o000)).unwrap();
        // A user who may read anything can read the directory despite
        // its permissions, and the test then has nothing to check.
        if std::fs::read_dir(&own).is_ok() {
            return;
        }
        let watch = SocketWatch::new(&own.join("hider.sock")).unwrap();
        // Made readable again, so the directory can be removed when the
        // test ends.
        std::fs::set_permissions(&own, std::fs::Permissions::from_mode(0o700)).unwrap();
        assert!(watch.dir.is_none(), "{:?}", watch.dir);
    }
}
