//! A pad's mirror: the pad's latest published state, for as long as a
//! client watches it.

use ctrlassist_protocol::keys;
use ctrlassist_protocol::payload::PadSnapshot;
use tokio::sync::watch;
use tracing::warn;

use crate::connection::{Connection, PerSessionHandle};

/// The latest state the daemon has published for a pad of a running
/// setup, kept up to date for as long as this is held. Returned by
/// [`DaemonClient::mirror_pad`](crate::DaemonClient::mirror_pad).
///
/// The daemon publishes a pad's state only while something subscribes to
/// it, once for each frame a display draws. Only the latest is kept: a
/// client that reads seldom, or was delayed, never receives the states
/// it missed.
#[derive(Debug)]
#[must_use = "dropping it stops the mirror: the daemon publishes the pad's state only while one is kept"]
pub struct PadMirror {
    latest: watch::Receiver<Option<PadSnapshot>>,
    /// Declares the subscriber on each session of the connection and
    /// holds it. The subscriber's callback owns the sender.
    _subscribing: PerSessionHandle,
}

impl PadMirror {
    /// Subscribes to `pad`'s mirror on each session `connection` has, so
    /// it is subscribed again after a daemon restart.
    pub(crate) fn subscribe(connection: &Connection, pad: &str) -> Self {
        let (sender, latest) = watch::channel(None);
        let key = keys::mirror(&keys::pad_id(pad));
        let subscribing = connection.declare_per_session(move |session| {
            let (sender, key) = (sender.clone(), key.clone());
            async move {
                session
                    .subscribe(key.clone(), move |sample| {
                        // A mirror's key is never deleted: its publisher goes.
                        let body = sample.body.unwrap_or_default();
                        match serde_json::from_slice::<PadSnapshot>(&body) {
                            Ok(snapshot) => {
                                sender.send_replace(Some(snapshot));
                            }
                            Err(error) => warn!(key = %sample.key, %error, "couldn't decode a pad's snapshot"),
                        }
                    })
                    .await
                    .map_err(
                        |error| warn!(%key, %error, "couldn't subscribe to a pad's mirror on this session"),
                    )
                    .ok()
            }
        });
        Self {
            latest,
            _subscribing: subscribing,
        }
    }

    /// Returns the latest state published since this was created. `None`
    /// until the first arrives; nothing newer arrives while no running
    /// setup has the pad.
    #[must_use]
    pub fn latest(&self) -> Option<PadSnapshot> {
        self.latest.borrow().clone()
    }

    /// Waits until a state newer than the last one waited for has
    /// arrived, however many arrived meanwhile.
    pub async fn wait_changed(&mut self) {
        // This fails only if the sender is dropped. The subscribing
        // task owns the sender, and this holds that task and the
        // connection it follows, so the sender lasts as long as this
        // does.
        let _ = self.latest.changed().await;
    }
}
