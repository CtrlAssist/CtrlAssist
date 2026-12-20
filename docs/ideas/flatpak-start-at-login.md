# The Flatpak restarted, and started where there is no desktop

The Flatpak's daemon and tray are [started by the session bus](../architecture.md#started-by-the-session-bus) for a client that finds none, and at login by an autostart entry the window's **Start at login** switch asks the desktop's Background portal for. A Flatpak exports no systemd unit, so two things a package's user units give have no counterpart:

- **A restart when the daemon fails.** The bus runs it as a transient service, which nothing restarts; the next client to open starts it again. A supervisor of the project's own would need a delay between tries, which is a new timeout.
- **A start in a session with no desktop,** such as a Steam Deck's Gaming Mode, which probably runs no autostart entry.

The way that was read for both, not tried: **two user units the guide gives, for the user to save.** Each runs `flatpak run --command=ctrlassist io.github.ctrlassist.CtrlAssist service …`, so the units, the restart and `journalctl -u` come back, and nothing is asked of the sandbox. It asks the user to write files; whether a user unit starts in Gaming Mode isn't known; and beside the switch it would start a second tray, which ends on finding the first, so the guide would have the switch turned off.

Set aside: a unit the app writes itself, which needs `--filesystem=~/.config/systemd`, a permission a reviewer of any store would ask about; and the Flatpak portal's `Spawn`, which has nothing to hold a second daemon off.

**Why deferred.** Which of them works where the Flatpak is for, a Deck in Gaming Mode, can only be seen there, and nobody with one has tried it.

**Would bring it in.** Someone on a Steam Deck or Bazzite who can say what Gaming Mode starts.
