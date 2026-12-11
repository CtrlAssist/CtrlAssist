# The Flatpak started at login

Nothing starts the Flatpak's daemon or tray: a Flatpak exports desktop entries, icons, bus service files and metainfo, and no systemd unit, so the packages' user units, their restart on failure and the real-time drop-in have no counterpart. The guide has both started by hand.

The ways that were read, none tried:

- **Two user units the guide gives, for the user to save.** Each runs `flatpak run --command=ctrlassist io.github.ctrlassist.CtrlAssist service …`, so the units, the restart and `journalctl -u` come back, and nothing is asked of the sandbox. The answer preferred when this was looked at. It asks the user to write files, and whether a user unit starts in a Steam Deck's Gaming Mode isn't known.
- **The Background portal,** whose `RequestBackground` writes an autostart entry for one command. The portal writes the command unquoted, so a shell line that starts two things doesn't survive: it would take a verb that runs the daemon and the tray together. The portal also watches for instances with no window, and tells the user of them or, where the user said no, kills them: the daemon and the tray are such instances. A desktop's autostart entries are probably not run in Gaming Mode.
- **D-Bus activation** of the daemon by a service file under the app ID, which a Flatpak may export: the window or the tray would start it by name. Nothing then starts the tray.
- **A unit the app writes itself,** which needs `--filesystem=~/.config/systemd`, a permission a reviewer of any store would ask about.

**Why deferred.** Which of them works where the Flatpak is for, a Deck in Gaming Mode, can only be seen there, and nobody with one has tried it.

**Would bring it in.** Someone on a Steam Deck or Bazzite who can say what Gaming Mode starts.
