# AppStream metainfo and an icon of its own

The packages and the Flatpak ship a metainfo file, `packaging/freedesktop/io.github.ctrlassist.CtrlAssist.metainfo.xml`, which is what a software center shows of an application. Two things it and the desktop entry still lack:

- **A release list.** The metainfo has none. One kept by hand is forgotten at a release; `ctrlassist-docgen` writing it from the workspace version and the changelog, with a check as `docs-gen-check` is, is what [the Flatpak plan](../plans/flatpak.md) recommends.
- **An icon of CtrlAssist's own.** The settings window's desktop entry uses the theme's `applications-games` icon, as the tray and the window's logo do, so CtrlAssist has no mark of its own in a launcher or a task switcher. The Flatpak, which must export an icon under the app ID for its metainfo to be composed, carries that same pad as KDE's Breeze theme draws it, with Breeze's notice and license: one theme's picture under CtrlAssist's name, and not a mark of its own either. `docs/artwork/icon_48.svg` is 0.4.0's, kept in git LFS, which a source archive and a Nix build from a clean tree get as a pointer and not as the picture.

**Why deferred.** Neither is needed to install or run, from a package, from Nix or from the Flatpak bundle. The maintainer chose one theme's pad for every face of CtrlAssist by looking at them, and kept it for the packages when the Flatpak was given Breeze's.

**Would bring it in.** A submission to Flathub, which requires both; a distribution's packaging asking for them; or artwork the maintainer wants in the pad's place.
