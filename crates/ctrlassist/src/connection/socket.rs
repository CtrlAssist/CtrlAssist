//! Waiting for the daemon's socket file to be created, on the tokio
//! runtime.

#![expect(
    unsafe_code,
    reason = "tokio takes a descriptor to wait on only by an unsafe call; the one here is of a descriptor the watch owns"
)]

use std::path::Path;

use ctrlassist_protocol::socket_watch::SocketWatch;
use tokio::io::unix::AsyncFd;
use tracing::warn;

/// Waits for the socket's file to be created. A trait so the
/// connection's logic can be tested without inotify.
pub(super) trait WatchSocket {
    /// Waits until the file is created. Returns `false` if its creation
    /// can't be observed, now or any longer.
    async fn wait_created(&mut self) -> bool;
}

/// The protocol's [`SocketWatch`] registered with the runtime, or `None`
/// if it couldn't be created or has failed.
pub(super) struct SocketWatcher(Option<AsyncFd<SocketWatch>>);

impl SocketWatcher {
    /// Starts watching for `socket`. If the watch can't be created, the
    /// connection falls back to zenoh's retrying open.
    pub(super) fn new(socket: &Path) -> Self {
        let watched = SocketWatch::new(socket).and_then(|watched| {
            // SAFETY: the descriptor belongs to the watch, which keeps
            // the same one open for as long as it lives, and the watch
            // is moved into the `AsyncFd`, which drops it.
            unsafe { AsyncFd::register(watched) }.map_err(std::io::Error::from)
        });
        match watched {
            Ok(watched) => Self(Some(watched)),
            Err(error) => {
                warn!(%error, socket = %socket.display(), "can't watch for the daemon's socket; a daemon that starts will be found by zenoh's own retry");
                Self(None)
            }
        }
    }
}

impl WatchSocket for SocketWatcher {
    async fn wait_created(&mut self) -> bool {
        let Some(watched) = &mut self.0 else {
            return false;
        };
        let failed = loop {
            // With no directory watched, no event ever arrives, as when
            // the directory was created again and can't be watched. The
            // watch itself has logged why.
            if !watched.get_ref().is_active() {
                break None;
            }
            let mut ready = match watched.readable_mut().await {
                Ok(ready) => ready,
                Err(error) => break Some(error),
            };
            // The read takes every queued event, so clearing the
            // readiness can't lose the notice of one still unread.
            let created = ready.get_inner_mut().read();
            ready.clear_ready();
            match created {
                Ok(true) => return true,
                Ok(false) => {}
                Err(error) => break Some(error),
            }
        };
        if let Some(error) = failed {
            warn!(%error, "can no longer watch for the daemon's socket; a daemon that starts will be found by zenoh's own retry");
        }
        self.0 = None;
        false
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    const BRIEF: Duration = Duration::from_millis(50);

    /// Checks that the creation of the socket's file is observed even
    /// if its directory didn't exist when the watch began. The watch
    /// doesn't create the directory.
    #[tokio::test]
    async fn the_socket_s_file_made_is_waited_for_on_the_runtime() {
        let dir = tempfile::tempdir().unwrap();
        let socket = dir.path().join("later/zenoh.sock");
        let mut watcher = SocketWatcher::new(&socket);
        let waiting = watcher.wait_created();
        tokio::pin!(waiting);
        assert!(tokio::time::timeout(BRIEF, &mut waiting).await.is_err());
        assert!(!socket.parent().unwrap().exists(), "nothing is made by it");
        std::fs::create_dir(socket.parent().unwrap()).unwrap();
        std::fs::write(&socket, "").unwrap();
        assert!(waiting.await);
    }

    /// Checks that a directory that exists but can't be read, and so
    /// can't be watched, is reported at once, without waiting, and
    /// again on the next call.
    #[tokio::test]
    async fn a_socket_that_can_t_be_watched_for_is_said_so() {
        use std::os::unix::fs::PermissionsExt;

        let dir = tempfile::tempdir().unwrap();
        let own = dir.path().join("closed");
        std::fs::create_dir(&own).unwrap();
        std::fs::set_permissions(&own, std::fs::Permissions::from_mode(0o000)).unwrap();
        // A user who may read anything can read it all the same, and
        // the test then has nothing to check.
        let readable = std::fs::read_dir(&own).is_ok();
        let mut watcher = SocketWatcher::new(&own.join("zenoh.sock"));
        let heard = tokio::time::timeout(BRIEF, watcher.wait_created()).await;
        std::fs::set_permissions(&own, std::fs::Permissions::from_mode(0o700)).unwrap();
        if readable {
            return;
        }
        assert_eq!(heard.ok(), Some(false));
        assert!(!watcher.wait_created().await);
    }
}
