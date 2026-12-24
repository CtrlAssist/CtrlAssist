//! A task that ends with what holds it.

use std::future::Future;

use tokio::task::JoinHandle;

/// A task that is ended when this is dropped: whatever it holds, a
/// subscription or a session among them, goes with it.
#[derive(Debug)]
#[must_use = "dropping it ends the task"]
pub(crate) struct Task(JoinHandle<()>);

impl Task {
    /// Runs `work` until it ends or this is dropped. Called on a
    /// runtime.
    pub(crate) fn spawn(work: impl Future<Output = ()> + Send + 'static) -> Self {
        Self(tokio::spawn(work))
    }

    /// Ends the task, without waiting for it to have stopped.
    pub(crate) fn abort(&self) {
        self.0.abort();
    }

    /// Waits until the task has stopped, by itself or by [`Self::abort`].
    pub(crate) async fn wait_stopped(&mut self) {
        // Ended is what it was asked to be.
        let _ = (&mut self.0).await;
    }
}

impl Drop for Task {
    fn drop(&mut self) {
        self.0.abort();
    }
}
