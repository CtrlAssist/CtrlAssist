//! What CtrlAssist's services share by linking, each module behind a
//! feature:
//!
//! - `logging`: tracing's start, with the journal when run as a service
//! - `fs`: writes that a crash leaves whole
//! - `dirs`: the user's own directories, and a path given or else its
//!   default
//! - `bus`: a service's name on the session bus, taken by a service and
//!   asked for by a client that finds none
//! - `host`: the host report, which the daemon reads of itself and a
//!   client of itself
//!
//! It is apart from the daemon's crate so that a client that starts its
//! logging or keeps a settings file doesn't build the daemon to do it.
//! After TisVlay's runtime crate.

#[cfg(feature = "bus")]
pub mod bus;
#[cfg(feature = "dirs")]
pub mod dirs;
#[cfg(feature = "fs")]
pub mod fs;
#[cfg(feature = "host")]
pub mod host;
#[cfg(feature = "logging")]
pub mod logging;
#[cfg(feature = "host")]
mod sessions;
