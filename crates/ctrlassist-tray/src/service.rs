//! `ctrlassist service tray`: the tray's command line, run from the
//! `ctrlassist` binary.

#![expect(
    unsafe_code,
    reason = "taking the message language must happen before any thread exists"
)]

use std::path::PathBuf;

use tracing::{debug, info, warn};

/// The tray's arguments.
#[derive(clap::Args, Clone, Debug, Default)]
pub struct Args {
    /// The daemon's socket, in place of the one in the user's runtime
    /// directory. Required where `XDG_RUNTIME_DIR` isn't set: there is no
    /// other default.
    #[arg(long)]
    pub socket: Option<PathBuf>,

    /// The tray's own file, which keeps its notification switches, in
    /// place of `tray.toml` beside the daemon's files.
    #[arg(long)]
    pub config: Option<PathBuf>,

    /// Have the session bus start the tray, and end; where the bus can't,
    /// be the tray. What an AppImage's autostart entry runs, so that the
    /// tray is its unit's, restarted when it fails, and not the entry's.
    #[arg(long, hide = true)]
    pub by_bus: bool,
}

impl Args {
    /// What the tray runs with: each path as it was given, or else the
    /// user's own.
    ///
    /// # Errors
    ///
    /// Fails if a path wasn't given and the user has no directory for
    /// it, naming the flag that gives one. The tray writes the icons it
    /// composes beside the daemon's socket, so with no runtime directory
    /// it has nowhere of the user's alone to be.
    fn options(self) -> anyhow::Result<crate::TrayOptions> {
        Ok(crate::TrayOptions {
            socket: ctrlassist_daemon::given_or(
                self.socket,
                ctrlassist::default_socket_path,
                "--socket",
            )?,
            config: ctrlassist_daemon::given_or(
                self.config,
                crate::notify::default_config_path,
                "--config",
            )?,
        })
    }
}

/// Runs the tray until it is told to stop, on a runtime of its own.
///
/// # Errors
///
/// Fails if a path the tray needs wasn't given and has no default, the
/// runtime can't be built, logging can't be set up, the session on the
/// daemon's socket can't be, or the wait to be stopped fails. A session
/// bus that can't be reached is not a failure: the tray then has no icon
/// to show, and waits to be stopped.
///
/// # Safety
///
/// No other thread may exist yet: this takes the language of the tray's
/// text from the environment (`setlocale`), which races any other use of
/// the process's locale or environment.
pub unsafe fn main(args: Args) -> anyhow::Result<()> {
    // A refusal is said on standard error before anything is opened, as
    // the command's are, so it isn't translated.
    let by_bus = args.by_bus;
    let options = args.options()?;
    // SAFETY: the caller's guarantee, and no thread is started before this.
    let language = unsafe { crate::i18n::init() };
    tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()?
        .block_on(async {
            // journald when run as a service, stderr at a terminal;
            // RUST_LOG overrides these defaults.
            ctrlassist_daemon::logging::init("ctrlassist-tray", &["zbus=warn", "ksni=warn"])?;
            match language {
                Ok(Some(locale)) => debug!(locale, "took the language of the tray's text"),
                Ok(None) => info!(
                    "the environment names a locale that isn't installed, so the tray's text is in English"
                ),
                Err(error) => {
                    warn!(%error, "couldn't bind the tray's translations, so its text is in English");
                }
            }
            if by_bus {
                ctrlassist_daemon::appimage::prepare(&options.socket).await;
                let name = ctrlassist_protocol::TRAY_BUS_NAME;
                if ctrlassist_daemon::bus::ask(name, &options.socket).await {
                    return Ok(());
                }
            }
            crate::run(options).await
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tray_given_both_its_paths_asks_the_user_s_directories_for_none() {
        let options = Args {
            socket: Some(PathBuf::from("/srv/pads.sock")),
            config: Some(PathBuf::from("/srv/tray.toml")),
            by_bus: false,
        }
        .options()
        .unwrap();
        assert_eq!(options.socket, PathBuf::from("/srv/pads.sock"));
        assert_eq!(options.config, PathBuf::from("/srv/tray.toml"));
    }
}
