//! `service daemon`: the process becomes the daemon.

#![expect(
    unsafe_code,
    reason = "main says where PipeWire's plugins are in the environment, before any thread starts"
)]

use std::path::PathBuf;

use anyhow::{Context, Result, bail};

use ctrlassist_device::InputThread;
use ctrlassist_runtime::dirs::{default_config_dir, default_state_dir, given_or};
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
            socket: given_or(
                self.socket,
                ctrlassist_protocol::bootstrap::default_socket_path,
                "--socket",
            )?,
            state: given_or(self.state_dir, default_state_dir, "--state-dir")?,
            config: given_or(self.config_dir, default_config_dir, "--config-dir")?,
            hider: self
                .hider_socket
                .unwrap_or_else(crate::default_hider_socket),
            steam: if test_pads {
                Vec::new()
            } else {
                crate::steam_for_user()
            },
            test_pads,
            audio: crate::audio::server_for_user().ok_or_else(|| {
                "the user has no session directory for PipeWire's socket".to_string()
            }),
        })
    }
}

/// Runs the daemon until it is told to stop, on a runtime of its own.
///
/// # Errors
///
/// Fails if a path the daemon needs wasn't given and has no default, or
/// the input thread, the runtime or the daemon can't start.
///
/// # Safety
///
/// No other thread may exist yet: this says in the environment where
/// PipeWire's plugins are, which its client reads.
pub unsafe fn main(args: Args) -> Result<()> {
    let mut paths = args.paths()?;
    // SAFETY: by this function's contract no other thread exists yet.
    if let Err(missing) = unsafe { crate::audio::point_at_plugins() } {
        paths.audio = Err(missing.to_string());
    }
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
    ctrlassist_runtime::logging::init("ctrlassist-daemon", &[])?;
    let mut daemon = Daemon::start(paths, input, reports).await?;
    // After the socket listens: the bus answers whoever asked it for a
    // daemon when the name is taken, and they connect then.
    let name =
        ctrlassist_runtime::bus::take(ctrlassist_protocol::DAEMON_BUS_NAME, &paths.socket).await;
    let mut interrupt = signal(SignalKind::interrupt())?;
    let mut terminate = signal(SignalKind::terminate())?;
    let ended = tokio::select! {
        _ = interrupt.recv() => { info!("interrupted"); false }
        _ = terminate.recv() => { info!("asked to stop"); false }
        () = daemon.ended() => true,
    };
    // Before anything is torn down: a client that asks the bus from here
    // on is pointed at no daemon that is going. Where the bus starts a
    // unit, the new daemon follows this one's end; where it runs the
    // command, as in a Flatpak, one started before this has let go of the
    // socket is refused there, and the client says there is no daemon.
    if let ctrlassist_runtime::bus::Taken::Ours(name) = name {
        name.release().await;
    }
    daemon.stop().await;
    // Exiting with an error has the service manager start it afresh.
    if ended {
        bail!("the daemon stopped serving, and has stopped");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::path::Path;
    use std::process::Command;

    use super::*;

    const CHILD: &str = "CTRLASSIST_DAEMON_PATHS_CHILD";

    /// A daemon told only its sockets keeps its files in its user's own
    /// directories and looks for Steam's where the user's session and
    /// Steam's Flatpak keep them, each read from the environment, where a
    /// variable that isn't an absolute path counts as unset. One that
    /// takes the tests' pads leaves Steam's files alone. It runs in a
    /// child process, as a second run of this test, so that the
    /// environment it reads is the test's own and this process's stays as
    /// every other test expects it.
    #[test]
    fn a_daemon_told_only_its_sockets_keeps_its_files_in_its_user_s_directories() {
        if std::env::var_os(CHILD).is_some() {
            let args = Args {
                socket: Some(PathBuf::from("/run/sam/pads.sock")),
                hider_socket: Some(PathBuf::from("/run/sam/hider.sock")),
                ..Args::default()
            };
            let paths = args.clone().paths().unwrap();
            assert_eq!(paths.socket, Path::new("/run/sam/pads.sock"));
            assert_eq!(paths.hider, Path::new("/run/sam/hider.sock"));
            assert_eq!(paths.state, Path::new("/home/sam/.local/state/ctrlassist"));
            assert_eq!(paths.config, Path::new("/srv/config/ctrlassist"));
            assert!(!paths.test_pads);
            assert_eq!(
                paths.steam,
                [
                    "/data/sam/Steam/config/config.vdf",
                    "/home/sam/.local/share/Steam/config/config.vdf",
                    "/home/sam/.var/app/com.valvesoftware.Steam/.local/share/Steam/config/config.vdf",
                ]
                .map(PathBuf::from)
            );
            let testing = Args {
                test_pads: true,
                ..args
            }
            .paths()
            .unwrap();
            assert!(testing.test_pads);
            assert!(testing.steam.is_empty());
            return;
        }

        let child = Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "service::tests::a_daemon_told_only_its_sockets_keeps_its_files_in_its_user_s_directories",
            ])
            .env(CHILD, "1")
            .env("HOME", "/home/sam")
            .env_remove("XDG_STATE_HOME")
            .env("XDG_CONFIG_HOME", "/srv/config")
            .env("XDG_DATA_HOME", "data")
            .env("HOST_XDG_DATA_HOME", "/data/sam")
            .env_remove("CTRLASSIST_TEST_PADS")
            .output()
            .unwrap();
        let said = String::from_utf8_lossy(&child.stdout);
        assert!(
            child.status.success() && said.contains("1 passed"),
            "the child's run of this test: {said}{}",
            String::from_utf8_lossy(&child.stderr)
        );
    }
}
