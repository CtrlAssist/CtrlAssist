# The desktop's own sound for identify

`identify` plays a DualSense two rising notes the daemon makes. It could play the desktop's sound theme's `device-added` in their place, where one is found: a sound the person knows, in the desktop's style. Desktops ship them by the freedesktop sound theme specification, under `share/sounds/<theme>/stereo/`, each an Ogg Vorbis file; KDE's `ocean` and `freedesktop` were on the maintainer's machine.

**Why deferred.** The made tone was heard on both connections and found good enough (the maintainer, 2026-12-18). The theme's sound costs a Vorbis decoder that passes the license and one-version gates, finding which theme is in use, which is each desktop's own setting (KDE's `kdeglobals`, GNOME's `gsettings`) and none for a daemon without a desktop, and a fallback for a theme without the sound and for the Flatpak, which sees its runtime's theme and not the host's. The made tone stays either way, as that fallback.

**Would bring it in.** People finding the tone out of place beside their desktop's sounds, or a second use for a decoder.
