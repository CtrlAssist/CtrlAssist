//! `service daemon`: the process becomes the daemon.

use std::path::PathBuf;

use anyhow::{Context, Result, bail};

use ctrlassist_device::InputThread;
use tokio::signal::unix::{SignalKind, signal};
use tracing::info;

use crate::{Daemon, Paths, Reports};

/// The daemon's arguments.
#[derive(clap::Args, Clone, Debug, Default)]
pub struct Args {
    /// The socket to listen on, in place of the one in the user's runtime
    /// directory. Required where `XDG_RUNTIME_DIR` isn't set: there is no
    /// other default.
    #[arg(long)]
    pub socket: Option<PathBuf>,
    /// The directory for what the daemon remembers between runs, in place
    /// of the one in the user's state directory.
    #[arg(long, value_name = "DIRECTORY")]
    pub state_dir: Option<PathBuf>,
    /// The directory the profiles are kept under, in place of the one in
    /// the user's configuration directory.
    #[arg(long, value_name = "DIRECTORY")]
    pub config_dir: Option<PathBuf>,
    /// The hiding service's socket, in place of the installed one.
    #[arg(long, value_name = "SOCKET")]
    pub hider_socket: Option<PathBuf>,
    /// Take the tests' fake pads for pads to play with, which a daemon
    /// in use doesn't. Also asked for by setting `CTRLASSIST_TEST_PADS`.
    #[arg(long, hide = true)]
    pub test_pads: bool,
}

impl Args {
    /// Where the daemon keeps what it needs: each path as it was given,
    /// or else the user's own.
    ///
    /// # Errors
    ///
    /// Fails if a path wasn't given and the user has no directory for
    /// it, naming the flag that gives one: nothing is then put where
    /// other users could have put something first.
    fn paths(self) -> Result<Paths> {
        // A daemon that takes the tests' pads isn't one in use, and
        // leaves Steam's files alone.
        let test_pads = self.test_pads || std::env::var_os("CTRLASSIST_TEST_PADS").is_some();
        Ok(Paths {
            socket: crate::given_or(
                self.socket,
                ctrlassist_protocol::bootstrap::default_socket_path,
                "--socket",
            )?,
            state: crate::given_or(self.state_dir, crate::default_state_dir, "--state-dir")?,
            config: crate::given_or(self.config_dir, crate::default_config_dir, "--config-dir")?,
            hider: self
                .hider_socket
                .unwrap_or_else(crate::default_hider_socket),
            steam: if test_pads {
                Vec::new()
            } else {
                crate::steam_for_user()
            },
            test_pads,
        })
    }
}

/// Runs the daemon until it is told to stop, on a runtime of its own.
///
/// # Errors
///
/// Fails if a path the daemon needs wasn't given and has no default, or
/// the input thread, the runtime or the daemon can't start.
pub fn main(args: Args) -> Result<()> {
    let paths = args.paths()?;
    // Before the runtime: the input thread shares nothing with it but
    // its queues, and asks for real-time scheduling for itself alone.
    let (input, reports) = Daemon::input_thread().context("starting the input thread")?;
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()?;
    let ran = runtime.block_on(run(&paths, input, reports));
    // The daemon has stopped, and waits on nothing it let go: work still
    // out, as a virtual DualSense whose driver never answers or a request
    // to a hiding service that never does, is left to the process's end
    // rather than waited for, as dropping the runtime would. None of it
    // writes anything after this that is left torn: Steam's blacklist
    // takes no change once cleared, and every file the daemon keeps is
    // written whole beside the old and renamed over it.
    runtime.shutdown_background();
    ran
}

async fn run(paths: &Paths, input: InputThread, reports: Reports) -> Result<()> {
    crate::logging::init(
        "ctrlassist-daemon",
        &["ctrlassist_daemon=info", "ctrlassist_protocol=info"],
    )?;
    let mut daemon = Daemon::start(paths, input, reports).await?;
    let mut interrupt = signal(SignalKind::interrupt())?;
    let mut terminate = signal(SignalKind::terminate())?;
    let ended = tokio::select! {
        _ = interrupt.recv() => { info!("interrupted"); false }
        _ = terminate.recv() => { info!("asked to stop"); false }
        () = daemon.ended() => true,
    };
    daemon.stop().await;
    // Exiting with an error has the service manager start it afresh.
    if ended {
        bail!("the daemon stopped serving, and has stopped");
    }
    Ok(())
}
