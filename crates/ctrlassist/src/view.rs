//! A pad's mirror: what it holds now, for as long as a client watches.

use ctrlassist_protocol::keys;
use ctrlassist_protocol::payload::Mirror;
use tokio::sync::watch;
use tracing::warn;
use zenoh::pubsub::Subscriber;

use crate::{Error, Result};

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
    _subscriber: Subscriber<()>,
}

impl PadMirror {
    pub(crate) async fn subscribe(session: &zenoh::Session, pad: &str) -> Result<Self> {
        let (put, newest) = watch::channel(None);
        let key = keys::mirror(&keys::pad_id(pad));
        let subscriber = session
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
            .map_err(|e| Error::transport("subscribe to a pad's mirror", e))?;
        Ok(Self {
            newest,
            _subscriber: subscriber,
        })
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
        // The sender is the subscriber's, which this holds.
        let _ = self.newest.changed().await;
    }
}
