//! `ctrlassist service web`: the web service's command line, run from
//! the `ctrlassist` binary.

use std::path::{Path, PathBuf};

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

    /// The directory the page's files are in, in place of the installed
    /// one: what building the page for a browser leaves.
    #[arg(long)]
    pub page: Option<PathBuf>,

    /// The loopback port to serve on, in place of the usual one, as
    /// when another program has it. 0 has the system choose one, which
    /// the log then names.
    #[arg(long, default_value_t = crate::PORT)]
    pub port: u16,
}

/// Where the packages install the page.
const PAGE_FHS: &str = "/usr/share/ctrlassist/web";

/// Where an installed page may be: at the usual path, or under the
/// prefix this binary runs from (`<prefix>/bin/ctrlassist`,
/// `<prefix>/share/ctrlassist/web`), which covers a Nix store path and
/// an install under `/usr/local`.
fn installed_places() -> Vec<PathBuf> {
    let mut places = vec![PathBuf::from(PAGE_FHS)];
    let beside = std::env::current_exe()
        .ok()
        .and_then(|exe| Some(exe.parent()?.parent()?.join("share/ctrlassist/web")));
    places.extend(beside);
    places
}

/// The directory to serve: the one `given`, or the first of `places`
/// that holds a page. One that holds none isn't served: every address
/// would answer that nothing is there, and say nothing of why.
///
/// # Errors
///
/// Fails if the directory given holds no page, or none of the places
/// does, and says where it looked.
fn find_page(given: Option<PathBuf>, places: &[PathBuf]) -> anyhow::Result<PathBuf> {
    let holds_a_page = |directory: &Path| directory.join("index.html").is_file();
    if let Some(given) = given {
        anyhow::ensure!(
            holds_a_page(&given),
            "{} holds no page: there is no index.html in it",
            given.display()
        );
        return Ok(given);
    }
    places
        .iter()
        .find(|place| holds_a_page(place))
        .cloned()
        .ok_or_else(|| {
            let looked: Vec<String> = places
                .iter()
                .map(|place| place.display().to_string())
                .collect();
            anyhow::anyhow!(
                "the web interface's page isn't installed (looked in {}); name a directory that holds one with --page",
                looked.join(" and ")
            )
        })
}

/// Runs the web service until it is told to stop, by an interrupt or
/// as systemd asks.
///
/// # Errors
///
/// Fails if the daemon's socket can't be named, no page is found to
/// serve, or the port can't be listened on.
pub fn main(args: Args) -> anyhow::Result<()> {
    let socket = ctrlassist_runtime::dirs::given_or(
        args.socket,
        ctrlassist_protocol::bootstrap::default_socket_path,
        "--socket",
    )?;
    let page = find_page(args.page, &installed_places())?;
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
            let serving = crate::serve(daemon, &page, args.port, |address| {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_page_served_is_the_one_given_or_the_first_installed() {
        let dir = tempfile::tempdir().unwrap();
        let place = |name: &str, page: bool| {
            let place = dir.path().join(name);
            std::fs::create_dir(&place).unwrap();
            if page {
                std::fs::write(place.join("index.html"), "").unwrap();
            }
            place
        };
        let (empty, first, second) = (place("a", false), place("b", true), place("c", true));
        let places = [empty.clone(), first.clone(), second.clone()];

        // Installed: the first place that holds one, in the order looked.
        assert_eq!(find_page(None, &places).unwrap(), first);
        // Given: that one, wherever one is installed.
        assert_eq!(find_page(Some(second.clone()), &places).unwrap(), second);
        // A directory given that holds none is said, and nothing
        // installed is served in its place.
        let said = find_page(Some(empty.clone()), &places)
            .unwrap_err()
            .to_string();
        assert!(
            said.contains("holds no page") && said.contains("/a"),
            "{said}"
        );
        // None anywhere: where it looked, and what to do.
        let said = find_page(None, &[empty]).unwrap_err().to_string();
        assert!(
            said.contains("isn't installed") && said.contains("--page"),
            "{said}"
        );
    }

    #[test]
    fn an_installed_page_is_looked_for_at_the_usual_path_and_beside_the_binary() {
        let places = installed_places();
        assert_eq!(places[0], Path::new(PAGE_FHS));
        assert!(places[1].ends_with("share/ctrlassist/web"), "{places:?}");
    }
}
