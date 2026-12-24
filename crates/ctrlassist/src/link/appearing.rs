//! Hearing the daemon's socket made, on the runtime.

#![expect(
    unsafe_code,
    reason = "tokio takes a descriptor to wait on only by an unsafe call; the one here is of a descriptor the watch owns"
)]

use std::path::Path;

use ctrlassist_protocol::socket_watch::Watched;
use tokio::io::unix::AsyncFd;
use tracing::warn;

/// The socket's file being made, as it happens.
pub(super) trait Appears {
    /// Returns as the file is made; `false` if that can't be heard, now
    /// or any more.
    async fn appeared(&mut self) -> bool;
}

/// The protocol's watch for the socket, waited on by the runtime; none
/// where it couldn't be made, or has failed.
pub(super) struct Appearing(Option<AsyncFd<Watched>>);

impl Appearing {
    /// Watches for `socket`. Where it can't be, the daemon is waited for
    /// by zenoh's own trying.
    pub(super) fn of(socket: &Path) -> Self {
        let watched = Watched::new(socket)
            .map_err(|error| error.to_string())
            .and_then(|watched| {
                // SAFETY: the descriptor is the watch's own, open for as
                // long as the watch is and never another, and the watch
                // is moved into the `AsyncFd`, which drops it.
                unsafe { AsyncFd::register(watched) }.map_err(|error| error.to_string())
            });
        match watched {
            Ok(watched) => Self(Some(watched)),
            Err(error) => {
                warn!(error, socket = %socket.display(), "the daemon's socket can't be watched for: a daemon that comes is found on zenoh's own retry");
                Self(None)
            }
        }
    }
}

impl Appears for Appearing {
    async fn appeared(&mut self) -> bool {
        let Some(watched) = &mut self.0 else {
            return false;
        };
        let failed = loop {
            // Nothing placed hears nothing, as where the directory was
            // made again and can't be watched: said by the watch itself.
            if !watched.get_ref().is_placed() {
                break None;
            }
            let mut ready = match watched.readable_mut().await {
                Ok(ready) => ready,
                Err(error) => break Some(error),
            };
            // Read until there is no more, so no readiness is left
            // behind for the clearing to lose.
            let made = ready.get_inner_mut().read();
            ready.clear_ready();
            match made {
                Ok(true) => return true,
                Ok(false) => {}
                Err(error) => break Some(error),
            }
        };
        if let Some(error) = failed {
            warn!(%error, "the daemon's socket can't be watched for any more: a daemon that comes is found on zenoh's own retry");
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

    /// The socket's file made is heard, by a directory that wasn't
    /// there, which the watch doesn't make.
    #[tokio::test]
    async fn the_socket_s_file_made_is_waited_for_on_the_runtime() {
        let dir = tempfile::tempdir().unwrap();
        let socket = dir.path().join("later/zenoh.sock");
        let mut appearing = Appearing::of(&socket);
        let waiting = appearing.appeared();
        tokio::pin!(waiting);
        assert!(tokio::time::timeout(BRIEF, &mut waiting).await.is_err());
        assert!(!socket.parent().unwrap().exists(), "nothing is made by it");
        std::fs::create_dir(socket.parent().unwrap()).unwrap();
        std::fs::write(&socket, "").unwrap();
        assert!(waiting.await);
    }

    /// A directory that is there and may not be read can't be watched:
    /// said at once, and again, with nothing waited for.
    #[tokio::test]
    async fn a_socket_that_can_t_be_watched_for_is_said_so() {
        use std::os::unix::fs::PermissionsExt;

        let dir = tempfile::tempdir().unwrap();
        let own = dir.path().join("closed");
        std::fs::create_dir(&own).unwrap();
        std::fs::set_permissions(&own, std::fs::Permissions::from_mode(0o000)).unwrap();
        // Read all the same by a user who may read anything.
        let readable = std::fs::read_dir(&own).is_ok();
        let mut appearing = Appearing::of(&own.join("zenoh.sock"));
        let heard = tokio::time::timeout(BRIEF, appearing.appeared()).await;
        std::fs::set_permissions(&own, std::fs::Permissions::from_mode(0o700)).unwrap();
        if readable {
            return;
        }
        assert_eq!(heard.ok(), Some(false));
        assert!(!appearing.appeared().await);
    }
}
