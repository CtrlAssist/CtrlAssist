//! Hearing the hiding service's socket made, or made to take
//! connections, so that the daemon looks for the service again then, if it
//! isn't known to be there, and not only when it next needs it: a pad grabbed for want of the service
//! is hidden once it is back.
//!
//! systemd makes a socket unit's socket by binding it, which makes its
//! file, then listening on it, and then touching the file, so that
//! whoever waits for it to take connections hears so: a connection made
//! between the bind and the listen is refused, and the touch follows.
//! The service run by hand with `--listen` does the same. So the socket's
//! directory is watched for the socket's file being made, moved there or
//! touched. The directory may not be there yet, as before the package is
//! installed, or be made again: then the nearest directory above it that
//! is there is watched for the next one down being made, and once it is,
//! the watch moves down to it.
//!
//! The watch itself is the protocol's, shared with the clients, which
//! wait for the daemon's socket by it. Here it has a thread of its own,
//! which sleeps until the kernel or the daemon has something for it.

use std::io;
use std::os::fd::{AsFd, OwnedFd};
use std::path::Path;
use std::thread::JoinHandle;

use ctrlassist_protocol::socket_watch::Watched;
use rustix::event::{EventfdFlags, PollFd, PollFlags, eventfd, poll};
use tokio::sync::mpsc::UnboundedSender;
use tracing::warn;

use crate::hotplug::Seen;

/// The running watch on where the hiding service's socket is made.
#[must_use = "dropping the watch stops it, and the hiding service's socket made is no longer heard"]
#[derive(Debug)]
pub(crate) struct SocketWatch {
    wake: OwnedFd,
    thread: Option<JoinHandle<()>>,
}

impl SocketWatch {
    /// Starts watching for the socket at `socket` being made, or made to
    /// take connections, and says each time to `seen`. The watch is in
    /// place once this returns.
    pub(crate) fn start(socket: &Path, seen: UnboundedSender<Seen>) -> io::Result<Self> {
        let mut watched = Watched::new(socket)?;
        let wake = eventfd(0, EventfdFlags::CLOEXEC | EventfdFlags::NONBLOCK)?;
        let stop = wake.try_clone()?;
        let thread = std::thread::Builder::new()
            .name("hider-socket".into())
            .spawn(move || {
                loop {
                    let mut fds = [
                        PollFd::new(&watched, PollFlags::IN),
                        PollFd::new(&stop, PollFlags::IN),
                    ];
                    match poll(&mut fds, None) {
                        Ok(_) => {}
                        Err(rustix::io::Errno::INTR) => continue,
                        // Any other stays, and waiting again would spin.
                        Err(error) => {
                            warn!(%error, "the hiding service's socket can't be waited on any more; it is looked for only when it is next needed");
                            return;
                        }
                    }
                    if !fds[1].revents().is_empty() {
                        return;
                    }
                    match watched.read() {
                        Ok(false) => {}
                        Ok(true) => {
                            if seen.send(Seen::HiderSocket).is_err() {
                                return;
                            }
                        }
                        Err(error) => {
                            warn!(%error, "the hiding service's socket can't be watched any more; it is looked for only when it is next needed");
                            return;
                        }
                    }
                }
            })?;
        Ok(Self {
            wake,
            thread: Some(thread),
        })
    }
}

impl Drop for SocketWatch {
    fn drop(&mut self) {
        let _ = rustix::io::write(self.wake.as_fd(), &1u64.to_ne_bytes());
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use rustix::net::{AddressFamily, SocketAddrUnix, SocketType, bind, socket};
    use tokio::sync::mpsc::unbounded_channel;

    use super::*;

    /// The running watch says each socket made to the daemon, and stops
    /// as it is dropped.
    #[tokio::test]
    async fn the_running_watch_says_so_and_stops_when_dropped() {
        // A bound on each wait, past which the test fails rather than
        // hangs: what passes never waits for it.
        const BOUND: std::time::Duration = std::time::Duration::from_secs(10);
        let dir = tempfile::Builder::new()
            .prefix("ca")
            .tempdir_in("/tmp")
            .unwrap();
        let path = dir.path().join("hider.sock");
        let (seen, mut said) = unbounded_channel();
        let watch = SocketWatch::start(&path, seen).unwrap();
        // Bound and not listened on, as systemd's is at first.
        let listener = socket(AddressFamily::UNIX, SocketType::SEQPACKET, None).unwrap();
        bind(&listener, &SocketAddrUnix::new(path.as_path()).unwrap()).unwrap();
        let heard = tokio::time::timeout(BOUND, said.recv())
            .await
            .expect("the socket made is said");
        assert!(matches!(heard, Some(Seen::HiderSocket)));
        drop(watch);
        let after = tokio::time::timeout(BOUND, said.recv())
            .await
            .expect("the watch stops as it is dropped");
        assert!(after.is_none(), "its sender gone with it");
    }
}
