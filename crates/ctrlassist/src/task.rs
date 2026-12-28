//! A task that is ended when its handle is dropped: tokio's, or in a
//! browser, which has no runtime of tokio's, one of the browser's own.

use std::future::Future;

#[cfg(not(target_family = "wasm"))]
use tokio::task::JoinHandle;

/// A task, for as long as this is kept.
#[derive(Debug)]
#[must_use = "dropping it ends the task"]
#[cfg(not(target_family = "wasm"))]
pub(crate) struct Task(JoinHandle<()>);

#[cfg(not(target_family = "wasm"))]
impl Task {
    pub(crate) fn spawn(work: impl Future<Output = ()> + Send + 'static) -> Self {
        Self(tokio::spawn(work))
    }

    pub(crate) fn abort(&self) {
        self.0.abort();
    }

    pub(crate) async fn wait_stopped(&mut self) {
        // An error means the task was aborted or panicked, and it has
        // stopped either way.
        let _ = (&mut self.0).await;
    }
}

#[cfg(not(target_family = "wasm"))]
impl Drop for Task {
    fn drop(&mut self) {
        self.0.abort();
    }
}

/// A task, for as long as this is kept: run by the browser, between its
/// own events, on its one thread.
#[derive(Debug)]
#[must_use = "dropping it ends the task"]
#[cfg(target_family = "wasm")]
pub(crate) struct Task {
    end: futures_util::future::AbortHandle,
    /// Answered, or dropped, once the task has stopped.
    stopped: tokio::sync::oneshot::Receiver<()>,
}

#[cfg(target_family = "wasm")]
impl Task {
    pub(crate) fn spawn(work: impl Future<Output = ()> + 'static) -> Self {
        let (work, end) = futures_util::future::abortable(work);
        let (stop, stopped) = tokio::sync::oneshot::channel();
        wasm_bindgen_futures::spawn_local(async move {
            // Ended or given up, it has stopped either way.
            let _ = work.await;
            let _ = stop.send(());
        });
        Self { end, stopped }
    }

    pub(crate) fn abort(&self) {
        self.end.abort();
    }

    pub(crate) async fn wait_stopped(&mut self) {
        let _ = (&mut self.stopped).await;
    }
}

#[cfg(target_family = "wasm")]
impl Drop for Task {
    fn drop(&mut self) {
        self.end.abort();
    }
}
