# What has not been tried on another system

CtrlAssist is used on NixOS with KDE Plasma, on systemd 262. The packages are installed in containers of each distribution, where systemd doesn't run. What follows was reasoned or read, and never tried, as of December 2026:

- **systemd before 262.** The hiding service's unit and rule are thought to need nothing newer than 248 ([minimum versions](../architecture.md#minimum-versions)); no systemd before 262 has been run, the older kernel's virtual machine check being Linux 6.12 under the same systemd.
- **SELinux enforcing,** as Fedora has it: whether its policy lets the hiding service, a user of its own with no capabilities, write its markers and open the nodes its group is given.
- **The script run after removal, and the Arch upgrade script,** by a built package on a machine. The install scripts are run in the containers; these two are not.
- **`just verify-release` against a signed release.** The workflow checks every signature as it builds (`just verify-assets`); the recipe that repeats it from the maintainer's machine has no run recorded.
- **A notification's body on a server that reads it as markup.** The tray escapes what it puts there; a profile named with `<` or `&` hasn't been looked at on a desktop.

What needs a pad in hand is in [hardware checks owed](hardware-checks-owed.md), the packages' units and rules on a machine among it.

**Risk.** Low to medium. Each is a place where a first user on another system would meet what nobody here has: SELinux is the one that could stop the hiding service outright.

**Mitigation.** None beyond the containers and the virtual machine checks ([testing](../testing.md)).

**Closes when.** Each has been tried, by the maintainer or by a report, and what it showed is in [the architecture](../architecture.md#what-the-platform-does) or a concern of its own.
