//! The definitions CtrlAssist's daemon and its clients share: the
//! profile format, and the control plane's keys, payloads and rpcs.
//!
//! The control plane's patterns are TisVlay's: rpcs declared once in a
//! table, calls that wait for a matching service, typed wire errors,
//! and a `major.minor` version check between client and daemon.

pub mod binding;
#[cfg(feature = "transport")]
pub mod bootstrap;
pub mod call;
#[cfg(feature = "transport")]
pub mod caller;
pub mod endpoint;
pub mod error;
pub mod form;
#[cfg_attr(
    not(feature = "transport"),
    allow(
        dead_code,
        reason = "an rpc's key is built and parsed only by what serves and calls it"
    )
)]
pub mod keys;
pub mod payload;
pub mod profile;
pub mod rpc;
#[cfg(feature = "transport")]
pub mod serve;
#[cfg(feature = "transport")]
pub mod socket_watch;
pub mod stream;

/// This crate's version, which identifies the protocol that the daemon
/// and every client built from the crate speak. The daemon reports it
/// in `rpc::ServiceInfo::version`, and clients compare it with
/// [`is_compatible`].
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// The app ID. It is the settings window's name on the session bus and
/// as a Wayland client, and the name of its desktop entry and of the
/// service file the bus starts it from. The tray uses it to ask for the
/// window.
pub const APP_ID: &str = "io.github.ctrlassist.CtrlAssist";

/// The object path at which the window serves its interfaces on the
/// session bus: the app ID written as a path.
pub const APP_OBJECT_PATH: &str = "/io/github/ctrlassist/CtrlAssist";

/// The daemon's name on the session bus. It is under the app ID, as a
/// sandbox requires.
///
/// The daemon that serves the user's own socket takes the name once
/// that socket is listening, where there is a session bus, and gives it
/// up before it stops. The bus can therefore start a
/// daemon for a client that finds none, and the bus's answer tells the
/// client when to connect.
pub const DAEMON_BUS_NAME: &str = "io.github.ctrlassist.CtrlAssist.Daemon";

/// The tray's name on the session bus, by which the bus starts a tray
/// for a window that finds none.
///
/// The tray's icon isn't registered under this name: a panel is given
/// the bus connection's own name instead.
pub const TRAY_BUS_NAME: &str = "io.github.ctrlassist.CtrlAssist.Tray";

/// Returns whether a peer at version `theirs` speaks the same protocol
/// as one at version `ours`, which is when both have the same
/// `major.minor`.
///
/// Releases change the protocol only in a minor bump, so patch releases
/// stay compatible. A pre-release (such as `0.5.0-rc.1`) may still
/// change before its final release, so it is compatible only with
/// exactly itself. Build metadata (`+…`) is ignored, and a version
/// that isn't valid semver is incompatible.
pub fn is_compatible(ours: &str, theirs: &str) -> bool {
    let (Some(ours), Some(theirs)) = (Version::parse(ours), Version::parse(theirs)) else {
        return false;
    };
    if ours.pre.is_some() || theirs.pre.is_some() {
        return ours == theirs;
    }
    (ours.major, ours.minor) == (theirs.major, theirs.minor)
}

/// A semver version, without its build metadata.
#[derive(PartialEq, Eq)]
struct Version<'a> {
    major: u64,
    minor: u64,
    patch: u64,
    pre: Option<&'a str>,
}

impl<'a> Version<'a> {
    /// Parses `major.minor.patch[-pre][+build]` strictly, and returns
    /// `None` for anything else.
    ///
    /// The numbers have no leading zeros. The pre-release and the build
    /// are dot-separated identifiers of ASCII alphanumerics and
    /// hyphens, and a numeric identifier in the pre-release has no
    /// leading zeros either.
    fn parse(version: &'a str) -> Option<Self> {
        let (version, build) = match version.split_once('+') {
            Some((version, build)) => (version, Some(build)),
            None => (version, None),
        };
        if build.is_some_and(|build| !is_identifier_list(build, false)) {
            return None;
        }
        let (core, pre) = match version.split_once('-') {
            Some((core, pre)) => (core, Some(pre)),
            None => (version, None),
        };
        if pre.is_some_and(|pre| !is_identifier_list(pre, true)) {
            return None;
        }
        let mut numbers = core.split('.').map(number);
        let version = Self {
            major: numbers.next()??,
            minor: numbers.next()??,
            patch: numbers.next()??,
            pre,
        };
        numbers.next().is_none().then_some(version)
    }
}

/// Parses a numeric version part: digits only, with no leading zero.
fn number(part: &str) -> Option<u64> {
    let digits = !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit());
    let leading_zero = part.len() > 1 && part.starts_with('0');
    if digits && !leading_zero {
        part.parse().ok()
    } else {
        None
    }
}

/// Returns whether `list` consists of dot-separated, non-empty
/// identifiers of ASCII alphanumerics and hyphens. In a pre-release, a
/// numeric identifier must also have no leading zero.
fn is_identifier_list(list: &str, pre_release: bool) -> bool {
    list.split('.').all(|id| {
        let charset = !id.is_empty() && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-');
        let numeric = id.bytes().all(|b| b.is_ascii_digit());
        charset && !(pre_release && numeric && number(id).is_none())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_same_release_line_is_compatible() {
        assert!(is_compatible("0.4.0", "0.4.7"));
        assert!(is_compatible("0.4.0", "0.4.7+build.5"));
        assert!(!is_compatible("0.4.0", "0.5.0"));
        assert!(!is_compatible("0.4.0", "1.4.0"));
        assert!(is_compatible(VERSION, VERSION));
    }

    /// Checks that a pre-release is compatible only with exactly
    /// itself, build metadata aside, because it may still change before
    /// its final release.
    #[test]
    fn a_pre_release_is_compatible_only_with_itself() {
        assert!(is_compatible("0.5.0-rc.1", "0.5.0-rc.1"));
        assert!(is_compatible("0.5.0-rc.1", "0.5.0-rc.1+abc"));
        assert!(!is_compatible("0.5.0-rc.1", "0.5.0"));
        assert!(!is_compatible("0.5.3", "0.5.0-rc.1"));
        assert!(!is_compatible("0.5.0-rc.1", "0.5.0-rc.2"));
    }

    /// Checks that anything that isn't valid semver is incompatible,
    /// and is never guessed at.
    #[test]
    fn malformed_versions_are_incompatible() {
        for bad in [
            "",
            "garbage",
            "0.4",
            "0.4.0.1",
            "0-4",
            "1+2",
            "00.4.0",
            "0.04.0",
            "0.4.0-",
            "0.4.0-rc..1",
            "0.4.0-rc.01",
            "0.4.0+",
            "0.4.0+bu ild",
            "v0.4.0",
        ] {
            assert!(
                !is_compatible("0.4.0", bad),
                "{bad:?} should be incompatible"
            );
            assert!(
                !is_compatible(bad, "0.4.0"),
                "{bad:?} should be incompatible"
            );
        }
    }

    /// Checks that a `ServiceInfo` with fields added by a later release
    /// still decodes, because the handshake's format is frozen.
    #[test]
    fn service_info_decodes_with_fields_it_doesnt_know() {
        let info: rpc::ServiceInfo =
            serde_json::from_str(r#"{"version":"0.9.0","added_later":true}"#).unwrap();
        assert_eq!(info.version, "0.9.0");
    }
}
