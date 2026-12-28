//! `ctrlassist service web`: the web service's command line, run from
//! the `ctrlassist` binary.

use std::path::PathBuf;

use ctrlassist::DaemonClient;
use tracing::info;

/// The web service's arguments.
#[derive(clap::Args, Clone, Debug, Default)]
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
}

/// Runs the web service until it is ended.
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
            crate::serve(daemon, &args.page, crate::PORT, |address| {
                info!(%address, "serving the page; open http://{address}/ in a browser on this machine");
            })
            .await
        })
}
