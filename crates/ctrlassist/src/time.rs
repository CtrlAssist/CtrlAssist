//! The clock the clients go by, a wait and a time limit: tokio's here.
//! They are named in this one place so that a target tokio's timer
//! can't run on, a browser, has one place to put its own.

pub(crate) use tokio::time::{Instant, sleep, sleep_until, timeout};
