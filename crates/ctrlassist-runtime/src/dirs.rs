//! The user's own directories, and a path a command was given or else
//! its default.

use std::ffi::OsString;
use std::path::PathBuf;

use anyhow::{Result, anyhow};

/// One of the user's own directories can't be found: neither its
/// variable nor `HOME` is set to an absolute path.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct NoUserDirectory {
    variable: &'static str,
    kind: &'static str,
}

impl std::fmt::Display for NoUserDirectory {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "neither {} nor HOME is set to an absolute path, so there is no default {} directory",
            self.variable, self.kind
        )
    }
}

impl std::error::Error for NoUserDirectory {}

/// The directory `variable` holds, if that is an absolute path, or
/// `fallback` under `home`, if that is one. None with neither: no
/// directory users share stands in for one of the user's own, where
/// another user could leave files to be read as this user's.
fn user_directory(
    variable: Option<OsString>,
    home: Option<OsString>,
    fallback: &str,
) -> Option<PathBuf> {
    let absolute =
        |value: Option<OsString>| value.map(PathBuf::from).filter(|path| path.is_absolute());
    absolute(variable).or_else(|| absolute(home).map(|home| home.join(fallback)))
}

/// Where a daemon keeps what it remembers between runs when it isn't
/// told: `$XDG_STATE_HOME/ctrlassist`, or `~/.local/state/ctrlassist`
/// where that isn't set.
///
/// # Errors
///
/// Fails if neither `XDG_STATE_HOME` nor `HOME` is set to an absolute
/// path.
pub fn default_state_dir() -> Result<PathBuf, NoUserDirectory> {
    user_directory(
        std::env::var_os("XDG_STATE_HOME"),
        std::env::var_os("HOME"),
        ".local/state",
    )
    .map(|directory| directory.join("ctrlassist"))
    .ok_or(NoUserDirectory {
        variable: "XDG_STATE_HOME",
        kind: "state",
    })
}

/// Where a daemon keeps the profiles when it isn't told, and where the
/// tray and the window keep their own files beside them:
/// `$XDG_CONFIG_HOME/ctrlassist`, or `~/.config/ctrlassist` where that
/// isn't set.
///
/// # Errors
///
/// Fails if neither `XDG_CONFIG_HOME` nor `HOME` is set to an absolute
/// path.
pub fn default_config_dir() -> Result<PathBuf, NoUserDirectory> {
    user_directory(
        std::env::var_os("XDG_CONFIG_HOME"),
        std::env::var_os("HOME"),
        ".config",
    )
    .map(|directory| directory.join("ctrlassist"))
    .ok_or(NoUserDirectory {
        variable: "XDG_CONFIG_HOME",
        kind: "configuration",
    })
}

/// The path a command was `given` for `flag`, or else the default.
///
/// # Errors
///
/// Fails if nothing was given and there is no default, saying why there
/// is none and naming the flag that gives one.
pub fn given_or<E: std::fmt::Display>(
    given: Option<PathBuf>,
    default: impl FnOnce() -> Result<PathBuf, E>,
    flag: &str,
) -> Result<PathBuf> {
    match given {
        Some(given) => Ok(given),
        None => default().map_err(|error| anyhow!("{error}: pass {flag}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One of the user's directories is where its variable says, or
    /// under the home directory, or nowhere: a value that isn't an
    /// absolute path counts as unset, and no shared directory stands in.
    #[test]
    fn a_user_directory_is_the_user_s_own_or_none() {
        let some = |value: &str| Some(OsString::from(value));
        assert_eq!(
            user_directory(some("/srv/state"), some("/home/sam"), ".local/state"),
            Some(PathBuf::from("/srv/state"))
        );
        for unset in [None, some(""), some("state")] {
            assert_eq!(
                user_directory(unset.clone(), some("/home/sam"), ".local/state"),
                Some(PathBuf::from("/home/sam/.local/state"))
            );
            for homeless in [None, some(""), some("sam")] {
                assert_eq!(user_directory(unset.clone(), homeless, ".config"), None);
            }
        }
    }

    /// A path a command wasn't given is the default, and with no default
    /// the refusal says why there is none and names the flag.
    #[test]
    fn a_path_not_given_and_without_a_default_is_refused_by_its_flag() {
        let given = PathBuf::from("/srv/pads.sock");
        let default = PathBuf::from("/run/user/1000/ctrlassist/zenoh.sock");
        let found = || Ok::<_, NoUserDirectory>(default.clone());
        let none = || {
            Err(NoUserDirectory {
                variable: "XDG_STATE_HOME",
                kind: "state",
            })
        };
        assert_eq!(
            given_or(Some(given.clone()), found, "--socket").unwrap(),
            given
        );
        assert_eq!(
            given_or(Some(given.clone()), none, "--socket").unwrap(),
            given
        );
        assert_eq!(given_or(None, found, "--socket").unwrap(), default);
        let refusal = given_or(None, none, "--state-dir").unwrap_err().to_string();
        assert_eq!(
            refusal,
            "neither XDG_STATE_HOME nor HOME is set to an absolute path, so there is no default state directory: pass --state-dir"
        );
    }
}
