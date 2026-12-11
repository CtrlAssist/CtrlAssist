//! Opening the settings window from the tray.
//!
//! The window answers `org.freedesktop.Application.Activate` on the
//! session bus under its own name: the bus starts it for the call, from
//! the service file it is installed with, and a window already open
//! comes to the front.

use std::collections::HashMap;
use std::fmt;

use ctrlassist_protocol::{APP_ID, APP_OBJECT_PATH};
use zbus::zvariant::Value;

use crate::i18n::gettext;

/// What opening the window was doing when it failed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Step {
    /// Connecting to the session bus.
    Connecting,
    /// Addressing the window on it.
    Addressing,
    /// Asking the bus for the window.
    Asking,
}

/// Why the window didn't open: the step that failed, and the session
/// bus's own error. Its `Display` is for the log; [`Failure::said`] is
/// what a person is shown.
#[derive(Debug)]
pub(crate) struct Failure {
    pub(crate) step: Step,
    pub(crate) error: anyhow::Error,
}

impl Failure {
    /// The failure as a notification says it, in the tray's language.
    /// The bus's error is its own text.
    pub(crate) fn said(&self) -> String {
        let step = match self.step {
            Step::Connecting => gettext("connecting to the session bus: {0}"),
            Step::Addressing => gettext("addressing the window on the session bus: {0}"),
            Step::Asking => {
                gettext("asking the session bus for the window; is ctrlassist-gui installed?: {0}")
            }
        };
        step.replace("{0}", &format!("{:#}", self.error))
    }
}

impl fmt::Display for Failure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let step = match self.step {
            Step::Connecting => "connecting to the session bus",
            Step::Addressing => "addressing the window on the session bus",
            Step::Asking => "asking the session bus for the window; is ctrlassist-gui installed?",
        };
        write!(f, "{step}: {:#}", self.error)
    }
}

/// Opens the window, or raises the one that is open.
pub(crate) async fn open() -> Result<(), Failure> {
    let at = |step| {
        move |error: zbus::Error| Failure {
            step,
            error: error.into(),
        }
    };
    let bus = zbus::Connection::session()
        .await
        .map_err(at(Step::Connecting))?;
    let window = zbus::Proxy::new(&bus, APP_ID, APP_OBJECT_PATH, "org.freedesktop.Application")
        .await
        .map_err(at(Step::Addressing))?;
    let platform_data: HashMap<String, Value<'_>> = HashMap::new();
    let _: () = window
        .call("Activate", &(platform_data,))
        .await
        .map_err(at(Step::Asking))?;
    Ok(())
}
