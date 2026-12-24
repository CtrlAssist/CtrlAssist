//! zenoh session configuration for the daemon, which listens on a Unix
//! socket, and for its clients, which only connect.
//!
//! Multicast and gossip scouting are turned off in every config:
//! sessions use explicit endpoints only and never discover each other
//! over the LAN.

use std::ffi::OsString;
use std::fmt;
use std::path::{Path, PathBuf};

use zenoh::Config;

/// The error for a session config that couldn't be built.
#[derive(Debug)]
#[non_exhaustive]
pub enum ConfigError {
    /// The socket path isn't valid UTF-8, which a zenoh endpoint
    /// requires.
    NonUtf8Path(PathBuf),
    /// zenoh rejected a config value.
    Rejected {
        /// The config key.
        key: String,
        /// The rejected value.
        value: String,
        /// zenoh's reason.
        source: zenoh::Error,
    },
}

impl fmt::Display for ConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NonUtf8Path(path) => write!(
                f,
                "socket path {} isn't valid UTF-8, which a zenoh endpoint needs",
                path.display()
            ),
            Self::Rejected { key, value, .. } => {
                write!(f, "zenoh rejected the config value {value} for {key}")
            }
        }
    }
}

impl std::error::Error for ConfigError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::NonUtf8Path(_) => None,
            Self::Rejected { source, .. } => Some(source.as_ref()),
        }
    }
}

type Result<T> = std::result::Result<T, ConfigError>;

/// The error for a default socket path that can't be determined,
/// because there is no user runtime directory to hold the socket:
/// `XDG_RUNTIME_DIR` isn't set, or isn't an absolute path.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct NoRuntimeDirectory;

impl fmt::Display for NoRuntimeDirectory {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("XDG_RUNTIME_DIR isn't set to an absolute path, so there is no default socket")
    }
}

impl std::error::Error for NoRuntimeDirectory {}

/// Returns the path of the daemon's socket under the runtime directory
/// given by `XDG_RUNTIME_DIR`, or `None` if the value is absent or
/// isn't an absolute path. The XDG base-directory rules ignore any
/// value that isn't absolute.
fn runtime_socket(xdg_runtime_dir: Option<OsString>) -> Option<PathBuf> {
    let directory = xdg_runtime_dir
        .map(PathBuf::from)
        .filter(|directory| directory.is_absolute())?;
    Some(directory.join("ctrlassist").join("zenoh.sock"))
}

/// Returns the default path of the daemon's socket,
/// `$XDG_RUNTIME_DIR/ctrlassist/zenoh.sock`.
///
/// The login manager creates the runtime directory for one user alone,
/// which is what keeps other users out. There is no fallback location
/// for that reason: a fixed path in a directory that users share could
/// be bound by another user first.
///
/// # Errors
///
/// Fails if `XDG_RUNTIME_DIR` isn't set to an absolute path. The daemon
/// must then be told where to listen, and its clients where to connect.
pub fn default_socket_path() -> std::result::Result<PathBuf, NoRuntimeDirectory> {
    runtime_socket(std::env::var_os("XDG_RUNTIME_DIR")).ok_or(NoRuntimeDirectory)
}

/// Builds the daemon's config: router mode, listening on `socket`.
///
/// A router relays what one client declares to the others, which is how
/// the window reaches the tray. Timestamping is on, because the
/// advanced publishers' caches order and replay samples by timestamp.
///
/// # Errors
///
/// Fails if `socket` isn't valid UTF-8, or if zenoh rejects a config
/// value.
pub fn router_config(socket: &Path) -> Result<Config> {
    let mut config = base_config()?;
    insert(&mut config, "mode", "\"router\"")?;
    insert(&mut config, "listen/endpoints", &endpoint_list(&[socket])?)?;
    insert(&mut config, "timestamping/enabled", "true")?;
    Ok(config)
}

/// Builds a client's config: client mode, connecting to `socket` in a
/// single attempt.
///
/// `zenoh::open` fails at once if nothing is listening, because a
/// client's `connect.timeout_ms` is 0 (no retry) unless set otherwise.
/// A command opens its session with this config, and a client's
/// connection uses it each time the daemon's socket appears.
///
/// # Errors
///
/// Fails if `socket` isn't valid UTF-8, or if zenoh rejects a config
/// value.
pub fn client_config(socket: &Path) -> Result<Config> {
    let mut config = base_config()?;
    insert(&mut config, "mode", "\"client\"")?;
    insert(&mut config, "connect/endpoints", &endpoint_list(&[socket])?)?;
    Ok(config)
}

/// Builds a client's config that keeps retrying until a daemon
/// listening on `socket` admits the session.
///
/// zenoh retries on its own timer, first after one second and then at
/// longer intervals of up to four. `zenoh::open` blocks its thread
/// until the session is admitted, so it is given a thread of its own. A
/// client's connection falls back to this config where no event says
/// when to try next.
///
/// # Errors
///
/// Fails if `socket` isn't valid UTF-8, or if zenoh rejects a config
/// value.
pub fn client_config_retrying(socket: &Path) -> Result<Config> {
    let mut config = client_config(socket)?;
    insert(&mut config, "connect/timeout_ms", "-1")?;
    Ok(config)
}

fn base_config() -> Result<Config> {
    let mut config = Config::default();
    insert(&mut config, "scouting/multicast/enabled", "false")?;
    insert(&mut config, "scouting/gossip/enabled", "false")?;
    Ok(config)
}

fn insert(config: &mut Config, key: &str, value: &str) -> Result<()> {
    config
        .insert_json5(key, value)
        .map_err(|source| ConfigError::Rejected {
            key: key.to_owned(),
            value: value.to_owned(),
            source,
        })
}

/// Encodes `sockets` as a JSON list of zenoh endpoints for
/// `insert_json5`. Each caller passes a single socket.
fn endpoint_list(sockets: &[&Path]) -> Result<String> {
    let endpoints = sockets
        .iter()
        .map(|socket| {
            let path = socket
                .to_str()
                .ok_or_else(|| ConfigError::NonUtf8Path(socket.to_path_buf()))?;
            Ok(format!("unixsock-stream/{path}"))
        })
        .collect::<Result<Vec<_>>>()?;
    Ok(serde_json::to_string(&endpoints)
        .expect("a list of strings serializes, because JSON can encode any string"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn endpoint_list_embeds_absolute_path() {
        let list = endpoint_list(&[Path::new("/run/user/1000/ctrlassist/zenoh.sock")]).unwrap();
        assert_eq!(
            list,
            r#"["unixsock-stream//run/user/1000/ctrlassist/zenoh.sock"]"#
        );
    }

    /// Checks that the default socket is under an absolute runtime
    /// directory. If `XDG_RUNTIME_DIR` is unset, empty or relative,
    /// there is no default socket, and no shared directory is used
    /// instead.
    #[test]
    fn the_default_socket_needs_an_absolute_runtime_directory() {
        assert_eq!(
            runtime_socket(Some("/run/user/1000".into())),
            Some(PathBuf::from("/run/user/1000/ctrlassist/zenoh.sock"))
        );
        for absent in [None, Some(OsString::new()), Some("run/user/1000".into())] {
            assert_eq!(runtime_socket(absent), None);
        }
        let said = NoRuntimeDirectory.to_string();
        assert!(said.contains("XDG_RUNTIME_DIR"), "{said}");
    }

    #[test]
    fn configs_build() {
        let socket = Path::new("/tmp/ctrlassist-test.sock");
        router_config(socket).unwrap();
        client_config(socket).unwrap();
        client_config_retrying(socket).unwrap();
    }

    #[test]
    fn a_non_utf8_socket_path_is_a_typed_error() {
        use std::os::unix::ffi::OsStrExt;
        let socket = Path::new(std::ffi::OsStr::from_bytes(b"/tmp/\xff.sock"));
        assert!(matches!(
            client_config(socket),
            Err(ConfigError::NonUtf8Path(path)) if path == socket
        ));
    }
}
