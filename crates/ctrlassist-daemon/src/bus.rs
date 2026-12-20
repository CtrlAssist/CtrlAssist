//! The names the daemon and the tray hold on the session bus, by which
//! the bus starts either for a client that finds none.
//!
//! Neither serves anything under its name: the name alone says that the
//! service is up on the user's own socket. The daemon takes its name
//! after its socket listens and gives it up before it stops, so whoever
//! asked the bus for a daemon may connect as soon as the bus answers.

use std::path::Path;

use tracing::{info, warn};
use zbus::fdo::{RequestNameFlags, RequestNameReply};

/// A service's name, held by the connection inside.
#[derive(Debug)]
#[must_use = "dropping it gives up the service's name on the session bus"]
pub struct BusName {
    connection: zbus::Connection,
    name: &'static str,
}

impl BusName {
    /// Gives the name up, so that a client asking the bus from here on
    /// is started a service of its own and not pointed at this one.
    pub async fn release(self) {
        if let Err(error) = self.connection.release_name(self.name).await {
            warn!(%error, name = self.name, "the bus name wasn't given up; it goes with the connection");
        }
    }
}

/// Whether `socket` is the user's own, the one the bus starts a service
/// on: one told to use another, as a test's is, isn't the one a client
/// asking the bus would then find.
fn is_users_own(socket: &Path) -> bool {
    let own = ctrlassist_protocol::bootstrap::default_socket_path().ok();
    is_the_same(own.as_deref(), socket)
}

/// Whether `socket` is `own`, the user's own where they have one.
fn is_the_same(own: Option<&Path>, socket: &Path) -> bool {
    own == Some(socket)
}

/// What came of [taking](take) a name.
#[derive(Debug)]
pub enum Taken {
    /// The name is this service's.
    Ours(BusName),
    /// Another holds it: the same service is already up on the user's
    /// own socket, or says it is.
    Held,
    /// It wasn't asked for, the socket not being the user's own, or
    /// there is no session bus to ask.
    Unasked,
}

/// Takes `name` on the session bus for a service on `socket`, if that
/// is the user's own.
///
/// A service can run without its name: where there is no session bus,
/// as for a daemon started by lingering, this says so in the log. Where
/// another holds the name, what to do is the caller's: a daemon runs
/// on, its socket having let it, and a tray ends, a second icon being
/// no use to anyone.
pub async fn take(name: &'static str, socket: &Path) -> Taken {
    if !is_users_own(socket) {
        return Taken::Unasked;
    }
    match zbus::Connection::session().await {
        Ok(connection) => take_on(connection, name).await,
        Err(error) => {
            info!(%error, name, "no session bus; the bus can't start this service for a client");
            Taken::Unasked
        }
    }
}

/// [`take`] on a connection already made.
async fn take_on(connection: zbus::Connection, name: &'static str) -> Taken {
    // Nothing is served under the name, and the bus's own answers to a
    // call are all a caller gets: said to zbus by having the object
    // server made, without which it warns of calls a name taken first
    // could lose.
    let _ = connection.object_server();
    match connection
        .request_name_with_flags(name, RequestNameFlags::DoNotQueue.into())
        .await
    {
        Ok(RequestNameReply::PrimaryOwner | RequestNameReply::AlreadyOwner) => {
            info!(name, "the bus name is taken");
            Taken::Ours(BusName { connection, name })
        }
        Ok(RequestNameReply::InQueue | RequestNameReply::Exists) | Err(zbus::Error::NameTaken) => {
            info!(name, "another holds the bus name");
            Taken::Held
        }
        Err(error) => {
            warn!(%error, name, "the bus name can't be taken; this one runs without it");
            Taken::Unasked
        }
    }
}

/// Asks the session bus to start the service that holds `name`, for a
/// client that found none on `socket`, and returns whether one holds the
/// name once the bus has answered. The daemon takes its name after its
/// socket listens, so `true` for it means the socket can be connected
/// to now.
///
/// Only for the user's own socket, where alone a service takes its
/// name: the bus starts it there and nowhere else. Call it only where
/// the service isn't there, since one that runs without its name would
/// have a second started beside it. Where the bus can't start one, as
/// with no session bus, or no service file where CtrlAssist was only
/// built, this says so in the log and returns `false`.
pub async fn ask(name: &'static str, socket: &Path) -> bool {
    if !is_users_own(socket) {
        return false;
    }
    match zbus::Connection::session().await {
        Ok(connection) => ask_on(&connection, name).await,
        Err(error) => {
            info!(%error, name, "a service isn't running, and there is no session bus to ask for it");
            false
        }
    }
}

/// [`ask`] on a connection already made.
async fn ask_on(connection: &zbus::Connection, name: &'static str) -> bool {
    let service = zbus::names::WellKnownName::from_static_str_unchecked(name);
    let bus = match zbus::fdo::DBusProxy::new(connection).await {
        Ok(bus) => bus,
        Err(error) => {
            info!(%error, name, "a service isn't running, and the session bus can't be asked for it");
            return false;
        }
    };
    let started = bus.start_service_by_name(service.clone(), 0).await;
    // Asked apart from the start: a bus with no service file for the
    // name refuses to start it even where a service holds it.
    let held = bus.name_has_owner(service.into()).await.unwrap_or(false);
    match started {
        Ok(_) => info!(
            name,
            held, "a service wasn't running; the session bus was asked for it"
        ),
        Err(error) => {
            info!(%error, name, held, "a service wasn't running, and the session bus started none");
        }
    }
    held
}

#[cfg(test)]
mod tests {
    use super::*;

    const NAME: &str = ctrlassist_protocol::DAEMON_BUS_NAME;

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
    /// which the dev shell doesn't carry, and `test` then says it was
    /// skipped and why.
    fn private_bus(test: &str) -> Option<PrivateBus> {
        use std::io::{BufRead as _, Write as _};
        let spawned = std::process::Command::new("dbus-daemon")
            .args(["--session", "--nofork", "--print-address=1"])
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::null())
            .spawn();
        let Ok(mut child) = spawned else {
            let _ = writeln!(
                std::io::stderr(),
                "SKIPPED {test}: dbus-daemon isn't on PATH, for a bus of the test's own"
            );
            return None;
        };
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
        let Some(bus) = private_bus("the_name_is_one_daemon_s_until_it_gives_it_up") else {
            return;
        };
        let Taken::Ours(first) = take_on(connect(&bus).await, NAME).await else {
            panic!("the name is free on a bus of the test's own");
        };
        assert!(matches!(
            take_on(connect(&bus).await, NAME).await,
            Taken::Held
        ));
        let kept = first.connection.clone();
        first.release().await;
        assert!(matches!(
            take_on(connect(&bus).await, NAME).await,
            Taken::Ours(_)
        ));
        drop(kept);
    }

    /// Asked for a daemon, a bus with one holding the name says so at
    /// once, and a bus with no service file for it starts none.
    #[tokio::test]
    async fn the_bus_answers_for_a_daemon_that_holds_the_name_and_starts_none_it_has_no_file_for() {
        let Some(bus) = private_bus("the_bus_answers_for_a_daemon_that_holds_the_name") else {
            return;
        };
        let client = connect(&bus).await;
        assert!(!ask_on(&client, NAME).await);
        let _daemon = take_on(connect(&bus).await, NAME).await;
        assert!(ask_on(&client, NAME).await);
    }

    /// Only the socket in the user's own runtime directory is theirs: no
    /// other, and none for a user with no such directory.
    #[test]
    fn only_the_socket_in_the_users_runtime_directory_is_their_own() {
        let own = Path::new("/run/user/1000/ctrlassist/zenoh.sock");
        assert!(is_the_same(Some(own), own));
        assert!(!is_the_same(Some(own), Path::new("/nowhere/zenoh.sock")));
        assert!(!is_the_same(None, own));
    }

    /// A client of a socket that isn't the user's own asks no bus. On
    /// a machine with no session bus this passes without the rule too:
    /// the test above holds the rule itself.
    #[tokio::test]
    async fn a_client_of_another_socket_asks_no_bus() {
        assert!(!ask(NAME, Path::new("/nowhere/zenoh.sock")).await);
    }

    /// A daemon on a socket that isn't the user's own takes no name,
    /// and reaches for no bus.
    #[tokio::test]
    async fn a_daemon_on_another_socket_takes_no_name() {
        assert!(matches!(
            take(NAME, Path::new("/nowhere/zenoh.sock")).await,
            Taken::Unasked
        ));
    }
}
