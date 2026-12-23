//! `ctrlassist system install` and `system remove`: the device access a
//! package gives, put on a system by an AppImage, which installs nothing.
//!
//! It is the packages' own udev rule and list of kernel modules, under
//! `/etc`, where an administrator's files go. Nothing of CtrlAssist's
//! runs by them: udev and systemd read them, so they work on with the
//! AppImage moved or deleted, and serve a Flatpak just as well.
//!
//! The files have names of their own. Under the packages' names they would
//! be read in place of the packages', also once a package brings a newer
//! rule: of files with one name udev and systemd read only that in `/etc`.
//!
//! A file somebody else wrote is never touched. One written here is known
//! by its first line, or by holding just what the packages' does, as one
//! put there by hand from the user guide's text.

use std::fs::{self, OpenOptions, Permissions};
use std::io;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use anyhow::{Context as _, bail};

use crate::{appimage, durable};

/// The first line of the rule and the module list written here.
const MARK: &str =
    "# Written by `ctrlassist system install`; `ctrlassist system remove` takes it away.\n";

const RULE_TEXT: &str = include_str!("../../../packaging/udev/70-ctrlassist.rules");
const MODULES_TEXT: &str = include_str!("../../../packaging/modules-load/ctrlassist.conf");

/// Where the rule and the module list go, under the root. The rule sorts
/// just before the packages', whose word is then the last, and like it
/// before systemd's `73-seat-late.rules`.
const RULE_PATH: &str = "etc/udev/rules.d/70-ctrlassist-local.rules";
const MODULES_PATH: &str = "etc/modules-load.d/ctrlassist-local.conf";

/// The same two under the packages' names, as the user guide once had
/// them put there by hand.
const BY_HAND_PATHS: [&str; 2] = [HAND_RULE_PATH, "etc/modules-load.d/ctrlassist.conf"];
const HAND_RULE_PATH: &str = "etc/udev/rules.d/70-ctrlassist.rules";

/// Where a package puts its rule, under the root. The second is the
/// first again wherever `/lib` is a link.
const PACKAGED: [&str; 2] = [
    "usr/lib/udev/rules.d/70-ctrlassist.rules",
    "lib/udev/rules.d/70-ctrlassist.rules",
];

/// What SteamOS keeps of `/etc` across an update beyond its own list: the
/// files named by those in this directory, a path to a line.
const KEEP_DIR: &str = "etc/atomic-update.conf.d";
const KEEP_PATH: &str = "etc/atomic-update.conf.d/ctrlassist.conf";
const KEEP_TEXT: &str =
    "/etc/udev/rules.d/70-ctrlassist-local.rules\n/etc/modules-load.d/ctrlassist-local.conf\n";

/// The user guide's steps for a Flatpak, which can't change its host.
const BY_HAND: &str =
    "https://ctrlassist.readthedocs.io/en/stable/experimental/flatpak.html#flatpak-udev-rule";

/// What a command changed.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Changed {
    /// The files written, or removed.
    pub files: Vec<PathBuf>,
    /// What couldn't be put into effect at once, a line each. The next
    /// boot does it.
    pub waiting: Vec<String>,
}

/// Runs a program of the host's, for what it prints as it fails.
type Run<'a> = &'a mut dyn FnMut(&str, &[&str]) -> Result<(), String>;

/// Gives the person at the machine the access virtual pads are made with,
/// now and at each boot.
///
/// # Errors
///
/// Fails in a Flatpak, where a package gives that access already, where
/// a file of the same name is somebody else's, and where the files can't
/// be written, as by anyone but root.
pub fn install() -> anyhow::Result<Changed> {
    install_under(Path::new("/"), &mut run)
}

/// Takes away what [`install`] put there.
///
/// # Errors
///
/// Fails in a Flatpak, where a file of the same name is somebody else's,
/// and where the files can't be removed, as by anyone but root.
pub fn remove() -> anyhow::Result<Changed> {
    remove_under(Path::new("/"), &mut run)
}

fn install_under(root: &Path, run: Run<'_>) -> anyhow::Result<Changed> {
    refuse_a_flatpak(root)?;
    if let Some(packaged) = packaged(root) {
        let ours = if root.join(RULE_PATH).exists() {
            ". The copy under /etc isn't needed any more: `system remove` takes it away"
        } else {
            ""
        };
        bail!(
            "CtrlAssist is installed, and {} gives this access already{ours}",
            packaged.display()
        );
    }
    let mut files = vec![
        (root.join(RULE_PATH), format!("{MARK}{RULE_TEXT}")),
        (root.join(MODULES_PATH), format!("{MARK}{MODULES_TEXT}")),
    ];
    if root.join(KEEP_DIR).is_dir() {
        files.push((root.join(KEEP_PATH), KEEP_TEXT.to_string()));
    }
    // Every file is looked at before any is written.
    for (path, _) in &files {
        there(path)?;
    }
    let mut changed = Changed::default();
    for (path, text) in files {
        if fs::read_to_string(&path).is_ok_and(|there| there == text) {
            continue;
        }
        durable::write(&path, &text)
            // Root's umask may be one that shuts others out.
            .and_then(|()| fs::set_permissions(&path, Permissions::from_mode(0o644)))
            .map_err(|error| explained(&error, "writing", &path))?;
        changed.files.push(path);
    }
    for module in modules() {
        if let Err(error) = run("modprobe", &[module]) {
            changed
                .waiting
                .push(format!("the module {module} wasn't loaded: {error}"));
        }
    }
    changed.waiting.extend(apply(run));
    Ok(changed)
}

fn remove_under(root: &Path, run: Run<'_>) -> anyhow::Result<Changed> {
    refuse_a_flatpak(root)?;
    let mut ours = Vec::new();
    for path in [RULE_PATH, MODULES_PATH, KEEP_PATH].map(|path| root.join(path)) {
        if there(&path)? {
            ours.push(path);
        }
    }
    for path in BY_HAND_PATHS.map(|path| root.join(path)) {
        // Another's file of that name is no business of this command's.
        if is_in_etc(root, &path) && there(&path).unwrap_or(false) {
            ours.push(path);
        }
    }
    let mut changed = Changed::default();
    for path in ours {
        durable::remove(&path).map_err(|error| explained(&error, "removing", &path))?;
        changed.files.push(path);
    }
    if !changed.files.is_empty() {
        changed.waiting = apply(run);
    }
    Ok(changed)
}

fn refuse_a_flatpak(root: &Path) -> anyhow::Result<()> {
    if root.join(".flatpak-info").exists() {
        bail!("a Flatpak can't change the system it runs on. What to do by hand: {BY_HAND}");
    }
    Ok(())
}

/// The rule a package installed, if one did, or a NixOS configuration,
/// whose `/etc` leads to it in the store.
fn packaged(root: &Path) -> Option<PathBuf> {
    let configured = root.join(HAND_RULE_PATH);
    PACKAGED
        .iter()
        .map(|path| root.join(path))
        .find(|rule| rule.exists())
        .or_else(|| (configured.exists() && !is_in_etc(root, &configured)).then_some(configured))
}

/// Whether the file at `path` is itself under `/etc`, and not elsewhere
/// with a link there leading to it.
fn is_in_etc(root: &Path, path: &Path) -> bool {
    match (fs::canonicalize(root.join("etc")), fs::canonicalize(path)) {
        (Ok(etc), Ok(real)) => real.starts_with(etc),
        _ => false,
    }
}

/// Whether the file at `path` is there, to be replaced or removed. One
/// that is somebody else's is an error.
fn there(path: &Path) -> anyhow::Result<bool> {
    match fs::read(path) {
        Ok(text) if is_ours(&text) => Ok(true),
        Ok(_) => bail!(
            "{} is there already and wasn't written by `ctrlassist system install`: move it away first",
            path.display()
        ),
        // A link to nothing is somebody's too.
        Err(error) if error.kind() == io::ErrorKind::NotFound && !path.is_symlink() => Ok(false),
        Err(error) => Err(error).with_context(|| format!("reading {}", path.display())),
    }
}

/// Whether `text` is of a file written here, or by hand from the guide.
fn is_ours(text: &[u8]) -> bool {
    text.starts_with(MARK.as_bytes())
        || [RULE_TEXT, MODULES_TEXT, KEEP_TEXT]
            .iter()
            .any(|own| text.trim_ascii() == own.trim().as_bytes())
}

/// `error` as the person who typed the command needs it.
fn explained(error: &io::Error, doing: &str, path: &Path) -> anyhow::Error {
    let hint = if error.kind() == io::ErrorKind::PermissionDenied {
        ". Run it with sudo"
    } else {
        ""
    };
    anyhow::anyhow!("{doing} {}: {error}{hint}", path.display())
}

/// The modules the list names.
fn modules() -> impl Iterator<Item = &'static str> {
    MODULES_TEXT
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
}

/// Has udev read its rules again and apply them to what is connected, as
/// the packages' scripts do, and waits until it has. Returns what failed.
fn apply(run: Run<'_>) -> Vec<String> {
    let steps: [&[&str]; 3] = [
        &["control", "--reload"],
        &[
            "trigger",
            "--settle",
            "--subsystem-match=misc",
            "--sysname-match=uinput",
            "--sysname-match=uhid",
        ],
        &[
            "trigger",
            "--settle",
            "--action=change",
            "--subsystem-match=hidraw",
        ],
    ];
    steps
        .into_iter()
        .filter_map(|step| run("udevadm", step).err())
        .map(|error| format!("udev didn't apply its rules: {error}"))
        .collect()
}

fn run(program: &str, arguments: &[&str]) -> Result<(), String> {
    let output = Command::new(program)
        .args(arguments)
        .stdin(Stdio::null())
        .output()
        .map_err(|error| format!("{program}: {error}"))?;
    if output.status.success() {
        return Ok(());
    }
    let said = String::from_utf8_lossy(&output.stderr);
    match said.trim() {
        "" => Err(format!("{program}: {}", output.status)),
        said => Err(said.to_string()),
    }
}

/// What to add to a failure for want of access: the command that gives
/// it, for a daemon run from an AppImage on a system with no rule of
/// CtrlAssist's. Empty anywhere else, where the command wouldn't help.
pub(crate) fn advice() -> String {
    advice_under(Path::new("/"), appimage::file().as_deref())
}

fn advice_under(root: &Path, appimage: Option<&Path>) -> String {
    match appimage {
        Some(file)
            if ![RULE_PATH, HAND_RULE_PATH]
                .iter()
                .any(|rule| root.join(rule).exists())
                && packaged(root).is_none() =>
        {
            format!(
                ". To give yourself access, run `sudo {} system install` in a terminal, then try again",
                quoted(file)
            )
        }
        _ => String::new(),
    }
}

/// [`advice`], where one of `nodes` can't be opened for writing.
pub(crate) fn advice_if_closed(nodes: &[&str]) -> String {
    let closed = |node: &&str| OpenOptions::new().write(true).open(node).is_err();
    if nodes.iter().any(closed) {
        advice()
    } else {
        String::new()
    }
}

/// `path` as one word of a shell's.
fn quoted(path: &Path) -> String {
    let path = path.to_string_lossy();
    let plain = |c: char| c.is_ascii_alphanumeric() || "/_-.+".contains(c);
    if path.chars().all(plain) {
        path.into_owned()
    } else {
        format!("'{}'", path.replace('\'', r"'\''"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The packages' names for the two files.
    const RULE_SHIPPED: &str = "70-ctrlassist.rules";
    const MODULES_SHIPPED: &str = "ctrlassist.conf";

    /// Installs or removes under `root`, and returns the programs that
    /// would have been run.
    fn with(
        act: fn(&Path, Run<'_>) -> anyhow::Result<Changed>,
        root: &Path,
    ) -> (anyhow::Result<Changed>, Vec<String>) {
        let mut ran = Vec::new();
        let done = act(root, &mut |program, arguments| {
            ran.push(format!("{program} {}", arguments.join(" ")));
            Ok(())
        });
        (done, ran)
    }

    fn put(root: &Path, path: &str, text: &str) {
        let path = root.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    #[test]
    fn access_is_put_there_once_and_taken_away_again() {
        let root = tempfile::tempdir().unwrap();
        let root = root.path();
        let (done, ran) = with(install_under, root);
        let files = vec![root.join(RULE_PATH), root.join(MODULES_PATH)];
        assert_eq!(done.unwrap().files, files);
        for (path, text) in [(RULE_PATH, RULE_TEXT), (MODULES_PATH, MODULES_TEXT)] {
            let path = root.join(path);
            assert_eq!(fs::read_to_string(&path).unwrap(), format!("{MARK}{text}"));
            let mode = fs::metadata(&path).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o644);
        }
        assert_eq!(
            ran[..5],
            [
                "modprobe uinput",
                "modprobe uhid",
                "modprobe hid-playstation",
                "modprobe hid-steam",
                "udevadm control --reload",
            ]
        );
        assert_eq!(ran.len(), 7, "{ran:?}");

        // Again: nothing to write, and all put into effect again.
        let (done, again) = with(install_under, root);
        assert_eq!(done.unwrap(), Changed::default());
        assert_eq!(again, ran);

        let (done, ran) = with(remove_under, root);
        assert_eq!(done.unwrap().files, files);
        assert!(files.iter().all(|file| !file.exists()));
        assert_eq!(ran.len(), 3, "{ran:?}");
        let (done, ran) = with(remove_under, root);
        assert_eq!(done.unwrap(), Changed::default());
        assert!(ran.is_empty(), "{ran:?}");
    }

    #[test]
    fn steamos_is_told_to_keep_the_files() {
        let root = tempfile::tempdir().unwrap();
        let root = root.path();
        fs::create_dir_all(root.join(KEEP_DIR)).unwrap();
        with(install_under, root).0.unwrap();
        let keep = root.join(KEEP_PATH);
        let named = fs::read_to_string(&keep).unwrap();
        for path in named.lines() {
            assert!(root.join(path.trim_start_matches('/')).exists(), "{path}");
        }
        assert_eq!(named.lines().count(), 2);
        with(remove_under, root).0.unwrap();
        assert!(!keep.exists() && root.join(KEEP_DIR).is_dir());
    }

    #[test]
    fn an_older_copy_and_one_put_there_by_hand_are_replaced() {
        let root = tempfile::tempdir().unwrap();
        let root = root.path();
        put(root, RULE_PATH, &format!("{MARK}# an older rule\n"));
        put(root, MODULES_PATH, MODULES_TEXT.trim_end());
        assert_eq!(with(install_under, root).0.unwrap().files.len(), 2);
        let rule = fs::read_to_string(root.join(RULE_PATH)).unwrap();
        assert!(rule.ends_with(RULE_TEXT));
    }

    #[test]
    fn a_file_of_somebody_elses_is_left_and_nothing_is_written() {
        let root = tempfile::tempdir().unwrap();
        let root = root.path();
        put(root, MODULES_PATH, "uinput\n");
        for act in [install_under, remove_under] {
            let (done, ran) = with(act, root);
            let error = done.unwrap_err().to_string();
            assert!(error.contains("move it away first"), "{error}");
            assert!(ran.is_empty() && !root.join(RULE_PATH).exists());
        }
        let kept = fs::read_to_string(root.join(MODULES_PATH)).unwrap();
        assert_eq!(kept, "uinput\n");
        // A link to nothing, too.
        fs::remove_file(root.join(MODULES_PATH)).unwrap();
        std::os::unix::fs::symlink("/nowhere/at/all", root.join(MODULES_PATH)).unwrap();
        assert!(with(install_under, root).0.is_err());
    }

    #[test]
    fn beside_a_package_nothing_is_installed_and_a_copy_can_be_removed() {
        let root = tempfile::tempdir().unwrap();
        let root = root.path();
        with(install_under, root).0.unwrap();
        put(root, "usr/lib/udev/rules.d/70-ctrlassist.rules", RULE_TEXT);
        let error = with(install_under, root).0.unwrap_err().to_string();
        assert!(error.contains("`system remove` takes it away"), "{error}");
        assert_eq!(with(remove_under, root).0.unwrap().files.len(), 2);
        let error = with(install_under, root).0.unwrap_err().to_string();
        assert!(error.ends_with("gives this access already"), "{error}");
        assert!(packaged(root).unwrap().exists());
    }

    #[test]
    fn the_files_are_never_read_in_place_of_a_packages() {
        for (ours, packaged) in [(RULE_PATH, RULE_SHIPPED), (MODULES_PATH, MODULES_SHIPPED)] {
            let name = Path::new(ours).file_name().unwrap().to_str().unwrap();
            assert!(name < packaged, "{name} is read before {packaged}");
            assert!(name < "73-seat-late.rules" || name.ends_with(".conf"));
        }
    }

    #[test]
    fn files_put_there_by_hand_under_the_packages_names_are_removed_if_unedited() {
        let root = tempfile::tempdir().unwrap();
        let root = root.path();
        let [rule, modules] = BY_HAND_PATHS;
        put(root, rule, RULE_TEXT);
        put(root, modules, "uinput\n");
        assert_eq!(advice_under(root, Some(Path::new("/a.AppImage"))), "");
        let done = with(remove_under, root).0.unwrap();
        assert_eq!(done.files, [root.join(rule)]);
        assert!(root.join(modules).exists(), "somebody else's");
    }

    #[test]
    fn a_nixos_configurations_rule_is_a_packages_and_is_left() {
        let root = tempfile::tempdir().unwrap();
        let root = root.path();
        put(root, "nix/rules.d/70-ctrlassist.rules", RULE_TEXT);
        fs::create_dir_all(root.join("etc/udev")).unwrap();
        std::os::unix::fs::symlink(root.join("nix/rules.d"), root.join("etc/udev/rules.d"))
            .unwrap();
        let error = with(install_under, root).0.unwrap_err().to_string();
        assert!(error.ends_with("gives this access already"), "{error}");
        assert_eq!(with(remove_under, root).0.unwrap(), Changed::default());
        assert!(root.join(HAND_RULE_PATH).exists());
    }

    #[test]
    fn a_flatpak_is_sent_to_the_guide() {
        let root = tempfile::tempdir().unwrap();
        put(root.path(), ".flatpak-info", "");
        for act in [install_under, remove_under] {
            let error = with(act, root.path()).0.unwrap_err().to_string();
            assert!(error.contains(BY_HAND), "{error}");
        }
    }

    #[test]
    fn what_fails_to_take_effect_is_said_and_the_files_stay() {
        let root = tempfile::tempdir().unwrap();
        let done = install_under(root.path(), &mut |program, _| {
            Err(format!("no {program} here"))
        })
        .unwrap();
        assert_eq!(done.files.len(), 2);
        assert_eq!(done.waiting.len(), 7, "{:?}", done.waiting);
        assert_eq!(
            done.waiting[0],
            "the module uinput wasn't loaded: no modprobe here"
        );
    }

    #[test]
    fn a_program_says_why_it_failed() {
        assert_eq!(run("true", &[]), Ok(()));
        assert!(run("false", &[]).unwrap_err().starts_with("false: exit"));
        let error = run("ls", &["/nowhere/at/all"]).unwrap_err();
        assert!(error.contains("/nowhere/at/all"), "{error}");
        assert!(run("no-such-program-at-all", &[]).is_err());
    }

    #[test]
    fn who_isnt_root_is_told_to_be() {
        let denied = io::Error::from(io::ErrorKind::PermissionDenied);
        let said = explained(&denied, "writing", Path::new("/etc/x")).to_string();
        assert!(said.ends_with("Run it with sudo"), "{said}");
        let full = io::Error::from(io::ErrorKind::StorageFull);
        let said = explained(&full, "writing", Path::new("/etc/x")).to_string();
        assert!(!said.contains("sudo"), "{said}");
    }

    #[test]
    fn the_command_is_advised_from_an_appimage_where_it_would_help() {
        let root = tempfile::tempdir().unwrap();
        let root = root.path();
        assert_eq!(advice_under(root, None), "");
        let plain = advice_under(root, Some(Path::new("/home/a/CtrlAssist.AppImage")));
        assert!(
            plain.contains("run `sudo /home/a/CtrlAssist.AppImage system install` in"),
            "{plain}"
        );
        let odd = Path::new("/home/a/Ann's $1.AppImage");
        assert!(
            advice_under(root, Some(odd))
                .contains(r"`sudo '/home/a/Ann'\''s $1.AppImage' system install`")
        );
        with(install_under, root).0.unwrap();
        assert_eq!(advice_under(root, Some(odd)), "");
        with(remove_under, root).0.unwrap();
        put(root, "usr/lib/udev/rules.d/70-ctrlassist.rules", RULE_TEXT);
        assert_eq!(advice_under(root, Some(odd)), "");
        // Not from an AppImage here, whether or not a node is closed.
        assert_eq!(advice_if_closed(&["/dev/null"]), "");
        assert_eq!(advice_if_closed(&["/nowhere/at/all"]), "");
    }
}
