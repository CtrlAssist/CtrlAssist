//! The host report: what the machine is, and what this process may do
//! with the nodes pads are reached by.
//!
//! The daemon serves its own by the `host` rpc, and a client reads the
//! same of itself with [`read`], so that a diagnostic bundle can set the
//! two side by side: a node the client may read and the daemon may not
//! is a daemon with groups from before its user was added to one.
//!
//! Nothing is opened to read it. A node's access is asked of its mode
//! and ACL, and a pad's driver and raw nodes of udev: opening a Steam
//! Controller's raw node would take its gamepad from games.

use std::os::unix::fs::MetadataExt;
use std::path::Path;

use ctrlassist_protocol::rpc::{HostNode, HostReport, NodeAccess};
use rustix::fs::{Access, AtFlags, CWD, accessat};
use rustix::io::Errno;

/// The ids below this are the system's users and groups, which name no
/// person.
const FIRST_PERSON: u32 = 1000;

/// The attribute a file's POSIX ACL is kept in.
const ACL: &str = "system.posix_acl_access";

/// The groups a pad's node, or the nodes virtual pads are made through,
/// are given to: by the kernel's defaults, by a distribution's rules or
/// by the hiding service's. A process's other groups say what else is
/// installed, which a report of pads has no use for.
const PAD_GROUPS: [&str; 4] = ["ctrlassist-hider", "input", "plugdev", "uinput"];

/// The programs that take pads or change who may open them, by process
/// name.
const PROGRAMS: [&str; 3] = ["steam", "joycond", "inputplumber"];

/// Reads the host report of this process. It reads `/proc`, `/etc` and
/// udev, so it is called off a task that must not wait.
#[must_use]
pub fn read() -> HostReport {
    let os = std::fs::read_to_string("/etc/os-release").unwrap_or_default();
    let users = std::fs::read_to_string("/etc/passwd").unwrap_or_default();
    let groups = std::fs::read_to_string("/etc/group").unwrap_or_default();
    let mut held: Vec<u32> = rustix::process::getgroups()
        .unwrap_or_default()
        .into_iter()
        .map(rustix::process::Gid::as_raw)
        .collect();
    held.push(rustix::process::getegid().as_raw());
    let comms = std::fs::read_dir("/proc")
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| std::fs::read_to_string(entry.path().join("comm")).ok());
    let nodes = ctrlassist_device::connected()
        .unwrap_or_default()
        .into_iter()
        .filter(|found| !found.is_own_output())
        .map(|found| {
            let origin = ctrlassist_device::node_origin(&found);
            HostNode {
                pad: found.identifiers.id().to_string(),
                driver: origin.driver,
                event: access(&found.node, &users, &groups),
                raw: origin
                    .raw_nodes
                    .iter()
                    .map(|raw| access(raw, &users, &groups))
                    .collect(),
            }
        })
        .collect();
    HostReport {
        kernel: std::fs::read_to_string("/proc/sys/kernel/osrelease")
            .ok()
            .map(|release| release.trim().to_string())
            .filter(|release| !release.is_empty()),
        os_id: os_release_field(&os, "ID"),
        os_version: os_release_field(&os, "VERSION_ID"),
        uinput: may(Path::new("/dev/uinput"), Access::WRITE_OK),
        uhid: may(Path::new("/dev/uhid"), Access::WRITE_OK),
        groups: pad_groups(&groups, &held),
        sessions: crate::sessions::read(rustix::process::getuid().as_raw()),
        programs: programs_among(comms),
        nodes,
    }
}

/// Returns a field of `os-release`, without its quotes.
fn os_release_field(text: &str, key: &str) -> Option<String> {
    text.lines()
        .find_map(|line| line.strip_prefix(key)?.strip_prefix('='))
        .map(|value| value.trim().trim_matches('"').to_string())
        .filter(|value| !value.is_empty())
}

/// Returns whether this process is allowed `access` to `node`, asked of
/// the node's mode and ACL with nothing opened.
fn may(node: &Path, access: Access) -> bool {
    accessat(CWD, node, access, AtFlags::empty()).is_ok()
}

/// Returns the name `text` gives the id `id`, where `text` is in the
/// form of `/etc/passwd` or `/etc/group`: a name, a password and an id,
/// with colons between.
fn name_in(text: &str, id: u32) -> Option<&str> {
    text.lines().find_map(|line| {
        let mut fields = line.split(':');
        let name = fields.next()?;
        let listed: u32 = fields.nth(1)?.parse().ok()?;
        (listed == id && !name.is_empty()).then_some(name)
    })
}

/// Returns what a report says of the user or group `id`: its name from
/// `text` if it is a system one, its number if `text` has no name for
/// it, and `other` if it may be a person's.
fn named(text: &str, id: u32) -> String {
    if id >= FIRST_PERSON {
        return "other".to_string();
    }
    name_in(text, id).map_or_else(|| id.to_string(), str::to_string)
}

/// Returns which of [`PAD_GROUPS`] are among `held`, by their names in
/// `text`, in order and each once.
fn pad_groups(text: &str, held: &[u32]) -> Vec<String> {
    let mut groups: Vec<String> = held
        .iter()
        .filter_map(|id| name_in(text, *id))
        .filter(|name| PAD_GROUPS.contains(name))
        .map(str::to_string)
        .collect();
    groups.sort();
    groups.dedup();
    groups
}

/// Returns which of [`PROGRAMS`] are among the process names `comms`,
/// in order and each once.
fn programs_among(comms: impl Iterator<Item = String>) -> Vec<String> {
    let mut running: Vec<String> = comms
        .filter_map(|comm| {
            PROGRAMS
                .iter()
                .find(|program| **program == comm.trim())
                .map(|program| (*program).to_string())
        })
        .collect();
    running.sort();
    running.dedup();
    running
}

/// Returns who may open `node`, and whether this process may, with the
/// owner and the group named from `users` and `groups`. A node that has
/// gone has no mode, owner or group.
fn access(node: &Path, users: &str, groups: &str) -> NodeAccess {
    let metadata = std::fs::metadata(node).ok();
    // A buffer too short for the ACL says there is one, as a read does.
    let acl = !matches!(
        rustix::fs::getxattr(node, ACL, &mut [0u8; 0]),
        Err(Errno::NODATA | Errno::OPNOTSUPP | Errno::NOENT)
    );
    NodeAccess {
        node: node.display().to_string(),
        mode: metadata
            .as_ref()
            .map(|metadata| format!("{:04o}", metadata.mode() & 0o7777)),
        owner: metadata
            .as_ref()
            .map(|metadata| named(users, metadata.uid())),
        group: metadata
            .as_ref()
            .map(|metadata| named(groups, metadata.gid())),
        acl: metadata.is_some() && acl,
        readable: may(node, Access::READ_OK),
        writable: may(node, Access::WRITE_OK),
    }
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::PermissionsExt;

    use super::*;

    const GROUPS: &str =
        "root:x:0:\ninput:x:174:alex\ndocker:x:131:alex\nctrlassist-hider:x:985:\nalex:x:1000:\n";

    /// Checks that a system user or group is named, one with no entry
    /// is given by its number, and one that may be a person's is
    /// `other`, whatever name it has.
    #[test]
    fn a_person_s_user_or_group_is_never_named() {
        assert_eq!(named(GROUPS, 174), "input");
        assert_eq!(named(GROUPS, 985), "ctrlassist-hider");
        assert_eq!(named(GROUPS, 26), "26");
        assert_eq!(named(GROUPS, 1000), "other");
        assert_eq!(named(GROUPS, 65534), "other");
    }

    /// Checks that of the groups a process holds, only those a pad's
    /// node is given to are listed, each once and in order: not root's,
    /// not another program's, not a person's own.
    #[test]
    fn the_groups_listed_are_the_ones_that_open_pads() {
        assert_eq!(
            pad_groups(GROUPS, &[1000, 985, 131, 174, 174, 0]),
            ["ctrlassist-hider", "input"]
        );
        assert!(pad_groups(GROUPS, &[1000, 131, 0]).is_empty());
    }

    /// Checks that a program is found by its whole process name, with
    /// the line's end left off.
    #[test]
    fn a_program_is_found_by_its_process_name() {
        let comms = [
            "steam\n",
            "steamwebhelper\n",
            "joycond\n",
            "steam\n",
            "bash\n",
        ];
        assert_eq!(
            programs_among(comms.into_iter().map(str::to_string)),
            ["joycond", "steam"]
        );
    }

    /// Checks that `os-release`'s fields are read without their quotes,
    /// and that one field isn't taken for another that starts alike.
    #[test]
    fn an_os_release_field_is_read_without_its_quotes() {
        let text = "NAME=\"NixOS\"\nID=nixos\nVERSION_ID=\"26.11\"\nID_LIKE=\"\"\n";
        assert_eq!(os_release_field(text, "ID").as_deref(), Some("nixos"));
        assert_eq!(
            os_release_field(text, "VERSION_ID").as_deref(),
            Some("26.11")
        );
        assert_eq!(os_release_field(text, "ID_LIKE"), None);
        assert_eq!(os_release_field(text, "BUILD_ID"), None);
    }

    /// Checks a file's access as it is and after its mode is taken
    /// away: the mode is given in octal, the file has no ACL, and what
    /// this process may do follows the mode. Root may open anything, so
    /// that half is left out for it.
    #[test]
    fn a_node_s_access_follows_its_mode() {
        let file = tempfile::NamedTempFile::new().unwrap();
        std::fs::set_permissions(file.path(), std::fs::Permissions::from_mode(0o640)).unwrap();
        let open = access(file.path(), "", "");
        assert_eq!(open.mode.as_deref(), Some("0640"));
        assert!(!open.acl);
        assert!(open.readable && open.writable, "{open:?}");

        std::fs::set_permissions(file.path(), std::fs::Permissions::from_mode(0o000)).unwrap();
        let closed = access(file.path(), "", "");
        assert_eq!(closed.mode.as_deref(), Some("0000"));
        if !rustix::process::getuid().is_root() {
            assert!(!closed.readable && !closed.writable, "{closed:?}");
        }

        let gone = access(Path::new("/dev/input/no-such-node"), "", "");
        assert_eq!((gone.mode, gone.owner, gone.group), (None, None, None));
        assert!(!gone.acl && !gone.readable && !gone.writable);
    }

    /// Checks that this process's own report can be read, and names a
    /// kernel.
    #[test]
    fn this_process_s_report_is_read() {
        let report = read();
        assert!(report.kernel.is_some(), "{report:?}");
    }
}
