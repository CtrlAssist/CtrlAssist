//! What CtrlAssist's services share by linking, each module behind a
//! feature:
//!
//! - `logging`: tracing's start, with the journal when run as a service
//! - `fs`: writes that a crash leaves whole
//!
//! It is apart from the daemon's crate so that a client that starts its
//! logging or keeps a settings file doesn't build the daemon to do it.
//! After TisVlay's runtime crate.

#[cfg(feature = "fs")]
pub mod fs;
#[cfg(feature = "logging")]
pub mod logging;
