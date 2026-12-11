//! Test support: fakes of the operating system's side of a pad.
//!
//! A [`FakePad`] is made through uinput and looks to the kernel like any
//! evdev gamepad. A [`FakeHidPad`] is made through uhid, so it also has a
//! HID device with a driver bound and a hidraw node, as a PlayStation pad
//! or any Bluetooth pad does. A [`FakeSteamController`] is made through
//! uhid for the kernel's own `hid-steam` to bind, which only Linux 7.3 and
//! later can. Each needs access to its kernel interface,
//! which a clean machine gives only to root, so tests that use them skip
//! where it is missing and run for real in the virtual machine check.

mod hid;
mod hider;
mod inspect;
mod pad;
mod raw;
mod rumble;
mod steam;

pub use hid::{
    FakeBluetoothDualSense, FakeDualSense, FakeHidPad, playstation_crc32, synthetic_dualsense,
};
pub use hider::{Asked, FakeHider, Script, raw_node_of};
pub use inspect::{
    NodeKind, Pad, Reads, can_open, count_reads, may_open_once_udev_is_done, pads, readable_within,
};
pub use pad::FakePad;
pub use raw::{get_feature, set_feature};
pub use rumble::{Motors, RumblePad};
pub use steam::{
    ChargeState, FakeSteamController, GAMEPAD, InVirtualMachineCheck, MOTION, Received,
    StateReport, SteamBattery, SteamButton, SteamControllerBuilder, SteamInput, SteamState,
    SteamTransport, Trackpad, VALVE, VM_CHECK_MARKER, WIRELESS_GAMEPAD,
    kernel_knows_steam_controller, steam_is_running, wireless_report,
};

use std::path::Path;

/// The `phys` a fake pad made through uinput carries, which marks it as
/// the tests': a daemon takes no such pad unless it is asked to.
fn marker() -> std::ffi::CString {
    use std::sync::atomic::{AtomicU32, Ordering};
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let number = NEXT.fetch_add(1, Ordering::Relaxed);
    let text = format!(
        "{}{}/{number}",
        ctrlassist_device::TEST_MARKER,
        std::process::id()
    );
    std::ffi::CString::new(text).expect("the marker and two numbers hold no zero byte")
}

/// Whether this process may create pads through uinput: it can write
/// to uinput, and udev's daemon is running, a made pad's node being
/// handed out once udev has announced it.
#[must_use]
pub fn uinput_available() -> bool {
    can_open(Path::new("/dev/uinput"), true) && ctrlassist_device::udev_runs()
}

/// Whether a test that can't make a fake pad must fail instead of
/// skipping: set where the machine is meant to allow it, as in CI, so a
/// machine that silently stopped allowing it is noticed.
#[must_use]
pub fn fake_pads_required() -> bool {
    std::env::var_os("CTRLASSIST_REQUIRE_FAKE_PADS").is_some()
}

/// Whether `test` can make fake pads here. Where it can't, this says so
/// on standard error and the test should return, unless fake pads are
/// required here.
///
/// # Panics
///
/// Panics if fake pads are required and can't be made.
#[must_use]
pub fn can_make_pads(test: &str) -> bool {
    use std::io::Write as _;
    if uinput_available() {
        return true;
    }
    assert!(
        !fake_pads_required(),
        "{test}: /dev/uinput isn't writable or udev isn't running, and fake pads are required here"
    );
    let _ = writeln!(
        std::io::stderr(),
        "SKIPPED {test}: /dev/uinput isn't writable here, or udev isn't running"
    );
    false
}

/// Where the pad on `node` says it is plugged in, the kernel's `phys`.
/// A virtual pad's is its alone, so it tells that pad from another that
/// was later given the same node.
#[must_use]
pub fn phys_of(node: &Path) -> Option<String> {
    ctrlassist_device::connected()
        .ok()?
        .into_iter()
        .find(|found| found.node == node)?
        .identifiers
        .port
}

/// Whether a pad that says it is plugged in at `phys` is connected. A
/// node's path isn't the test for a pad having gone: the kernel hands a
/// freed node number to the next pad, which may be another test's.
#[must_use]
pub fn phys_connected(phys: &str) -> bool {
    ctrlassist_device::connected().is_ok_and(|pads| {
        pads.iter()
            .any(|found| found.identifiers.port.as_deref() == Some(phys))
    })
}

/// Whether `test` can make a virtual DualSense here: uhid and uinput are
/// writable and the kernel's PlayStation driver is loaded. Where it
/// can't, this says so on standard error and the test should return,
/// unless fake pads are required here.
///
/// # Panics
///
/// Panics if fake pads are required and can't be made.
#[must_use]
pub fn can_make_hid_pads(test: &str) -> bool {
    use std::io::Write as _;
    let driver = Path::new("/sys/bus/hid/drivers/playstation").exists();
    if uhid_available() && uinput_available() && driver {
        return true;
    }
    assert!(
        !fake_pads_required(),
        "{test}: /dev/uhid isn't writable, udev isn't running or the kernel's PlayStation driver isn't loaded, and fake pads are required here"
    );
    let _ = writeln!(
        std::io::stderr(),
        "SKIPPED {test}: /dev/uhid isn't writable here, udev isn't running, or the kernel's PlayStation driver isn't loaded"
    );
    false
}

/// Whether `test` can make a [`FakeSteamController`] here: the running
/// kernel's `hid-steam` knows the 2026 controller, Steam isn't running,
/// and uhid is writable. Where it can't, this says so on standard error
/// and the test should return.
///
/// Unlike the other fakes, a kernel older than 7.3, which has no driver
/// for the controller, is a skip even where fake pads are required: CI's
/// runner has such a kernel, and the virtual machine checks are where the
/// fake always runs. So is a running Steam, which would take the fake
/// for a controller of its own.
///
/// # Panics
///
/// Panics if fake pads are required, the kernel knows the controller and
/// uhid isn't writable.
#[must_use]
pub fn can_make_steam_pads(test: &str) -> bool {
    use std::io::Write as _;
    let skip = |why: &str| {
        let _ = writeln!(std::io::stderr(), "SKIPPED {test}: {why}");
        false
    };
    if let Err(why) = kernel_knows_steam_controller() {
        return skip(&why);
    }
    if steam_is_running() {
        return skip("Steam is running, and would take a fake Steam Controller for its own");
    }
    if !uhid_available() {
        assert!(
            !fake_pads_required(),
            "{test}: /dev/uhid isn't writable, and fake pads are required here"
        );
        return skip("/dev/uhid isn't writable here");
    }
    if hid_steam_binds() {
        return true;
    }
    assert!(
        !fake_pads_required(),
        "{test}: the kernel's hid-steam doesn't bind a fake Steam Controller, and fake pads are required here"
    );
    skip("the kernel's hid-steam doesn't bind a fake Steam Controller here: blacklisted, say")
}

/// Whether the kernel's `hid-steam` binds a fake Steam Controller here:
/// it is loaded, or loads for one and binds it. A kernel that knows the
/// controller may still have the module blacklisted, as some do to keep
/// lizard mode's own pointer. Found once in a process, by making one fake
/// if the module isn't loaded yet.
fn hid_steam_binds() -> bool {
    static BINDS: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *BINDS.get_or_init(|| {
        Path::new("/sys/bus/hid/drivers/hid-steam").exists()
            || FakeSteamController::new().is_ok_and(|fake| fake.bound_by_hid_steam())
    })
}

/// How the running kernel's PlayStation driver was built, as far as can
/// be told here: whether it gives the DualSense it binds rumble, which it
/// does for every one or none, and what says so.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlayStationDriverBuild {
    /// Whether the driver rumbles a DualSense, or `None` where nothing
    /// here says.
    pub rumbles: Option<bool>,
    /// What was read, to say why.
    pub evidence: String,
}

/// How the running kernel's PlayStation driver was built: with rumble
/// (`CONFIG_PLAYSTATION_FF`) or without, as Ubuntu builds its kernel for
/// AWS. Read from the kernel, never from a pad: the kernel's
/// configuration in `/boot`, where a distribution keeps it readable, and
/// the loaded driver's hold on `ff_memless`, which a driver built with
/// rumble takes. The loaded driver is the one that binds, so it outranks
/// the configuration.
#[must_use]
pub fn playstation_driver_build() -> PlayStationDriverBuild {
    let release = std::fs::read_to_string("/proc/sys/kernel/osrelease")
        .map_or_else(|_| String::new(), |text| text.trim().to_string());
    let config_file = format!("/boot/config-{release}");
    // Each is in sysfs only while loaded as a module, ff_memless with the
    // modules that use it listed under it.
    let holders = Path::new("/sys/module/ff_memless/holders");
    let loaded = Path::new("/sys/module/hid_playstation/refcnt").exists();
    let uses_ff_memless =
        (loaded && holders.is_dir()).then(|| holders.join("hid_playstation").exists());
    driver_build(
        &release,
        &config_file,
        std::fs::read_to_string(&config_file),
        uses_ff_memless,
    )
}

/// How the PlayStation driver of Linux `release` was built, from its
/// configuration as read from `config_file`, and whether the loaded
/// driver uses `ff_memless`, where both are loaded as modules.
fn driver_build(
    release: &str,
    config_file: &str,
    config: std::io::Result<String>,
    uses_ff_memless: Option<bool>,
) -> PlayStationDriverBuild {
    let (from_config, config) = match config {
        Ok(text) => {
            if text.lines().any(|line| line == "CONFIG_PLAYSTATION_FF=y") {
                (
                    Some(true),
                    format!("{config_file} has CONFIG_PLAYSTATION_FF=y"),
                )
            } else if text
                .lines()
                .any(|line| line == "# CONFIG_PLAYSTATION_FF is not set")
            {
                (
                    Some(false),
                    format!("{config_file} has CONFIG_PLAYSTATION_FF not set"),
                )
            } else {
                (
                    None,
                    format!("{config_file} has no CONFIG_PLAYSTATION_FF line"),
                )
            }
        }
        Err(error) => (None, format!("{config_file} can't be read: {error}")),
    };
    let module = match uses_ff_memless {
        Some(true) => "the loaded hid_playstation uses ff_memless",
        Some(false) => "the loaded hid_playstation doesn't use the loaded ff_memless",
        None => "hid_playstation and ff_memless aren't both loaded as modules",
    };
    PlayStationDriverBuild {
        rumbles: uses_ff_memless.or(from_config),
        evidence: format!("Linux {release}: {module}; {config}"),
    }
}

/// Whether `test` can have a game rumble a virtual DualSense through the
/// kernel's PlayStation driver here. Where the running kernel's driver
/// was built without rumble, this says so on standard error and the test
/// should leave its rumble out, even where fake pads are required: CI's
/// runners hosted on AWS boot such a kernel. Where nothing here says how
/// the driver was built, the rumble is tried.
#[must_use]
pub fn can_rumble_dualsense(test: &str) -> bool {
    use std::io::Write as _;
    let build = playstation_driver_build();
    if build.rumbles != Some(false) {
        return true;
    }
    let _ = writeln!(
        std::io::stderr(),
        "SKIPPED {test}'s rumble: the kernel's PlayStation driver was built without it ({})",
        build.evidence
    );
    false
}

/// Whether `test` can open the raw node `raw` of a pad it made, for
/// writing as well if `write`. udev opens a pad's raw node to the seat's
/// user only where a rule says so, which a machine may lack. Where it
/// can't be opened, this says so on standard error and the test should
/// return, unless fake pads are required here.
///
/// # Panics
///
/// Panics if fake pads are required and the node can't be opened: a
/// machine meant to allow it stopped doing so, or the node was handed out
/// before udev had finished with it.
#[must_use]
pub fn can_open_raw(test: &str, raw: &Path, write: bool) -> bool {
    use std::io::Write as _;
    if can_open(raw, write) {
        return true;
    }
    assert!(
        !fake_pads_required(),
        "{test}: {} can't be opened, and fake pads are required here",
        raw.display()
    );
    let _ = writeln!(
        std::io::stderr(),
        "SKIPPED {test}: a pad's raw node isn't this user's to open here"
    );
    false
}

/// Whether this process may create pads through uhid: it can write to
/// uhid, and udev's daemon is running.
#[must_use]
pub fn uhid_available() -> bool {
    can_open(Path::new("/dev/uhid"), true) && ctrlassist_device::udev_runs()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rumbles(config: Option<&str>, uses_ff_memless: Option<bool>) -> Option<bool> {
        let config = config
            .map(str::to_string)
            .ok_or_else(|| std::io::Error::from(std::io::ErrorKind::PermissionDenied));
        driver_build(
            "7.0.0-1021-aws",
            "/boot/config-7.0.0-1021-aws",
            config,
            uses_ff_memless,
        )
        .rumbles
    }

    #[test]
    fn the_driver_s_rumble_is_read_from_the_kernel_and_unknown_where_nothing_says() {
        let with = "CONFIG_HID_PLAYSTATION=m\nCONFIG_PLAYSTATION_FF=y\n";
        let without = "CONFIG_HID_PLAYSTATION=m\n# CONFIG_PLAYSTATION_FF is not set\n";
        assert_eq!(rumbles(Some(with), None), Some(true));
        assert_eq!(rumbles(Some(without), None), Some(false));
        // Nothing to read, or nothing said: unknown, so the rumble is tried.
        assert_eq!(rumbles(None, None), None);
        assert_eq!(rumbles(Some("CONFIG_HID_PLAYSTATION=m\n"), None), None);
        // The loaded driver is the one that binds, so it outranks the
        // configuration either way.
        assert_eq!(rumbles(Some(without), Some(true)), Some(true));
        assert_eq!(rumbles(Some(with), Some(false)), Some(false));
        assert_eq!(rumbles(None, Some(false)), Some(false));
    }
}
