//! `ctrlassist service tray`: the tray's command line, run from the
//! `ctrlassist` binary.

use std::path::PathBuf;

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
pub fn main(args: Args) -> anyhow::Result<()> {
    let options = args.options()?;
    tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()?
        .block_on(async {
            // journald when run as a service, stderr at a terminal;
            // RUST_LOG overrides these defaults.
            ctrlassist_daemon::logging::init(
                "ctrlassist-tray",
                &["ctrlassist_tray=info", "zbus=warn", "ksni=warn"],
            )?;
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
        }
        .options()
        .unwrap();
        assert_eq!(options.socket, PathBuf::from("/srv/pads.sock"));
        assert_eq!(options.config, PathBuf::from("/srv/tray.toml"));
    }
}
