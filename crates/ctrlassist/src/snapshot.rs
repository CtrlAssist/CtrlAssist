//! All a client holds of the daemon at one moment, as plain values:
//! what an interface is drawn from, wherever it runs.

use ctrlassist_protocol::{form, payload};

/// A preset's fields, as the SDK has them of the daemon. The daemon
/// doesn't publish them: the SDK asks for them once in each of the
/// daemon's lifetimes, and keeps the answer for a client to read.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub enum PresetForm {
    /// Nothing has been answered: no daemon is there, its version
    /// isn't one this client can talk to, or its answer hasn't come.
    #[default]
    Pending,
    /// The fields the daemon serves.
    Served(Vec<form::Field>),
    /// The daemon refused, or didn't answer; the text says which and
    /// why. The SDK asks again by itself, and this is replaced when the
    /// daemon answers.
    Refused(String),
}

impl PresetForm {
    /// Returns the fields, which are none unless the daemon served
    /// them.
    #[must_use]
    pub fn fields(&self) -> &[form::Field] {
        match self {
            Self::Served(fields) => fields,
            Self::Pending | Self::Refused(_) => &[],
        }
    }
}

/// All the SDK holds of the daemon at one moment: what the daemon
/// publishes, as mirrored, and what the SDK asked it for itself. Each
/// list is in the order its own read gives it.
///
/// A client that shows the daemon reads one of these for each change,
/// with [`DaemonClient::snapshot`](crate::DaemonClient::snapshot),
/// and keeps what only it has beside it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Snapshot {
    /// Whether everything the daemon has published has arrived, so that
    /// an empty list means there is nothing.
    pub hydrated: bool,
    /// The daemon's own state.
    pub daemon: Option<payload::Daemon>,
    /// The pads the daemon knows, ordered by id.
    pub pads: Vec<payload::Pad>,
    /// The identities a virtual pad can present.
    pub identities: Vec<payload::Identity>,
    /// The profiles the daemon keeps, ordered by name.
    pub profiles: Vec<payload::Profile>,
    /// The setups that exist, ordered by name.
    pub setups: Vec<payload::Setup>,
    /// A preset's fields, as the SDK has them.
    pub preset_form: PresetForm,
}
