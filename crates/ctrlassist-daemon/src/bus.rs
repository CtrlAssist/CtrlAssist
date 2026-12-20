//! The daemon's name on the session bus, by which the bus starts a
//! daemon for a client that finds none.
//!
//! The daemon serves nothing on the bus: the name alone says that the
//! user's own socket is listening. It is taken after the socket listens
//! and given up before the daemon stops, so whoever asked the bus for a
//! daemon may connect as soon as the bus answers.

use std::path::Path;

use ctrlassist_protocol::DAEMON_BUS_NAME;
use tracing::{info, warn};
use zbus::fdo::{RequestNameFlags, RequestNameReply};

/// The daemon's name, held by the connection inside.
#[must_use = "dropping it gives up the daemon's name on the session bus"]
pub(crate) struct BusName(zbus::Connection);

impl BusName {
    /// Gives the name up, so that a client asking the bus from here on
    /// is started a daemon of its own and not pointed at this one.
    pub(crate) async fn release(self) {
        if let Err(error) = self.0.release_name(DAEMON_BUS_NAME).await {
            warn!(%error, "the daemon's bus name wasn't given up; it goes with the connection");
        }
    }
}

/// Takes the daemon's name on the session bus, if `socket` is the
/// user's own: a daemon told to listen elsewhere, as a test's is, isn't
/// the one a client asking the bus would then connect to.
///
/// A daemon runs without the name: where there is no session bus, as
/// for one started by lingering, or where another holds the name, this
/// says so in the log and returns `None`.
pub(crate) async fn take(socket: &Path) -> Option<BusName> {
    if ctrlassist_protocol::bootstrap::default_socket_path()
        .ok()
        .as_deref()
        != Some(socket)
    {
        return None;
    }
    match zbus::Connection::session().await {
        Ok(connection) => take_on(connection).await,
        Err(error) => {
            info!(%error, "no session bus; the bus can't start this daemon for a client");
            None
        }
    }
}

/// [`take`] on a connection already made.
async fn take_on(connection: zbus::Connection) -> Option<BusName> {
    match connection
        .request_name_with_flags(DAEMON_BUS_NAME, RequestNameFlags::DoNotQueue.into())
        .await
    {
        Ok(RequestNameReply::PrimaryOwner | RequestNameReply::AlreadyOwner) => {
            info!(name = DAEMON_BUS_NAME, "the daemon's bus name is taken");
            Some(BusName(connection))
        }
        Ok(RequestNameReply::InQueue | RequestNameReply::Exists) | Err(zbus::Error::NameTaken) => {
            warn!(
                name = DAEMON_BUS_NAME,
                "another daemon holds the bus name; this one runs without it"
            );
            None
        }
        Err(error) => {
            warn!(%error, "the daemon's bus name can't be taken; it runs without it");
            None
        }
    }
}

/// Asks the session bus to start the daemon, for a client that found
/// none on `socket`, and returns whether a daemon holds the name once
/// the bus has answered: it takes the name after its socket listens, so
/// `true` means the socket can be connected to now.
///
/// Only for the user's own socket, where alone the daemon takes its
/// name: the bus starts the daemon there and nowhere else. Call it only
/// where nothing serves the socket, since a daemon that runs without
/// the name would have a
/// second started beside it, and refused. Where the bus can't start one,
/// as with no session bus, or no service file where CtrlAssist was only
/// built, this says so in the log and returns `false`.
pub async fn ask(socket: &Path) -> bool {
    if ctrlassist_protocol::bootstrap::default_socket_path()
        .ok()
        .as_deref()
        != Some(socket)
    {
        return false;
    }
    match zbus::Connection::session().await {
        Ok(connection) => ask_on(&connection).await,
        Err(error) => {
            info!(%error, "no daemon is running, and there is no session bus to ask for one");
            false
        }
    }
}

/// [`ask`] on a connection already made.
async fn ask_on(connection: &zbus::Connection) -> bool {
    let name = zbus::names::WellKnownName::from_static_str_unchecked(DAEMON_BUS_NAME);
    let bus = match zbus::fdo::DBusProxy::new(connection).await {
        Ok(bus) => bus,
        Err(error) => {
            info!(%error, "no daemon is running, and the session bus can't be asked for one");
            return false;
        }
    };
    let started = bus.start_service_by_name(name.clone(), 0).await;
    // Asked apart from the start: a bus with no service file for the
    // name refuses to start it even where a daemon holds it.
    let held = bus.name_has_owner(name.into()).await.unwrap_or(false);
    match started {
        Ok(_) => info!(
            held,
            "no daemon was running; the session bus was asked for one"
        ),
        Err(error) => {
            info!(%error, held, "no daemon was running, and the session bus started none");
        }
    }
    held
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A private `dbus-daemon`, killed when dropped.
    struct PrivateBus {
        child: std::process::Child,
        address: String,
    }

    impl Drop for PrivateBus {
        fn drop(&mut self) {
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
    }

    /// A bus of the test's own; none where `dbus-daemon` isn't on PATH,
    /// which the dev shell doesn't carry.
    fn private_bus() -> Option<PrivateBus> {
        use std::io::BufRead as _;
        let mut child = std::process::Command::new("dbus-daemon")
            .args(["--session", "--nofork", "--print-address=1"])
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::null())
            .spawn()
            .ok()?;
        let mut address = String::new();
        let stdout = child.stdout.take()?;
        std::io::BufReader::new(stdout)
            .read_line(&mut address)
            .ok()?;
        Some(PrivateBus {
            child,
            address: address.trim().to_string(),
        })
    }

    async fn connect(bus: &PrivateBus) -> zbus::Connection {
        zbus::connection::Builder::address(bus.address.as_str())
            .unwrap()
            .build()
            .await
            .unwrap()
    }

    /// One daemon holds the name; a second runs without it; and once
    /// the first gives it up, with its connection still open, the next
    /// takes it.
    #[tokio::test]
    async fn the_name_is_one_daemon_s_until_it_gives_it_up() {
        let Some(bus) = private_bus() else {
            return;
        };
        let first = take_on(connect(&bus).await).await.unwrap();
        assert!(take_on(connect(&bus).await).await.is_none());
        let kept = first.0.clone();
        first.release().await;
        assert!(take_on(connect(&bus).await).await.is_some());
        drop(kept);
    }

    /// Asked for a daemon, a bus with one holding the name says so at
    /// once, and a bus with no service file for it starts none.
    #[tokio::test]
    async fn the_bus_answers_for_a_daemon_that_holds_the_name_and_starts_none_it_has_no_file_for() {
        let Some(bus) = private_bus() else {
            return;
        };
        let client = connect(&bus).await;
        assert!(!ask_on(&client).await);
        let _daemon = take_on(connect(&bus).await).await.unwrap();
        assert!(ask_on(&client).await);
    }

    /// A client of a socket that isn't the user's own asks no bus.
    #[tokio::test]
    async fn a_client_of_another_socket_asks_no_bus() {
        assert!(!ask(Path::new("/nowhere/zenoh.sock")).await);
    }

    /// A daemon on a socket that isn't the user's own takes no name,
    /// and reaches for no bus.
    #[tokio::test]
    async fn a_daemon_on_another_socket_takes_no_name() {
        assert!(take(Path::new("/nowhere/zenoh.sock")).await.is_none());
    }
}
