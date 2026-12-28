//! `ctrlassist service web`: the web service's command line, run from
//! the `ctrlassist` binary.

use std::path::PathBuf;

use ctrlassist::{ClientKind, DaemonClient};
use tokio::signal::unix::{SignalKind, signal};
use tracing::info;

/// The web service's arguments.
#[derive(clap::Args, Clone, Debug)]
pub struct Args {
    /// The daemon's socket, in place of the one in the user's runtime
    /// directory. Required where `XDG_RUNTIME_DIR` isn't set: there is no
    /// other default.
    #[arg(long)]
    pub socket: Option<PathBuf>,

    /// The directory the page's files are in: what building the page
    /// for a browser leaves.
    #[arg(long)]
    pub page: PathBuf,

    /// The loopback port to serve on, in place of the usual one, as
    /// when another program has it. 0 has the system choose one, which
    /// the log then names.
    #[arg(long, default_value_t = crate::PORT)]
    pub port: u16,
}

/// Runs the web service until it is told to stop, by an interrupt or
/// as systemd asks.
///
/// # Errors
///
/// Fails if the daemon's socket can't be named, or the port can't be
/// listened on.
pub fn main(args: Args) -> anyhow::Result<()> {
    let socket = ctrlassist_runtime::dirs::given_or(
        args.socket,
        ctrlassist_protocol::bootstrap::default_socket_path,
        "--socket",
    )?;
    tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()?
        .block_on(async {
            // journald when run as a service, stderr at a terminal;
            // RUST_LOG overrides these defaults.
            ctrlassist_runtime::logging::init("ctrlassist-web", &[])?;
            let daemon = DaemonClient::connect(&socket)?;
            // Said to the daemon's other clients for as long as the
            // service runs, whether or not a page is open: a page says
            // nothing of itself.
            let _announcement = daemon.announce(ClientKind::Web);
            let mut interrupt = signal(SignalKind::interrupt())?;
            let mut terminate = signal(SignalKind::terminate())?;
            let serving = crate::serve(daemon, &args.page, args.port, |address| {
                info!(%address, "serving the page; open http://{address}/ in a browser on this machine");
            });
            // It holds nothing a page can't ask for again, so stopping
            // is dropping what it serves: a page's socket closes, and
            // the page waits for the service to be back.
            tokio::select! {
                served = serving => served,
                _ = interrupt.recv() => Ok(()),
                _ = terminate.recv() => Ok(()),
            }
        })
}
