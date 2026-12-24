//! A pad's mirror: what it holds now, for as long as a client watches.

use ctrlassist_protocol::keys;
use ctrlassist_protocol::payload::Mirror;
use tokio::sync::watch;
use tracing::warn;

use crate::link::Link;
use crate::task::Task;

/// What a pad of a running setup holds, kept at the newest state the
/// daemon has published, for as long as this is kept. From
/// [`DaemonClient::mirror_pad`](crate::DaemonClient::mirror_pad).
///
/// The daemon publishes a pad's state only while something subscribes
/// it, once for each frame a display draws. Only the newest is kept
/// here: a client that looks seldom, or was held up, is never handed the
/// states it missed.
#[derive(Debug)]
#[must_use = "dropping it stops the mirror: the daemon publishes the pad's state only while one is kept"]
pub struct PadMirror {
    newest: watch::Receiver<Option<Mirror>>,
    /// Subscribes on each session of the link, and holds the
    /// subscription, whose callback has the sender.
    _subscribing: Task,
    /// Kept so that the subscribing outlasts the client it was asked of.
    _link: Link,
}

impl PadMirror {
    /// Subscribes to `pad`'s mirror on each session `link` has: again
    /// under the daemon that comes after one went.
    pub(crate) fn subscribe(link: &Link, pad: &str) -> Self {
        let (put, newest) = watch::channel(None);
        let key = keys::mirror(&keys::pad_id(pad));
        let subscribing = link.on_each(move |linked| {
            let (put, key) = (put.clone(), key.clone());
            async move {
                linked
                    .session
                    .declare_subscriber(key)
                    .callback(move |sample| {
                        match serde_json::from_slice::<Mirror>(&sample.payload().to_bytes()) {
                            Ok(mirror) => {
                                put.send_replace(Some(mirror));
                            }
                            Err(error) => warn!(%error, "a pad's mirror couldn't be read"),
                        }
                    })
                    .await
                    .map_err(
                        |error| warn!(%error, "a pad's mirror couldn't be subscribed to on this session"),
                    )
                    .ok()
            }
        });
        Self {
            newest,
            _subscribing: subscribing,
            _link: link.clone(),
        }
    }

    /// The newest state the daemon has published since this was made;
    /// none until the first, and nothing newer comes while no running
    /// setup has the pad.
    #[must_use]
    pub fn newest(&self) -> Option<Mirror> {
        self.newest.borrow().clone()
    }

    /// Waits until a state newer than the last one waited for has come,
    /// however many came meanwhile.
    pub async fn changed(&mut self) {
        // The sender is the subscribing task's, which this holds with
        // the link it follows: it is there for as long as this is.
        let _ = self.newest.changed().await;
    }
}
