# The tray is slow to come up with no icon theme

Where the desktop has none of the icons the tray asks for, the tray spends seconds looking for them before it puts its icon up. Until then a panel has nothing to show and nothing answers for its menu. Its notification settings are served meanwhile, and the daemon isn't held up.

**What is known.** In a NixOS virtual machine with no icon theme installed, on 2026-12-23, the tray's log had four to six seconds between "the tray's settings are served" and "the tray is up", over several starts of the 0.5.1 packages' binary. With Breeze's icons installed, and nothing else changed, it was 5 ms or less. On the maintainer's Plasma desktop it is under a quarter of a second.

What it does in between is compose its icons (`compose_icons`), which looks up the pad and each badge's glyph through `ctrlassist-icons`. A lookup that finds nothing walks every theme for each name the icon may go by, once for each icon; the answer is then remembered. That this is where the time goes is from reading the code and from the theme's effect, not from a profile.

**Risk.** Low. Every desktop with a panel brings an icon theme, and one that has the pad and the badges ends each search early. A theme that lacks some of them, or a bare compositor with a panel of its own, would be somewhere between the two; neither was tried.

**Mitigation.** Installing an icon theme, such as Breeze or Adwaita.

**Closes when.** The tray puts its icon up before it looks for the pictures, or a search that finds nothing is made cheap, and a start with no theme is timed again.
