#![doc = include_str!("../README.md")]
#![warn(missing_docs)]

#[cfg(feature = "client")]
mod client;
#[cfg(feature = "client")]
mod connection;
mod error;
#[cfg(feature = "client")]
mod handshake;
#[cfg(feature = "interface")]
pub mod interface;
pub mod lanes;
#[cfg(feature = "client")]
mod lifetime;
#[cfg(feature = "client")]
mod mirror;
pub mod picks;
#[cfg(feature = "client")]
mod presence;
#[cfg(feature = "client")]
#[doc(hidden)]
pub mod seam;
mod snapshot;
#[cfg(feature = "client")]
mod task;
#[cfg(feature = "client")]
mod time;
#[cfg(feature = "client")]
mod view;

#[cfg(feature = "client")]
pub use client::{DaemonClient, StateEvent, StateWatcher, StateWatcherConfig, TrayClient};
/// Which pad each part of a profile gets, worked out as the daemon
/// works it out: for a client to show what a start would bind.
pub use ctrlassist_protocol::binding;
/// The daemon's default socket path, in the user's runtime directory,
/// and the error for a user who has no such directory. A client
/// connects to this socket when it isn't given another.
#[cfg(feature = "zenoh")]
pub use ctrlassist_protocol::bootstrap::{NoRuntimeDirectory, default_socket_path};
pub use ctrlassist_protocol::error::ErrorCode;
pub use ctrlassist_protocol::form;
pub use ctrlassist_protocol::payload::{
    Audio, Battery, BatteryState, Client, ClientKind, Daemon as DaemonState, Hiding, Identity, Pad,
    PadSnapshot, Phase, Problem, Profile, Setup, SetupNode, SetupSink, SetupSource, SnapshotButton,
    SnapshotContact, SnapshotMotion, SnapshotTouch,
};
pub use ctrlassist_protocol::rpc::{
    HostNode, HostReport, HostSession, IdentifyBy, NodeAccess, NotificationSettings,
    NotificationSettingsPatch, PutReport, ReloadReport, ServiceInfo, SettingsReloadReport,
    UpdateReport,
};
pub use error::{BoxError, Error, Result, Service};
#[cfg(feature = "client")]
pub use presence::Announcement;
pub use snapshot::{PresetForm, Snapshot};
#[cfg(feature = "client")]
pub use view::PadMirror;
