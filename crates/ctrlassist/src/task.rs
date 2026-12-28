//! A tokio task that is aborted when its handle is dropped.

use std::future::Future;

use tokio::task::JoinHandle;

/// A spawned task that is aborted when this is dropped, releasing
/// whatever it holds, such as a subscriber or a session.
#[derive(Debug)]
#[must_use = "dropping it ends the task"]
pub(crate) struct Task(JoinHandle<()>);

impl Task {
    /// Spawns `work`, which runs until it finishes or this is dropped.
    /// Must be called on a tokio runtime.
    pub(crate) fn spawn(work: impl Future<Output = ()> + Send + 'static) -> Self {
        Self(tokio::spawn(work))
    }

    /// Aborts the task without waiting for it to stop.
    pub(crate) fn abort(&self) {
        self.0.abort();
    }

    /// Waits until the task has stopped, by finishing or by
    /// [`Self::abort`].
    pub(crate) async fn wait_stopped(&mut self) {
        // An error means the task was aborted or panicked, and it has
        // stopped either way.
        let _ = (&mut self.0).await;
    }
}

impl Drop for Task {
    fn drop(&mut self) {
        self.0.abort();
    }
}
