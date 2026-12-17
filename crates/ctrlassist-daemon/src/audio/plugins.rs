//! Finding the one plugin of PipeWire's that its client can't start
//! without, which holds its event loop.

#![expect(
    unsafe_code,
    reason = "the client reads where the plugins are from the environment, set before any thread starts"
)]

use std::path::{Path, PathBuf};

/// No directory that PipeWire's plugins could be in has the one the
/// client needs, so there is no audio.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct PluginsMissing {
    /// The directories checked, in search order.
    pub searched: Vec<PathBuf>,
}

impl std::fmt::Display for PluginsMissing {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let searched: Vec<String> = self
            .searched
            .iter()
            .map(|dir| dir.display().to_string())
            .collect();
        write!(
            f,
            "PipeWire isn't installed, or not where it was looked for ({}); SPA_PLUGIN_DIR can name its spa-0.2 directory",
            searched.join(", ")
        )
    }
}

impl std::error::Error for PluginsMissing {}

/// What to do about `SPA_PLUGIN_DIR` before the client starts.
#[derive(Debug, PartialEq, Eq)]
enum Plan {
    /// The one given has the plugin: leave it.
    Keep,
    /// Point the client at these directories, in search order.
    Point(Vec<PathBuf>),
}

/// Decides where the client should look: a `given` list is kept if any
/// entry has the plugin, and otherwise the `candidates` that have it are
/// used.
fn plan(
    given: Option<Vec<PathBuf>>,
    candidates: Vec<PathBuf>,
    has_plugin: impl Fn(&Path) -> bool,
) -> Result<Plan, PluginsMissing> {
    if let Some(given) = given {
        return if given.iter().any(|dir| has_plugin(dir)) {
            Ok(Plan::Keep)
        } else {
            Err(PluginsMissing { searched: given })
        };
    }
    let usable: Vec<PathBuf> = candidates
        .iter()
        .filter(|dir| has_plugin(dir))
        .cloned()
        .collect();
    if usable.is_empty() {
        Err(PluginsMissing {
            searched: candidates,
        })
    } else {
        Ok(Plan::Point(usable))
    }
}

/// Where the plugins may be, in search order and each once: `baked`, where
/// pkg-config had them when this was built, a Nix store path for a Nix
/// build; Debian's and Ubuntu's `/usr/lib/<triple>/spa-0.2` among
/// `usr_lib`, the entries of `/usr/lib`, for this program's `arch` only,
/// since another's would be found and then not load; then Arch's and
/// Fedora's, and NixOS's, whose installed PipeWire is there for a program
/// built without knowing of one.
fn candidates(
    baked: Option<&str>,
    usr_lib: impl IntoIterator<Item = PathBuf>,
    arch: &str,
) -> Vec<PathBuf> {
    let triple = format!("{arch}-");
    let mut multiarch: Vec<PathBuf> = usr_lib
        .into_iter()
        .filter(|entry| {
            entry
                .file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.starts_with(&triple))
        })
        .map(|entry| entry.join("spa-0.2"))
        .collect();
    multiarch.sort();
    let fixed = [
        "/usr/lib/spa-0.2",
        "/usr/lib64/spa-0.2",
        "/run/current-system/sw/lib/spa-0.2",
    ]
    .map(PathBuf::from);
    let mut dirs: Vec<PathBuf> = Vec::new();
    for dir in baked
        .map(PathBuf::from)
        .into_iter()
        .chain(multiarch)
        .chain(fixed)
    {
        if !dirs.contains(&dir) {
            dirs.push(dir);
        }
    }
    dirs
}

fn has_support(dir: &Path) -> bool {
    dir.join("support/libspa-support.so").is_file()
}

/// Points the PipeWire client at plugins that are really there, or says
/// that there are none. The client looks where `SPA_PLUGIN_DIR` says, or
/// else where they were when it was built, and panics if the one it needs
/// isn't there; a package built on one distribution rarely matches the
/// next.
///
/// # Errors
///
/// Fails if no directory has the plugin: there is then no audio.
///
/// # Safety
///
/// It calls [`std::env::set_var`], so no other thread may exist yet: call
/// it from `main`, before anything starts one.
pub(crate) unsafe fn point_at_plugins() -> Result<(), PluginsMissing> {
    let given = std::env::var_os("SPA_PLUGIN_DIR")
        .map(|given| std::env::split_paths(&given).collect::<Vec<_>>());
    let usr_lib: Vec<PathBuf> = std::fs::read_dir("/usr/lib")
        .map(|entries| entries.flatten().map(|entry| entry.path()).collect())
        .unwrap_or_default();
    let candidates = candidates(
        option_env!("CTRLASSIST_SPA_PLUGINDIR"),
        usr_lib,
        std::env::consts::ARCH,
    );
    match plan(given, candidates, has_support)? {
        Plan::Keep => Ok(()),
        Plan::Point(dirs) => {
            let joined = std::env::join_paths(&dirs)
                .expect("the plugin directories hold no ':' because pkg-config and /usr/lib name none that do");
            // SAFETY: by this function's contract no other thread exists
            // yet, so nothing reads or writes the environment meanwhile.
            unsafe { std::env::set_var("SPA_PLUGIN_DIR", joined) };
            Ok(())
        }
    }
}

/// Whether the client can start in a process that hasn't been pointed at
/// any plugins, as the tests' can't be: the build's own answer holds, and
/// nothing in the environment overrides it.
#[cfg(test)]
pub(super) fn baked_are_there() -> bool {
    std::env::var_os("SPA_PLUGIN_DIR").is_none()
        && option_env!("CTRLASSIST_SPA_PLUGINDIR").is_some_and(|dir| has_support(Path::new(dir)))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The build's answer first, then this architecture's directories,
    /// then the fixed ones, each once.
    #[test]
    fn the_places_looked_in_are_in_order_and_once_each() {
        let usr_lib = [
            "/usr/lib/x86_64-linux-gnu",
            "/usr/lib/i386-linux-gnu",
            "/usr/lib/firmware",
        ]
        .map(PathBuf::from);
        assert_eq!(
            candidates(Some("/usr/lib64/spa-0.2"), usr_lib.clone(), "x86_64"),
            [
                "/usr/lib64/spa-0.2",
                "/usr/lib/x86_64-linux-gnu/spa-0.2",
                "/usr/lib/spa-0.2",
                "/run/current-system/sw/lib/spa-0.2"
            ]
            .map(PathBuf::from)
        );
        assert_eq!(
            candidates(None, usr_lib, "x86_64"),
            [
                "/usr/lib/x86_64-linux-gnu/spa-0.2",
                "/usr/lib/spa-0.2",
                "/usr/lib64/spa-0.2",
                "/run/current-system/sw/lib/spa-0.2"
            ]
            .map(PathBuf::from)
        );
    }

    /// A list given is kept when it has the plugin, and reported when it
    /// doesn't; otherwise only the places that have it are used, and none
    /// having it reports what was searched.
    #[test]
    fn a_list_given_is_respected_and_the_plugin_is_needed() {
        let good = PathBuf::from("/good");
        let has = |dir: &Path| dir == Path::new("/good");
        assert_eq!(
            plan(Some(vec!["/bad".into(), good.clone()]), vec![], has),
            Ok(Plan::Keep)
        );
        let missing = plan(Some(vec!["/bad".into()]), vec![good.clone()], has).unwrap_err();
        assert_eq!(missing.searched, vec![PathBuf::from("/bad")]);
        assert_eq!(
            plan(None, vec!["/bad".into(), good.clone()], has),
            Ok(Plan::Point(vec![good]))
        );
        let missing = plan(None, vec!["/bad".into()], has).unwrap_err();
        assert_eq!(
            missing.to_string(),
            "PipeWire isn't installed, or not where it was looked for (/bad); SPA_PLUGIN_DIR can name its spa-0.2 directory"
        );
    }
}
