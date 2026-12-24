//! Hearing a socket's file made, for whoever waits to connect to it: the
//! daemon for the hiding service's, and a client for the daemon's.
//!
//! A socket's file is made as the socket is bound, and whoever waits for
//! it is told nothing else: so the socket's directory is watched for the
//! file being made, moved there or touched, as systemd touches a socket
//! unit's once it listens. The directory may not be there yet, as before
//! a package is installed or a daemon has first run, or be made again:
//! then the nearest directory above it that is there is watched for the
//! next one down being made, and once it is, the watch moves down to it.
//! Nothing is made by watching.
//!
//! This is the watch alone, which never waits: its descriptor is waited
//! on by whoever holds it, a thread's poll or a runtime's.

use std::io;
use std::mem::MaybeUninit;
use std::os::fd::{AsFd, AsRawFd, BorrowedFd, OwnedFd, RawFd};
use std::os::unix::ffi::OsStrExt;
use std::path::{Component, Path, PathBuf};

use rustix::fs::inotify::{self, CreateFlags, ReadFlags, WatchFlags};
use tracing::{debug, warn};

/// A watch for a socket's file being made.
#[derive(Debug)]
pub struct SocketWatch {
    inotify: OwnedFd,
    socket: PathBuf,
    /// The directory watched, and its watch: the socket's own, or the
    /// nearest above it that is there. None where no directory could be
    /// watched, and then nothing is heard.
    dir: Option<(i32, PathBuf)>,
}

/// What one read of the watch came to.
#[derive(Debug, Default)]
struct WatchEvents {
    /// The socket may take connections where it didn't.
    made: bool,
    /// The watch is to move: to the directory below, made, or above, as
    /// the one watched went; or afresh, as events were lost.
    move_watch: bool,
}

impl SocketWatch {
    /// Watches for the socket at `socket` being made. A relative path is
    /// taken from the working directory, as connecting to it takes it: a
    /// bare file name has an empty directory, which can't be watched.
    ///
    /// # Errors
    ///
    /// Fails if the kernel gives no watch to place.
    pub fn new(socket: &Path) -> io::Result<Self> {
        let socket = std::path::absolute(socket).unwrap_or_else(|_| socket.to_path_buf());
        let mut watched = Self {
            inotify: inotify::init(CreateFlags::CLOEXEC | CreateFlags::NONBLOCK)?,
            socket,
            dir: None,
        };
        watched.place();
        Ok(watched)
    }

    /// Watches the socket's directory, or the nearest directory above it
    /// that is there. Returns whether the socket is there now: made
    /// before the watch was, it is heard of no other way.
    fn place(&mut self) -> bool {
        loop {
            let there = self.place_once();
            // A directory made between the try at it and the watch on
            // the one above was made unheard, and what is made in it
            // would be: placed again, the watch moves down to it.
            if !self.below_is_there() {
                return there;
            }
        }
    }

    /// Whether the watch is on a directory above the socket's own whose
    /// next one down, towards the socket, is there.
    fn below_is_there(&self) -> bool {
        let Some((_, watched)) = &self.dir else {
            return false;
        };
        Some(watched.as_path()) != self.socket.parent()
            && self
                .next_down(watched)
                .is_some_and(|name| watched.join(std::ffi::OsStr::from_bytes(name)).is_dir())
    }

    /// One placing: on the socket's directory, or the nearest above it
    /// that is there. Returns whether the socket is there now.
    fn place_once(&mut self) -> bool {
        if let Some((watch, _)) = self.dir.take() {
            // Gone already where its directory went.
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
                // Not there yet: the one above is watched for it.
                Err(rustix::io::Errno::NOENT | rustix::io::Errno::NOTDIR) => {}
                // There, and not to be watched, as for want of permission
                // or of watches left: a watch above would wait for it to
                // be made, which it never is.
                Err(error) => {
                    warn!(dir = %at.display(), socket = %self.socket.display(), %error, "a socket's directory can't be watched: the socket made there won't be heard");
                    return self.socket.symlink_metadata().is_ok();
                }
            }
            dir = at.parent();
        }
        if self.dir.is_none() {
            warn!(socket = %self.socket.display(), "nothing above a socket can be watched: the socket made won't be heard");
        }
        self.socket.symlink_metadata().is_ok()
    }

    /// The name, in the directory watched, of what is to be made there
    /// next: the socket itself, in its own directory; or the next
    /// directory down towards it.
    fn next_down(&self, watched: &Path) -> Option<&[u8]> {
        let below = self.socket.strip_prefix(watched).ok()?;
        match below.components().next()? {
            Component::Normal(name) => Some(name.as_bytes()),
            _ => None,
        }
    }

    /// What `event` says.
    fn heard(&self, event: &inotify::Event<'_>, heard: &mut WatchEvents) {
        let events = event.events();
        if events.contains(ReadFlags::QUEUE_OVERFLOW) {
            // Anything may have been lost: the socket made among it.
            heard.made = true;
            heard.move_watch = true;
            return;
        }
        let Some((watch, dir)) = &self.dir else {
            return;
        };
        // What a watch given up still said.
        if event.wd() != *watch {
            return;
        }
        if events.intersects(ReadFlags::DELETE_SELF | ReadFlags::MOVE_SELF | ReadFlags::IGNORED) {
            heard.move_watch = true;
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
            heard.made = true;
        } else if !own && events.intersects(ReadFlags::CREATE | ReadFlags::MOVED_TO) {
            heard.move_watch = true;
        }
    }

    /// Whether anything is watched: where nothing could be, the socket
    /// made is never heard.
    #[must_use]
    pub fn is_active(&self) -> bool {
        self.dir.is_some()
    }

    /// Reads what the kernel has queued, and moves the watch if that
    /// says to. Returns whether the socket may take connections where it
    /// didn't: its file made, moved into place or touched, as systemd
    /// touches it once it listens; found there as the watch moved down to
    /// its directory; or events lost. Never waits: the watch's descriptor
    /// says when there is something to read.
    ///
    /// # Errors
    ///
    /// Fails if the watch can't be read.
    pub fn read(&mut self) -> io::Result<bool> {
        let mut heard = WatchEvents::default();
        let mut buffer = [MaybeUninit::uninit(); 4096];
        let mut events = inotify::Reader::new(&self.inotify, &mut buffer);
        loop {
            match events.next() {
                Ok(event) => self.heard(&event, &mut heard),
                Err(rustix::io::Errno::WOULDBLOCK) => break,
                Err(rustix::io::Errno::INTR) => {}
                Err(error) => return Err(error.into()),
            }
        }
        if heard.move_watch {
            heard.made |= self.place();
        }
        Ok(heard.made)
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

    /// Long enough for an event that came to have been heard; how long
    /// only bounds how long a failing test takes to fail.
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

    /// Whether the watch hears the socket made, within a moment.
    fn hears(watched: &mut SocketWatch) -> bool {
        loop {
            let mut fds = [PollFd::new(&watched.inotify, PollFlags::IN)];
            if poll(&mut fds, Some(&SETTLE)).unwrap() == 0 {
                return false;
            }
            if watched.read().unwrap() {
                return true;
            }
        }
    }

    /// A socket bound at `path` and not yet listened on, as systemd's is
    /// between its bind and its listen.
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

    /// The socket made is heard; a connection between its bind and its
    /// listen is refused, and the touch after the listen is heard too,
    /// after which a connection is taken. Nothing else in the directory
    /// is heard.
    #[test]
    fn a_socket_made_and_then_listened_on_is_heard_each_time() {
        let dir = a_dir();
        let path = dir.path().join("hider.sock");
        let mut watched = SocketWatch::new(&path).unwrap();
        assert!(!hears(&mut watched), "nothing yet");
        std::fs::write(dir.path().join("other"), "").unwrap();
        touch(&dir.path().join("other"));
        assert!(!hears(&mut watched), "another file is nothing");
        let listener = bound(&path);
        assert!(hears(&mut watched), "made");
        assert!(!connects(&path), "not listening yet");
        listen(&listener, 1).unwrap();
        touch(&path);
        assert!(hears(&mut watched), "touched once it listens");
        assert!(connects(&path));
    }

    /// With the socket's directory not there yet, the directory above is
    /// watched until it is made; and made again, it is watched afresh.
    #[test]
    fn a_directory_made_later_or_made_again_is_watched_once_it_is() {
        let dir = a_dir();
        let own = dir.path().join("ctrlassist");
        let path = own.join("hider.sock");
        let mut watched = SocketWatch::new(&path).unwrap();
        std::fs::create_dir(dir.path().join("elsewhere")).unwrap();
        assert!(!hears(&mut watched), "another directory is nothing");
        std::fs::create_dir(&own).unwrap();
        assert!(!hears(&mut watched), "the directory alone is nothing");
        let listener = bound(&path);
        assert!(hears(&mut watched), "made in it");

        drop(listener);
        std::fs::remove_dir_all(&own).unwrap();
        assert!(!hears(&mut watched), "gone is nothing");
        std::fs::create_dir(&own).unwrap();
        let _listener = bound(&path);
        assert!(hears(&mut watched), "made in it again");
    }

    /// A directory made after it was tried and before the one above was
    /// watched is made unheard: the placing sees it there, and does not
    /// take one that isn't, or the socket's own, for it.
    #[test]
    fn a_directory_made_as_the_watch_is_placed_is_seen_there() {
        let dir = a_dir();
        let own = dir.path().join("ctrlassist");
        let path = own.join("zenoh.sock");
        let mut watched = SocketWatch::new(&path).unwrap();
        assert_eq!(watched.dir.as_ref().unwrap().1, dir.path());
        assert!(!watched.below_is_there(), "not made yet");
        std::fs::create_dir(&own).unwrap();
        assert!(watched.below_is_there());
        assert!(!watched.place(), "no socket in it yet");
        assert_eq!(watched.dir.as_ref().unwrap().1, own);
        assert!(!watched.below_is_there(), "on the socket's own");
        let _listener = bound(&path);
        assert!(hears(&mut watched), "and what is made in it is heard");
    }

    /// A socket made before its directory's watch is in place, as one
    /// made just as the directory is, is found as the watch moves to it.
    #[test]
    fn a_socket_made_with_its_directory_is_found_there() {
        let dir = a_dir();
        let own = dir.path().join("ctrlassist");
        let path = own.join("hider.sock");
        let mut watched = SocketWatch::new(&path).unwrap();
        std::fs::create_dir(&own).unwrap();
        let _listener = bound(&path);
        assert!(hears(&mut watched));
    }

    /// A socket given by a bare file name is in the working
    /// directory, which is watched for it, as connecting to it finds it
    /// there.
    #[test]
    fn a_socket_given_relative_is_watched_for_where_it_is_connected_to() {
        let watched = SocketWatch::new(Path::new("hider.sock")).unwrap();
        let here = std::env::current_dir().unwrap();
        assert_eq!(watched.socket, here.join("hider.sock"));
        assert_eq!(watched.dir.map(|(_, dir)| dir), Some(here));
    }

    /// A socket's directory that is there and can't be watched, here for
    /// want of permission to read it, isn't waited for from above, where
    /// it would never be made: nothing is watched.
    #[test]
    fn a_directory_there_that_can_t_be_watched_is_not_waited_for_from_above() {
        use std::os::unix::fs::PermissionsExt;

        let dir = a_dir();
        let own = dir.path().join("ctrlassist");
        std::fs::create_dir(&own).unwrap();
        std::fs::set_permissions(&own, std::fs::Permissions::from_mode(0o000)).unwrap();
        // Read all the same by a user who may read anything.
        if std::fs::read_dir(&own).is_ok() {
            return;
        }
        let watched = SocketWatch::new(&own.join("hider.sock")).unwrap();
        // Readable again, for the directory to be removed with the test.
        std::fs::set_permissions(&own, std::fs::Permissions::from_mode(0o700)).unwrap();
        assert!(watched.dir.is_none(), "{:?}", watched.dir);
    }
}
