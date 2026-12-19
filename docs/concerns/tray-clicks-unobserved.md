# What a click on the tray's icon does was read, not clicked

A left click on the tray's icon opens the window and a right click opens the menu. The tray leaves ksni's `MENU_ON_ACTIVATE` off, so ksni serves the host the `Activate` method of `org.kde.StatusNotifierItem`, and a host that calls it reaches `PadTray::activate` (`crates/ctrlassist-tray/src/tray.rs`). Which click calls it is each host's to say.

**What is known.** Nothing observed: the tray's tests call `activate` themselves, and hold only that the toolkit's switch is off. The rest was read.

- **KDE Plasma** calls `Activate` on a left click and asks for the menu on a right one, by its system tray's `StatusNotifierItem.qml`.
- **GNOME's AppIndicator extension** looks for an `Activate` method on the item, by its `indicatorStatusIcon.js`. Where there is one, a left click waits out the desktop's double-click time and then opens the menu, a second click within that time calls `Activate`, and a right click opens the menu at once. So there the window takes a double click, and the menu's left click is slower by that wait. ksni's own comment on its menu-only item says the same.

**Risk.** Low. On Plasma the two clicks do what the guide says or they don't, and the menu's **Settings** opens the window either way. On GNOME the cost is the wait and the double click, which the guide's GUI & Tray page says of it, and its Requirements page says was read and not clicked.

**Mitigation.** None. Giving the left click to the menu instead would take the wait away on GNOME, and the window's left click from every host with it.

**Closes when.** The icon is clicked on a current Plasma, and on GNOME with the extension, and the guide's sentence says what was seen.
