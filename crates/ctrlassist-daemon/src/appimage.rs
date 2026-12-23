//! What an AppImage does so that the session bus and systemd can start
//! the daemon, the tray and the window, as they do for a package, with
//! nothing installed.
//!
//! The packages' units and bus files are written in the user's runtime
//! directory, which both read, so nothing outlasts the session. The
//! daemon and the tray run from a copy of the command written beside
//! them, and not from the AppImage's mount. The mount is served by a
//! process in the unit's own control group, which systemd stops together
//! with the daemon, whose program then goes from under it; and a page of
//! the program read back through it takes longer than from memory. The
//! copy also outlives an AppImage that is moved or deleted.
//!
//! The files name the copy and a link to the AppImage, both at fixed
//! paths, so that no name a user gave the file is ever quoted for
//! systemd or the bus.
//!
//! One file is kept beyond the session, where the user has the tray
//! start at login: the desktop's autostart entry, which names the
//! AppImage itself, nothing in the runtime directory being there yet.

use std::ffi::OsString;
use std::fs::{self, File, Permissions};
use std::io::{self, BufReader, Read};
use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
use std::path::{Path, PathBuf};

use anyhow::Context as _;
use ctrlassist_protocol::DAEMON_BUS_NAME;
use rustix::fs::StatVfsMountFlags;
use tracing::{info, warn};

/// The first line of every unit and bus file written here, by which a
/// later run knows them for its own.
const MARK: &str = "# Written by CtrlAssist's AppImage; gone when the session ends.\n";

/// The first line of the autostart entry, by which it is known to be
/// the AppImage's to rewrite or remove.
const ENTRY_MARK: &str =
    "# Written by CtrlAssist's AppImage, whose window has the switch for it.\n";

/// Where the copy and the link to the AppImage are, in the runtime
/// directory.
const OWN_DIR: &str = "ctrlassist-appimage";

/// The packages' user units, by name.
const UNITS: [(&str, &str); 2] = [
    (
        "ctrlassist-daemon.service",
        include_str!("../../../packaging/systemd/ctrlassist-daemon.service"),
    ),
    (
        "ctrlassist-tray.service",
        include_str!("../../../packaging/systemd/ctrlassist-tray.service"),
    ),
];

/// The packages' session bus service files, by name. The daemon's is
/// the last: it is the one that says the rest are there.
const SERVICES: [(&str, &str); 3] = [
    (
        "io.github.ctrlassist.CtrlAssist.service",
        include_str!("../../../packaging/systemd/io.github.ctrlassist.CtrlAssist.service"),
    ),
    (
        "io.github.ctrlassist.CtrlAssist.Tray.service",
        include_str!("../../../packaging/systemd/io.github.ctrlassist.CtrlAssist.Tray.service"),
    ),
    (
        DAEMON_FILE,
        include_str!("../../../packaging/systemd/io.github.ctrlassist.CtrlAssist.Daemon.service"),
    ),
];

const DAEMON_FILE: &str = "io.github.ctrlassist.CtrlAssist.Daemon.service";

/// The AppImage this process runs from.
#[derive(Clone, Debug, PartialEq, Eq)]
struct AppImage {
    /// The file itself.
    file: PathBuf,
    /// Where its contents are mounted, or unpacked.
    contents: PathBuf,
}

impl AppImage {
    /// The AppImage that `exe` is part of, from the two variables its
    /// runtime sets. They alone aren't enough: a terminal that is itself
    /// an AppImage hands its own to everything started in it.
    fn of(file: Option<OsString>, contents: Option<OsString>, exe: &Path) -> Option<Self> {
        let (file, contents) = (PathBuf::from(file?), PathBuf::from(contents?));
        let real = fs::canonicalize(&contents).ok()?;
        (file.is_absolute() && exe.starts_with(real)).then_some(Self { file, contents })
    }

    fn current() -> Option<Self> {
        let exe = std::env::current_exe().ok()?;
        Self::of(
            std::env::var_os("APPIMAGE"),
            std::env::var_os("APPDIR"),
            &exe,
        )
    }

    /// Whether the file is in the format's portable mode: a directory
    /// beside it, named for it, stands in for the user's home or their
    /// configuration, where a desktop doesn't look for an entry.
    fn is_portable(&self) -> bool {
        ["home", "config"].iter().any(|kind| {
            let mut beside = self.file.as_os_str().to_owned();
            beside.push(format!(".{kind}"));
            Path::new(&beside).is_dir()
        })
    }
}

/// The AppImage this process is of, run from it or from the copy, which
/// has a link to it beside it.
pub(crate) fn file() -> Option<PathBuf> {
    if let Some(appimage) = AppImage::current() {
        return Some(appimage.file);
    }
    linked_from(&std::env::current_exe().ok()?)
}

/// The AppImage whose copy of the command is at `exe`.
fn linked_from(exe: &Path) -> Option<PathBuf> {
    let own = exe.parent()?.parent()?;
    if own.file_name()? != OWN_DIR {
        return None;
    }
    fs::read_link(own.join("AppImage")).ok()
}

/// What was written, and so what has to be read again.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Written {
    units: bool,
    services: bool,
}

/// From an AppImage, puts in place what the session bus starts the
/// daemon, the tray and the window by, and has the bus and systemd read
/// it. Anywhere else, and for a `socket` that isn't the user's own, it
/// does nothing.
///
/// A CtrlAssist the bus can start already, a package's or a Flatpak's,
/// is left to be the one it starts: files in the runtime directory would
/// come before its own. A daemon that is running is left as it is, on
/// the copy it was started from, until it is next started.
///
/// Call it ahead of [`ask`](crate::bus::ask). What fails is logged, and
/// the bus then starts what it can. Returns whether the daemon and the
/// tray the bus starts are this AppImage's.
pub async fn prepare(socket: &Path) -> bool {
    let Some(appimage) = AppImage::current() else {
        return false;
    };
    if !crate::bus::is_users_own(socket) {
        return false;
    }
    let Some(runtime) = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from) else {
        return false;
    };
    match zbus::Connection::session().await {
        Ok(bus) => prepare_on(&bus, appimage, runtime).await,
        Err(error) => {
            info!(%error, "no session bus, so the AppImage has nothing to start a daemon by");
            false
        }
    }
}

/// [`prepare`] on a connection already made, for the user whose runtime
/// directory is `runtime`.
async fn prepare_on(bus: &zbus::Connection, appimage: AppImage, runtime: PathBuf) -> bool {
    if !is_ours(&services_dir(&runtime).join(DAEMON_FILE)) && can_start_daemon(bus).await {
        info!("CtrlAssist is installed; its daemon and tray are used, and not the AppImage's");
        return false;
    }
    // The copy is some megabytes to compare or write.
    let file = appimage.file.clone();
    let written = tokio::task::spawn_blocking(move || write(&appimage, &runtime)).await;
    let written = match written {
        Ok(Ok(written)) => written,
        Ok(Err(error)) => {
            warn!(%error, "the AppImage couldn't write what its daemon and tray are started by");
            return false;
        }
        Err(error) => {
            warn!(%error, "writing what the AppImage's daemon and tray are started by ended early");
            return false;
        }
    };
    if written.units {
        reload(
            bus,
            "org.freedesktop.systemd1",
            "/org/freedesktop/systemd1",
            "org.freedesktop.systemd1.Manager",
            "Reload",
        )
        .await;
    }
    // Not every bus watches the directory.
    if written.services {
        reload(
            bus,
            "org.freedesktop.DBus",
            "/org/freedesktop/DBus",
            "org.freedesktop.DBus",
            "ReloadConfig",
        )
        .await;
    }
    info!(appimage = %file.display(), ?written, "the session can start the AppImage's daemon and tray");
    true
}

/// Whether the window may offer to start the tray at login: from an
/// AppImage that isn't in portable mode. Whether the tray would be its
/// own is [`prepare`]'s to say.
#[must_use]
pub fn can_start_at_login() -> bool {
    AppImage::current().is_some_and(|appimage| !appimage.is_portable())
}

/// Has the desktop start this AppImage's tray at login, or no longer, by
/// an autostart entry in the user's configuration. An entry this didn't
/// write, as a Flatpak's of the same name, is left as it is.
///
/// # Errors
///
/// Fails if this isn't an AppImage, its path can't be written in an
/// entry, the entry there is another's, or the file can't be written or
/// removed.
pub fn start_at_login(start: bool) -> anyhow::Result<()> {
    let appimage = AppImage::current().context("this isn't run from an AppImage")?;
    let own = crate::default_config_dir()?;
    let config = own
        .parent()
        .context("there is no configuration directory")?;
    Ok(set_entry(&appimage, config, start)?)
}

/// [`start_at_login`] for the user whose configuration is in `config`.
fn set_entry(appimage: &AppImage, config: &Path, start: bool) -> io::Result<()> {
    let path = config
        .join("autostart")
        .join(format!("{}.desktop", ctrlassist_protocol::APP_ID));
    match fs::read_to_string(&path) {
        Ok(there) if !there.starts_with(ENTRY_MARK) => {
            return Err(io::Error::new(
                io::ErrorKind::AlreadyExists,
                format!(
                    "{} is there already, and isn't the AppImage's",
                    path.display()
                ),
            ));
        }
        Ok(_) if !start => return fs::remove_file(&path),
        Ok(_) => {}
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            if !start {
                return Ok(());
            }
        }
        Err(error) => return Err(error),
    }
    write_text(&path, &entry(&appimage.file)?).map(drop)
}

/// The autostart entry for the AppImage at `file`. A desktop doesn't
/// start one whose `TryExec` isn't there, so a deleted AppImage leaves
/// an entry that does nothing. The tray is asked of the session bus
/// (`--by-bus`), so that it runs as its unit does, and not from here.
fn entry(file: &Path) -> io::Result<String> {
    let file = file
        .to_str()
        .filter(|file| !file.contains(char::is_control))
        .ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::InvalidInput,
                "the AppImage's path can't be written in an autostart entry",
            )
        })?;
    // Every value has its backslashes doubled. Within that, a command's
    // word is quoted, with these four escaped, and a `%` is written twice.
    // The word isn't the command itself but `env`'s: systemd and GLib both
    // look for the command before they make one `%` of two.
    let value = |text: &str| text.replace('\\', r"\\");
    let mut word = String::new();
    for c in file.chars() {
        match c {
            '"' | '`' | '$' | '\\' => word.extend(['\\', c]),
            '%' => word.push_str("%%"),
            c => word.push(c),
        }
    }
    Ok(format!(
        "{ENTRY_MARK}[Desktop Entry]\nType=Application\nName=CtrlAssist\n\
         Exec=/usr/bin/env \"{}\" service tray --by-bus\nTryExec={}\n",
        value(&word),
        value(file)
    ))
}

/// Whether the bus has a service file for the daemon.
async fn can_start_daemon(bus: &zbus::Connection) -> bool {
    let names = match zbus::fdo::DBusProxy::new(bus).await {
        Ok(proxy) => proxy.list_activatable_names().await,
        Err(error) => Err(error.into()),
    };
    match names {
        Ok(names) => names.iter().any(|name| name.as_str() == DAEMON_BUS_NAME),
        Err(error) => {
            warn!(%error, "the session bus didn't say what it can start");
            false
        }
    }
}

/// Has `name` read its files again.
async fn reload(bus: &zbus::Connection, name: &str, path: &str, interface: &str, method: &str) {
    if let Err(error) = bus
        .call_method(Some(name), path, Some(interface), method, &())
        .await
    {
        warn!(%error, name, "what the AppImage wrote wasn't read again");
    }
}

fn services_dir(runtime: &Path) -> PathBuf {
    runtime.join("dbus-1/services")
}

/// Whether the file at `path` is one written here.
fn is_ours(path: &Path) -> bool {
    fs::read_to_string(path).is_ok_and(|text| text.starts_with(MARK))
}

/// Writes the copy, the link, the units and the bus files under
/// `runtime`, each only where it isn't there already as it should be.
fn write(appimage: &AppImage, runtime: &Path) -> io::Result<Written> {
    let own = runtime.join(OWN_DIR);
    if !is_plain(&own) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("{} can't be named in a unit", own.display()),
        ));
    }
    make_dir(&own)?;
    let link = own.join("AppImage");
    if fs::read_link(&link).ok().as_ref() != Some(&appimage.file) {
        replace(&link, |new| std::os::unix::fs::symlink(&appimage.file, new))?;
    }

    // A program can't be run from a directory mounted `noexec`.
    let runs_here = !rustix::fs::statvfs(&own)?
        .f_flag
        .contains(StatVfsMountFlags::NOEXEC);
    let command = if runs_here {
        copy_contents(&appimage.contents, &own)?
    } else {
        info!(dir = %own.display(), "programs can't be run from the runtime directory, so the daemon and the tray run from the AppImage's mount");
        link.clone()
    };

    let mut written = Written::default();
    let units = runtime.join("systemd/user");
    for (name, packaged) in UNITS {
        let text = unit(packaged, &command, runs_here);
        written.units |= write_text(&units.join(name), &text)?;
    }
    for (name, packaged) in SERVICES {
        let text = service(packaged, &command, &link);
        written.services |= write_text(&services_dir(runtime).join(name), &text)?;
    }
    Ok(written)
}

/// Whether `path` is one that systemd and the bus both take as it is.
fn is_plain(path: &Path) -> bool {
    path.to_str().is_some_and(|path| {
        path.chars()
            .all(|c| c.is_ascii_alphanumeric() || "/_-.".contains(c))
    })
}

/// A package's unit, for `command`. From the mount, only the daemon
/// itself may be signaled as the unit stops: the process that serves the
/// mount is in the unit too, and ends by itself once nothing uses it.
fn unit(packaged: &str, command: &Path, from_copy: bool) -> String {
    let text = packaged.replace(
        "ExecStart=/usr/bin/ctrlassist ",
        &format!("ExecStart={} ", command.display()),
    );
    let text = if from_copy {
        text
    } else {
        text.replace("[Service]\n", "[Service]\nKillMode=process\n")
    };
    format!("{MARK}{text}")
}

/// A package's bus file, for `command` and, for the window, the `link`
/// to the AppImage, which opens it when run with no arguments.
fn service(packaged: &str, command: &Path, link: &Path) -> String {
    let text = packaged
        .replace(
            "Exec=/usr/bin/ctrlassist-gui",
            &format!("Exec={}", link.display()),
        )
        .replace(
            "Exec=/usr/bin/ctrlassist ",
            &format!("Exec={} ", command.display()),
        );
    format!("{MARK}{text}")
}

/// Copies the command and the tray's catalogs from the AppImage's
/// `contents` into `own`, laid out as the tray looks for them, and
/// returns where the command is.
fn copy_contents(contents: &Path, own: &Path) -> io::Result<PathBuf> {
    let command = own.join("bin/ctrlassist");
    copy(&contents.join("usr/bin/ctrlassist"), &command, 0o700)?;
    let catalogs = contents.join("usr/share/locale");
    let languages = match fs::read_dir(&catalogs) {
        Ok(languages) => languages,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(command),
        Err(error) => return Err(error),
    };
    for language in languages {
        let catalog = Path::new(&language?.file_name()).join("LC_MESSAGES/ctrlassist-tray.mo");
        let from = catalogs.join(&catalog);
        if from.exists() {
            copy(&from, &own.join("share/locale").join(&catalog), 0o600)?;
        }
    }
    Ok(command)
}

/// Copies `from` to `to`, unless the same is there already. What runs
/// from an older copy keeps it.
fn copy(from: &Path, to: &Path, mode: u32) -> io::Result<()> {
    if same(from, to)? {
        return Ok(());
    }
    if let Some(dir) = to.parent() {
        make_dir(dir)?;
    }
    replace(to, |new| {
        io::copy(&mut File::open(from)?, &mut File::create_new(new)?)?;
        fs::set_permissions(new, Permissions::from_mode(mode))
    })
}

/// Whether both files are there and hold the same.
fn same(from: &Path, to: &Path) -> io::Result<bool> {
    let from = File::open(from)?;
    let to = match File::open(to) {
        Ok(to) => to,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(false),
        Err(error) => return Err(error),
    };
    if from.metadata()?.len() != to.metadata()?.len() {
        return Ok(false);
    }
    const PART: usize = 128 * 1024;
    let (mut from, mut to) = (BufReader::new(from), BufReader::new(to));
    let (mut a, mut b) = (Vec::with_capacity(PART), Vec::with_capacity(PART));
    loop {
        a.clear();
        b.clear();
        from.by_ref().take(PART as u64).read_to_end(&mut a)?;
        to.by_ref().take(PART as u64).read_to_end(&mut b)?;
        if a != b {
            return Ok(false);
        }
        if a.is_empty() {
            return Ok(true);
        }
    }
}

/// Writes `text` at `path` unless it is there already, and returns
/// whether it wrote.
fn write_text(path: &Path, text: &str) -> io::Result<bool> {
    if fs::read_to_string(path).is_ok_and(|there| there == text) {
        return Ok(false);
    }
    if let Some(dir) = path.parent() {
        make_dir(dir)?;
    }
    replace(path, |new| fs::write(new, text))?;
    Ok(true)
}

/// Has `make` make a file beside `path` and moves it there, so that
/// nobody finds half of one. The name is this process's own: two
/// commands may run at once.
fn replace(path: &Path, make: impl FnOnce(&Path) -> io::Result<()>) -> io::Result<()> {
    let mut new = path.as_os_str().to_owned();
    new.push(format!(".{}.new", std::process::id()));
    let new = PathBuf::from(new);
    let made = make(&new).and_then(|()| fs::rename(&new, path));
    if made.is_err() {
        // What is left of it, if anything: the error is the one above.
        let _ = fs::remove_file(&new);
    }
    made
}

/// Makes `dir` and what it is in, for the user alone.
fn make_dir(dir: &Path) -> io::Result<()> {
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(dir)
}

#[cfg(test)]
mod tests {
    use std::io::{BufRead as _, Write as _};
    use std::os::unix::fs::MetadataExt as _;

    use super::*;

    /// An AppImage's file and contents, and a runtime directory.
    struct Scene {
        dir: tempfile::TempDir,
        appimage: AppImage,
        runtime: PathBuf,
    }

    fn scene() -> Scene {
        let dir = tempfile::tempdir().unwrap();
        let contents = dir.path().join("mount");
        let catalogs = contents.join("usr/share/locale/de/LC_MESSAGES");
        fs::create_dir_all(contents.join("usr/bin")).unwrap();
        fs::create_dir_all(&catalogs).unwrap();
        fs::write(contents.join("usr/bin/ctrlassist"), "a command").unwrap();
        fs::write(catalogs.join("ctrlassist-tray.mo"), "a catalog").unwrap();
        // A name that a unit or a bus file would need quoted.
        let file = dir.path().join("Ctrl Assist 100%.AppImage");
        fs::write(&file, "an AppImage").unwrap();
        let runtime = dir.path().join("run");
        fs::create_dir(&runtime).unwrap();
        Scene {
            appimage: AppImage { file, contents },
            runtime,
            dir,
        }
    }

    /// The lines of `text` that `packaged` doesn't have.
    fn added<'a>(text: &'a str, packaged: &str) -> Vec<&'a str> {
        text.lines()
            .filter(|line| !packaged.lines().any(|there| there == *line))
            .collect()
    }

    /// Only a process whose program is in the AppImage's contents is
    /// run from it, whatever its environment says.
    #[test]
    fn only_a_program_in_its_contents_is_the_appimages() {
        let Scene { appimage, dir, .. } = scene();
        let (file, contents) = (&appimage.file, &appimage.contents);
        let of = |file: Option<&Path>, contents: Option<&Path>, exe: &Path| {
            AppImage::of(
                file.map(|path| path.as_os_str().to_owned()),
                contents.map(|path| path.as_os_str().to_owned()),
                exe,
            )
        };
        let exe = fs::canonicalize(contents.join("usr/bin/ctrlassist")).unwrap();
        assert_eq!(
            of(Some(file), Some(contents), &exe),
            Some(appimage.clone()),
            "its own"
        );
        let elsewhere = Path::new("/usr/bin/ctrlassist");
        assert_eq!(of(Some(file), Some(contents), elsewhere), None);
        assert_eq!(of(None, Some(contents), &exe), None);
        assert_eq!(of(Some(file), None, &exe), None);
        assert_eq!(
            of(Some(Path::new("a.AppImage")), Some(contents), &exe),
            None
        );
        assert_eq!(of(Some(file), Some(&dir.path().join("gone")), &exe), None);
    }

    /// The units and the bus files are the packages', but for the mark
    /// and the paths.
    #[test]
    fn what_is_written_differs_from_the_packages_only_in_its_paths() {
        let Scene {
            appimage, runtime, ..
        } = &scene();
        let wrote = write(appimage, runtime).unwrap();
        assert_eq!(
            wrote,
            Written {
                units: true,
                services: true
            }
        );
        let own = runtime.join("ctrlassist-appimage");
        let (command, link) = (own.join("bin/ctrlassist"), own.join("AppImage"));
        assert_eq!(fs::read_to_string(&command).unwrap(), "a command");
        assert_eq!(fs::metadata(&command).unwrap().mode() & 0o777, 0o700);
        assert_eq!(fs::read_link(&link).unwrap(), appimage.file);
        assert_eq!(linked_from(&command).as_ref(), Some(&appimage.file));
        assert_eq!(linked_from(&runtime.join("bin/ctrlassist")), None);
        let catalog = own.join("share/locale/de/LC_MESSAGES/ctrlassist-tray.mo");
        assert_eq!(fs::read_to_string(catalog).unwrap(), "a catalog");

        let (command, link) = (command.display(), link.display());
        let expected = [
            format!("ExecStart={command} service daemon"),
            format!("ExecStart={command} service tray"),
            format!("Exec={link}"),
            format!("Exec={command} service tray"),
            format!("Exec={command} service daemon"),
        ];
        let units = UNITS.map(|(name, text)| (runtime.join("systemd/user").join(name), text));
        let services = SERVICES.map(|(name, text)| (services_dir(runtime).join(name), text));
        for ((path, packaged), exec) in units.into_iter().chain(services).zip(expected) {
            let text = fs::read_to_string(&path).unwrap();
            assert!(is_ours(&path));
            assert_eq!(added(&text, packaged), [MARK.trim_end(), &exec]);
            assert_eq!(text.lines().count(), packaged.lines().count() + 1);
        }
    }

    /// Run again, nothing is written; from a newer AppImage in another
    /// place, the copy and the link alone are, and what runs from the
    /// older copy keeps it.
    #[test]
    fn a_later_run_writes_only_what_changed() {
        let Scene {
            mut appimage,
            runtime,
            dir,
        } = scene();
        write(&appimage, &runtime).unwrap();
        let own = runtime.join("ctrlassist-appimage");
        let command = own.join("bin/ctrlassist");
        let first = fs::metadata(&command).unwrap().ino();
        assert_eq!(write(&appimage, &runtime).unwrap(), Written::default());
        assert_eq!(fs::metadata(&command).unwrap().ino(), first);

        let mut running = File::open(&command).unwrap();
        appimage.file = dir.path().join("newer.AppImage");
        // As long as the older one, so that only its contents tell.
        fs::write(appimage.contents.join("usr/bin/ctrlassist"), "A command").unwrap();
        assert_eq!(write(&appimage, &runtime).unwrap(), Written::default());
        assert_eq!(fs::read_to_string(&command).unwrap(), "A command");
        assert_eq!(
            fs::read_link(own.join("AppImage")).unwrap(),
            appimage.file,
            "the window is the newer one's"
        );
        let mut older = String::new();
        running.read_to_string(&mut older).unwrap();
        assert_eq!(older, "a command");
        let left: Vec<_> = fs::read_dir(own.join("bin")).unwrap().collect();
        assert_eq!(left.len(), 1, "no half-written file stays: {left:?}");
    }

    /// Where the copy can't run, the units run the AppImage through its
    /// link, and signal the service alone as they stop.
    #[test]
    fn from_the_mount_a_unit_signals_its_service_alone() {
        let link = Path::new("/run/user/1000/ctrlassist-appimage/AppImage");
        let (_, packaged) = UNITS[0];
        let text = unit(packaged, link, false);
        assert_eq!(
            added(&text, packaged),
            [
                MARK.trim_end(),
                "KillMode=process",
                "ExecStart=/run/user/1000/ctrlassist-appimage/AppImage service daemon"
            ]
        );
        assert!(!unit(packaged, link, true).contains("KillMode"));
    }

    /// A runtime directory whose name a unit would need quoted is
    /// refused, with nothing written, as is an AppImage with no command.
    #[test]
    fn what_cant_be_started_is_refused() {
        let Scene {
            appimage,
            runtime,
            dir,
        } = scene();
        let odd = dir.path().join("run 100%");
        fs::create_dir(&odd).unwrap();
        let refused = write(&appimage, &odd).unwrap_err();
        assert_eq!(refused.kind(), io::ErrorKind::InvalidInput);
        assert_eq!(fs::read_dir(&odd).unwrap().count(), 0);

        fs::remove_file(appimage.contents.join("usr/bin/ctrlassist")).unwrap();
        assert!(write(&appimage, &runtime).is_err());
        assert!(!services_dir(&runtime).exists());
    }

    /// The entry starts the tray by the bus and names the AppImage as
    /// the desktop reads it back, whatever the file is called.
    #[test]
    fn the_autostart_entry_quotes_the_appimages_path() {
        let text = entry(Path::new("/home/a/Ctrl Assist.AppImage")).unwrap();
        assert_eq!(
            text.strip_prefix(ENTRY_MARK).unwrap(),
            "[Desktop Entry]\nType=Application\nName=CtrlAssist\n\
             Exec=/usr/bin/env \"/home/a/Ctrl Assist.AppImage\" service tray --by-bus\n\
             TryExec=/home/a/Ctrl Assist.AppImage\n"
        );
        let text = entry(Path::new(r#"/a/100% "$x" \b"#)).unwrap();
        assert!(
            text.contains(r#"Exec=/usr/bin/env "/a/100%% \\"\\$x\\" \\\\b" service"#),
            "{text}"
        );
        assert!(text.contains(r#"TryExec=/a/100% "$x" \\b"#), "{text}");
        let refused = entry(Path::new("/a/two\nlines")).unwrap_err();
        assert_eq!(refused.kind(), io::ErrorKind::InvalidInput);
    }

    /// Turned on, the entry is written, and again from a newer file's
    /// path; turned off, it is removed, as often as it is asked.
    #[test]
    fn the_autostart_entry_follows_the_switch_and_the_file() {
        let Scene {
            mut appimage, dir, ..
        } = scene();
        let config = dir.path().join("config");
        let path = config.join("autostart/io.github.ctrlassist.CtrlAssist.desktop");
        set_entry(&appimage, &config, false).unwrap();
        assert!(!path.exists());
        set_entry(&appimage, &config, true).unwrap();
        assert!(
            fs::read_to_string(&path)
                .unwrap()
                .contains("100%%.AppImage")
        );
        appimage.file = dir.path().join("newer.AppImage");
        set_entry(&appimage, &config, true).unwrap();
        let text = fs::read_to_string(&path).unwrap();
        assert!(
            text.contains("newer.AppImage") && !text.contains("100%"),
            "{text}"
        );
        for _ in 0..2 {
            set_entry(&appimage, &config, false).unwrap();
            assert!(!path.exists());
        }
    }

    /// An entry of the same name that something else wrote is neither
    /// rewritten nor removed.
    #[test]
    fn an_autostart_entry_of_another_is_left_alone() {
        let Scene { appimage, dir, .. } = scene();
        let path = dir
            .path()
            .join("autostart/io.github.ctrlassist.CtrlAssist.desktop");
        fs::create_dir(dir.path().join("autostart")).unwrap();
        fs::write(&path, "[Desktop Entry]\n").unwrap();
        for start in [true, false] {
            let refused = set_entry(&appimage, dir.path(), start).unwrap_err();
            assert_eq!(refused.kind(), io::ErrorKind::AlreadyExists);
            assert_eq!(fs::read_to_string(&path).unwrap(), "[Desktop Entry]\n");
        }
    }

    /// A directory beside the file, named for it, is the portable mode.
    #[test]
    fn a_directory_named_for_the_file_makes_it_portable() {
        for kind in ["home", "config"] {
            let Scene { appimage, dir, .. } = scene();
            assert!(!appimage.is_portable());
            fs::create_dir(dir.path().join(format!("Ctrl Assist 100%.AppImage.{kind}"))).unwrap();
            assert!(appimage.is_portable());
        }
    }

    /// A private `dbus-daemon`, killed when dropped, whose service files
    /// are those of a runtime and a data directory of the test's own.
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

    /// The bus, with a configuration of its own, since the machine's may
    /// name the directory of an installed CtrlAssist. None where
    /// `dbus-daemon` isn't on PATH, and `test` then says it was skipped.
    fn private_bus(test: &str, dir: &Path) -> Option<PrivateBus> {
        let config = dir.join("bus.conf");
        fs::write(
            &config,
            r#"<!DOCTYPE busconfig PUBLIC "-//freedesktop//DTD D-Bus Bus Configuration 1.0//EN"
 "http://www.freedesktop.org/standards/dbus/1.0/busconfig.dtd">
<busconfig>
  <type>session</type>
  <listen>unix:tmpdir=/tmp</listen>
  <standard_session_servicedirs/>
  <policy context="default">
    <allow send_destination="*" eavesdrop="true"/>
    <allow eavesdrop="true"/>
    <allow own="*"/>
  </policy>
</busconfig>
"#,
        )
        .unwrap();
        let spawned = std::process::Command::new("dbus-daemon")
            .arg(format!("--config-file={}", config.display()))
            .args(["--nofork", "--print-address=1"])
            .env("XDG_RUNTIME_DIR", dir.join("run"))
            .env("XDG_DATA_HOME", dir.join("data"))
            .env("XDG_DATA_DIRS", dir.join("none"))
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::null())
            .spawn();
        let Ok(mut child) = spawned else {
            let _ = writeln!(
                io::stderr(),
                "SKIPPED {test}: dbus-daemon isn't on PATH, for a bus of the test's own"
            );
            return None;
        };
        let mut address = String::new();
        BufReader::new(child.stdout.take()?)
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

    /// Whether anything of an AppImage's is in `runtime`, where the bus
    /// makes its own directory as it starts.
    fn is_prepared(runtime: &Path) -> bool {
        runtime.join("ctrlassist-appimage").exists()
            || runtime.join("systemd").exists()
            || services_dir(runtime).join(DAEMON_FILE).exists()
    }

    /// Once prepared, the bus can start the daemon; prepared again, what
    /// is there is known for the AppImage's own and not for a package's.
    #[tokio::test]
    async fn the_bus_can_then_start_the_daemon() {
        let Scene {
            mut appimage,
            runtime,
            dir,
        } = scene();
        let Some(bus) = private_bus("the_bus_can_then_start_the_daemon", dir.path()) else {
            return;
        };
        let client = connect(&bus).await;
        assert!(!can_start_daemon(&client).await);
        assert!(prepare_on(&client, appimage.clone(), runtime.clone()).await);
        assert!(can_start_daemon(&client).await);

        appimage.file = dir.path().join("moved.AppImage");
        assert!(prepare_on(&client, appimage.clone(), runtime.clone()).await);
        let link = fs::read_link(runtime.join("ctrlassist-appimage/AppImage")).unwrap();
        assert_eq!(link, appimage.file);
    }

    /// Where the bus can start an installed CtrlAssist, nothing is
    /// written that would come before it.
    #[tokio::test]
    async fn an_installed_ctrlassist_is_left_to_be_started() {
        let Scene {
            appimage,
            runtime,
            dir,
        } = scene();
        let installed = dir.path().join("data/dbus-1/services");
        fs::create_dir_all(&installed).unwrap();
        fs::write(installed.join(DAEMON_FILE), SERVICES[2].1).unwrap();
        let Some(bus) = private_bus("an_installed_ctrlassist_is_left", dir.path()) else {
            return;
        };
        assert!(!prepare_on(&connect(&bus).await, appimage, runtime.clone()).await);
        assert!(!is_prepared(&runtime));
    }

    const CHILD: &str = "CTRLASSIST_APPIMAGE_CHILD";

    /// The whole of it, as a process of an AppImage finds itself: this
    /// test's own program put where the command is and run from there.
    /// On another socket than the user's it writes nothing.
    #[tokio::test]
    async fn a_command_run_from_an_appimage_prepares_the_session() {
        const TEST: &str = "appimage::tests::a_command_run_from_an_appimage_prepares_the_session";
        if std::env::var_os(CHILD).is_some() {
            let runtime = PathBuf::from(std::env::var_os("XDG_RUNTIME_DIR").unwrap());
            assert!(!prepare(Path::new("/nowhere/zenoh.sock")).await);
            assert!(!is_prepared(&runtime));
            assert!(prepare(&ctrlassist_protocol::bootstrap::default_socket_path().unwrap()).await);
            assert!(is_prepared(&runtime));
            assert!(is_ours(&services_dir(&runtime).join(DAEMON_FILE)));

            assert!(can_start_at_login());
            let config = PathBuf::from(std::env::var_os("XDG_CONFIG_HOME").unwrap());
            start_at_login(true).unwrap();
            assert_eq!(fs::read_dir(config.join("autostart")).unwrap().count(), 1);
            start_at_login(false).unwrap();
            assert_eq!(fs::read_dir(config.join("autostart")).unwrap().count(), 0);
            return;
        }
        let Scene {
            appimage,
            runtime,
            dir,
        } = scene();
        let Some(bus) = private_bus(TEST, dir.path()) else {
            return;
        };
        let command = appimage.contents.join("usr/bin/ctrlassist");
        fs::copy(std::env::current_exe().unwrap(), &command).unwrap();
        let child = std::process::Command::new(&command)
            .args(["--exact", TEST])
            .env(CHILD, "1")
            .env("APPIMAGE", &appimage.file)
            .env("APPDIR", &appimage.contents)
            .env("XDG_RUNTIME_DIR", &runtime)
            .env("XDG_CONFIG_HOME", dir.path().join("config"))
            .env("DBUS_SESSION_BUS_ADDRESS", &bus.address)
            .output()
            .unwrap();
        let said = String::from_utf8_lossy(&child.stdout);
        assert!(
            child.status.success() && said.contains("1 passed"),
            "the child's run of this test: {said}{}",
            String::from_utf8_lossy(&child.stderr)
        );
    }
}
