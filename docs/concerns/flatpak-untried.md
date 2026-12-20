# The Flatpak, mostly untried

The [Flatpak](../../packaging/README.md#flatpak) was tried once, on 2026-12-09, on the development machine: NixOS, Flatpak 1.18.4, the 26.08 runtime. From a bundle installed there the command ran, the daemon listed the host's pads at start and by their records, a profile started on fake pads and its virtual pad appeared on the host, a second instance's command reached the daemon, and a daemon started without the network share said so and refused the start at once. Its logs were read from the host's journal. Everything else about it is read from source or reasoned, and the bundle has been rebuilt since without being installed.

On 2026-12-16, not installed but run in its sandbox by `flatpak-builder --run`, with the manifest's permissions: the daemon found the runtime's PipeWire plugin, made a virtual pad's sink and source in the host's PipeWire, and saw the host's sound cards and where each is in sysfs.

On 2026-12-20, from bundles installed on the same machine, by the maintainer, on Plasma 6: the launcher's entry opened the window, which had the session bus start the daemon and the tray; a profile of two DualSense pads, one on USB and one on Bluetooth, ran as a virtual DualSense, its controls passed through; with the pads only grabbed, motion, the touchpad and the virtual pad's lights were missing, as written, and a grabbed pad on Bluetooth didn't beep; a tone couldn't be played at all until the manifest asked for PipeWire's PulseAudio socket; shown the host's hiding service, the daemon was admitted and hid the pads, and every pad and the virtual pad then buzzed, blinked and beeped, as did both pads free, with no profile running (a free one on USB was reported once, earlier that day, to buzz without blinking, with nothing in the journal, and it wasn't seen again: [a concern](free-pad-raw-node-by-anothers-rule.md) has what a free pad's lights rest on); the window's **Start at login** wrote and removed the desktop's autostart entry, and at a login the tray and the daemon came up with the window closed, one icon on the panel, the daemon watching logind's seats. What each showed is in [the architecture](../architecture.md#in-a-flatpak).

Not seen, from the bundle:

- **A real pad's audio,** but for its tone: a game's sound heard, haptics felt, a microphone spoken into. A DualSense's sound card was turned up from inside, by the log.
- **The tray's composed icons, looked at.** They reach the panel through the one directory shared with the host; the tray was seen registered with a Plasma panel, and nobody wrote down what the panel drew. The window opens, which a build that passes says nothing of: it loads OpenGL, EGL, Wayland and xkbcommon at run time, which no linker lists, so it is opened again at each release.
- **The app's icon** as a launcher or a software center draws it, and the desktop entry in a launcher at all.
- **A grabbed pad beside a running Steam,** and Steam's blacklist written from inside the sandbox, for a distribution's Steam or for Steam's own Flatpak.
- **A virtual Xbox pad made from it.** The generic one and a DualSense were.
- **The icon theme's name** read through the `kdeglobals` permission.
- **The permissions taken away in Flatseal.** `flatpak run --unshare=network` and `flatpak override` were tried for the network share alone.
- **Any host but one.** One release of udev against one runtime's libudev; one desktop, so one Background portal and one tray host; Flatpak from nixpkgs. A user who doesn't linger, whose bus-started daemon and tray end with the session.

Not seen anywhere, and what the Flatpak is for:

- **A Steam Deck, in Desktop Mode and in Gaming Mode, and Bazzite.** Whether `/dev/uinput` and `/dev/uhid` open there and by whose rule; whether Steam sees the virtual pad, which the one report against 0.4.0's Flatpak said it didn't on a Deck (legacy issue #13, its cause never found); what Steam shows for a grabbed Xbox pad and a grabbed DualSense, and when the blacklist takes effect where Steam runs for the whole session; what the daemon sees with InputPlumber on, and off; whether udev's events reach a Flatpak there as they did here; whether the autostart entry the window asks for, or anything a user can write, starts the daemon in Gaming Mode; whether files under `/etc` outlast a SteamOS update.

Not shown by any check:

- **CI builds the bundle and doesn't run it,** so a bundle whose daemon can't start is found by hand or not at all: [an idea](../ideas/flatpak-run-in-ci.md) has what running it there needs.
- **The release's jobs for it run only for a tag.** Until one has, the bundle on a release, its attestation and `just verify-assets`' check of it are as written and never run.

Chosen without the maintainer, by the recommendation made as it was built, and not reviewed since. Each is as the code stands; what was set aside follows it.

- **udev by two permissions and one listener.** Set aside: a second way of watching in a sandbox, as inotify on `/dev/input`.
- **The window by the app ID, and the tray's icon registered under its connection's own name, in every channel.** Set aside: each only in the Flatpak, by a build switch or where `/.flatpak-info` is. GNOME's AppIndicator extension was never seen with the tray registered so; a Plasma 6 panel was. The tray's name for the bus to start it by is under the app ID, and reviewed.
- **The window as the app's command.** Set aside: the command, with the desktop entry starting the tray, as 0.4.0 had.
- **One directory shared for the tray's icons.** Set aside: the icons sent as pixels over the bus, which needs no permission; or the whole runtime directory, which would let a command outside the sandbox reach the Flatpak's daemon.
- **The host's udev rule as text in the guide.** Set aside: a script run once through `flatpak-spawn --host`.
- **The 26.08 freedesktop runtime; the notifications' bus name; real-time scheduling left refused.** Set aside: the KDE runtime; the notification portal; rtkit through the portal.
- **Tools from the flake, crate sources written at each build, the icon and its license fetched by the manifest at a pinned release, and no linter for manifests.** Set aside: Flathub's own builder image; a committed source list; the two files committed.
- **No check that runs a sandbox:** neither a virtual machine check with bubblewrap alone nor the bundle run in CI.
- **The release's bundle built and attested by the release workflow, for x86_64.** Set aside: a bundle attached by hand, unattested.

**Risk.** Medium for the Flatpak's own users, none for a package's: nothing here is on a package's path. The bundle is named experimental wherever it is offered, and the guide says what has been tried. The likeliest failures are loud and early, a window that doesn't open or a daemon that lists no pad; the quiet one is on a Deck, where the virtual pad may be made and not seen by Steam.

**Mitigation.** The daemon refuses at once, with the reason, where udev can't reach it, and the window's Diagnostics report and `journalctl --user -t ctrlassist-daemon` say what it saw. The release checklist in [`packaging/README.md`](../../packaging/README.md#releasing) has the bundle installed and the window opened from it before a draft is published.

**Closes when.** The maintainer has gone through the choices above, each kept or changed; the first list has been gone through on a desktop from a release's bundle, and what each showed is written in [the architecture](../architecture.md#in-a-flatpak), or as a concern of its own if it didn't hold. The Deck's and Bazzite's lines stay open, here or in a doc of their own, until someone with the hardware answers them.
