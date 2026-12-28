//! The clock the clients go by, a wait and a time limit. They are named
//! in this one place because a browser has its own: tokio's timer has
//! nothing to run it there, and `std`'s clock panics.

#[cfg(not(target_family = "wasm"))]
pub(crate) use tokio::time::{Instant, sleep, sleep_until, timeout};

#[cfg(target_family = "wasm")]
pub(crate) use self::browser::{Instant, sleep, sleep_until, timeout};

/// The browser's: its clock, and its timers as waits.
#[cfg(target_family = "wasm")]
mod browser {
    use std::future::Future;
    use std::time::Duration;

    use futures_util::future::{Either, select};
    use gloo_timers::future::TimeoutFuture;
    use send_wrapper::SendWrapper;
    pub(crate) use web_time::Instant;

    /// Waits for `long`. A browser's timer is of its one thread, which
    /// is the only one this is ever waited on.
    pub(crate) async fn sleep(long: Duration) {
        let millis = u32::try_from(long.as_millis()).unwrap_or(u32::MAX);
        SendWrapper::new(TimeoutFuture::new(millis)).await;
    }

    /// Waits until `when`, or not at all if it is past.
    pub(crate) async fn sleep_until(when: Instant) {
        sleep(when.saturating_duration_since(Instant::now())).await;
    }

    /// The limit was reached before the work ended.
    #[derive(Debug)]
    pub(crate) struct Elapsed;

    /// Does `work`, giving it up once `limit` has passed.
    pub(crate) async fn timeout<T>(
        limit: Duration,
        work: impl Future<Output = T>,
    ) -> Result<T, Elapsed> {
        let (work, limit) = (std::pin::pin!(work), std::pin::pin!(sleep(limit)));
        match select(work, limit).await {
            Either::Left((done, _)) => Ok(done),
            Either::Right(((), _)) => Err(Elapsed),
        }
    }
}
