//! `ctrlassist service tray`: the tray's command line, run from the
//! `ctrlassist` binary.

use std::path::PathBuf;

/// The tray's arguments.
#[derive(clap::Args, Clone, Debug, Default)]
pub struct Args {
    /// The daemon's socket, in place of the one in the user's runtime
    /// directory.
    #[arg(long)]
    pub socket: Option<PathBuf>,

    /// The tray's own file, which keeps its notification switches, in
    /// place of `tray.toml` beside the daemon's files.
    #[arg(long)]
    pub config: Option<PathBuf>,
}

/// Runs the tray until it is told to stop, on a runtime of its own.
///
/// # Errors
///
/// Fails if the runtime can't be built, logging can't be set up, the
/// session on the daemon's socket can't be, or the wait to be stopped
/// fails. A session bus that can't be reached is not a failure: the tray
/// then has no icon to show, and waits to be stopped.
pub fn main(args: Args) -> anyhow::Result<()> {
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
            crate::run(crate::TrayOptions {
                socket: args.socket.unwrap_or_else(ctrlassist::default_socket_path),
                config: args
                    .config
                    .unwrap_or_else(crate::notify::default_config_path),
            })
            .await
        })
}
