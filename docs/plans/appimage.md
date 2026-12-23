# An AppImage

## State

- **Status:** a plan, nothing built. Asked for in [#145](https://github.com/CtrlAssist/CtrlAssist/issues/145).
- **Next action:** the maintainer's answers under [Open questions](#open-questions), then step 1.

## Goal

One file, `ctrlassist-<version>-<arch>.AppImage`, that is downloaded, made executable and opened: the settings window comes up with the daemon and the tray running, and nothing was installed. For x86_64 and arm64, on the releases page, as an experimental channel beside the Flatpak.

**Why, with a Flatpak there already.** Both are for a machine where a package can't be installed, and neither can install the hiding service or the udev rules. The AppImage has no sandbox, so it needs no list of permissions and no runtime of its own to download; its command is the ordinary one, so `./ctrlassist-….AppImage status` works; and its daemon can be a systemd user unit, restarted when it fails, which the Flatpak's can't. It costs little to build, being the packages' own binaries in another wrapping.

**What it is not.** "Install everywhere", as the issue has it, isn't what it gives. It runs where the packages' binaries run: glibc 2.39 or newer, systemd, a Wayland session for the window. It gains the systems of that age that take none of the three packages, such as openSUSE Tumbleweed, or whose root is read-only, such as SteamOS. The guide is to say so.

## What is known

Read on 2026-12-23 and not yet run, unless it says otherwise.

- **The format.** A type 2 AppImage is a runtime, a static ELF program, with a squashfs image appended. The runtime mounts the image through FUSE under `/tmp`, sets `APPIMAGE` (the file) and `APPDIR` (the mount), and replaces itself with the image's `AppRun`, so the process that was started is the one that goes on running.
- **FUSE.** [The current runtime](https://github.com/AppImage/type2-runtime) needs no `libfuse2`, which was the usual complaint, but does need a setuid `fusermount` or `fusermount3` on the path. Without one, `--appimage-extract-and-run` unpacks to a temporary directory and runs from there.
- **Size.** The packaged 0.5.0 command and window, with the license bundle, make a 17.5 MB zstd squashfs, measured here; the runtime adds under 1 MB.
- **The libraries.** The command links libudev and libsystemd, the window fontconfig, and the window loads OpenGL, EGL, the Wayland client library and libxkbcommon as it runs. AppImage's own [exclude list](https://github.com/AppImageCommunity/pkg2appimage/blob/master/excludelist) says not to carry glibc, OpenGL, EGL, the Wayland client or fontconfig. That leaves libudev, libsystemd and libxkbcommon.
- **The bus.** A client that finds no daemon asks the session bus for one, and so does the window for a tray, and the tray for the window. With no service file the bus starts nothing: an AppImage opened with nothing more done is a window with no daemon. Both dbus-daemon and dbus-broker read service files from `$XDG_RUNTIME_DIR/dbus-1/services` ahead of every other directory; dbus-daemon doesn't watch that one, so whoever writes there calls `ReloadConfig`. systemd reads user units from `$XDG_RUNTIME_DIR/systemd/user`. Both directories go when the user's last session ends, or at a reboot for a user who lingers.
- **SteamOS's glibc** is 2.41 by [one user's report](https://forum.godotengine.org/t/steam-deck-cant-launch-linux-build-due-to-outdated-glibc-version-build-targeting-newer-glibc-version/143218), which is new enough. Not confirmed.

## Decisions

- **The packages' binaries, unchanged.** `package-build` already builds them for an old glibc and the standard ELF interpreter. A separate build would be a second thing to test, and these come with their SBOMs.
- **No library is carried.** Most of what is linked is on the exclude list, and the other three are on any machine with systemd and a Wayland desktop. Set aside: carrying glibc and everything above it, as some AppImages do to run anywhere, which means also carrying or finding Mesa's drivers.
- **`mksquashfs` and a pinned runtime, joined by the recipe,** and not `appimagetool`. nixpkgs doesn't have `appimagetool`, and what it does here is that joining. The runtime is release `20251108`, fetched by its digest, one for each architecture. Its license is MIT, with LGPL libfuse linked in, so the image carries a notice for it, as the Flatpak does for its icon.
- **`AppRun` picks the program:** the window with no arguments, else `ctrlassist` with the arguments given. It is a few lines of `sh`, shipped content and not tooling. `ctrlassist service daemon` and `service tray` need nothing more.
- **It writes its units and bus files in the runtime directory as it opens.** The window, and a command that acts, write the packages' two user units and three bus service files under `$XDG_RUNTIME_DIR` with the AppImage's path in them, then ask systemd and the bus to reload. From there on everything is as in a package: the bus starts the units, and they restart and log to the journal. Nothing is left in the home directory, and a file that was moved is right again the next time it is opened. Set aside: the window starting the daemon as its child, a second way of starting beside the bus with no restart; and bus files with no units, whose daemon nothing restarts.
- **Never over an installed CtrlAssist.** The runtime directory comes first, so its files would shadow a package's. Where the bus can already start the daemon's name from a file the AppImage didn't write, it writes nothing and says which is used.
- **It knows itself by its place:** `APPIMAGE` is set and the running binary is under `APPDIR`. `APPIMAGE` alone isn't enough, since a terminal that is itself an AppImage hands it to all it starts.
- **`KillMode=mixed` in its units.** The process that serves the FUSE mount is in the unit's control group, and by default systemd's stop signals it with the daemon: the daemon's own binary could go from under it while it gives the pads back. `mixed` signals the daemon alone and ends the rest after it. This is read from the runtime's source; step 1 tries it.
- **Not in it:** the hiding service, which runs as a user of its own from a system unit; the udev rules; the real-time drop-in; shell completions. A hiding service the host has is found at its socket, as by any daemon. The guide's text for adding the uinput rule by hand, on the Flatpak's page, moves to where both pages include it.
- **Released as the packages are:** built in the same job for both architectures, under the same provenance and SBOM attestations, checked by `just verify-assets`. Unlike the Flatpak it needs no job of its own.
- **Experimental,** with a page beside the Flatpak's, until someone other than us has used it.

## Risks

- **The input thread's code is read through FUSE.** A page of the binary not in memory is fetched by a user process that decompresses it, and nothing locks the daemon's memory. A page evicted under memory pressure, as beside a large game, could stall input longer than a disk would. Step 1 measures it; if it shows, the AppImage's units run a copy unpacked in the runtime directory.
- **A stale unit.** A file deleted or renamed while its daemon runs can't be started again until it is next opened. The error is systemd's, and Troubleshooting is to name it.
- **Two versions at once.** Opening a newer AppImage beside a running older daemon is the packages' upgrade case, which the check of releases already reports. The files written last win at the next start.

## Steps

1. **Spike:** an AppImage put together by hand from the packaged binaries. Does it run with `fusermount3` alone, and by extract-and-run? Do hand-written runtime units and bus files start the daemon on dbus-broker and on dbus-daemon? Does the daemon outlive the window's mount, and stop cleanly with `KillMode=mixed` and without? What is input latency with the page cache dropped, against the unpacked binary? Findings are written here, then **stop for review**.
2. **The recipe:** `just package-appimage`, `AppRun`, the notice and the icon, with `mksquashfs` in the dev shell. `just package-test` runs its command by extract-and-run in the same four containers, FUSE not being allowed there, and in openSUSE Tumbleweed.
3. **The runtime files:** finding that it is an AppImage, writing the units and bus files, and leaving an installed CtrlAssist alone. Unit tests over a temporary directory and a private bus; the AppImage's units checked to differ from the packages' only in path and `KillMode`.
4. **Start at login,** by the answer to question 2.
5. **A VM check,** `just vm appimage`: the file run in a NixOS machine with FUSE and no CtrlAssist installed; the daemon started through the bus, a profile started on fake pads, the daemon killed and seen to restart, then stopped with its pads given back.
6. **CI and release:** the `packages` job builds it, `build-packages.yml` stages and signs it, and `release.yml` and `verify-assets` list it.
7. **The guide and docs:** an AppImage page under Experimental, a line in Installation and Requirements, the supply-chain page, `packaging/README.md`, the architecture, and a concern listing what is untried.
8. **By hand, on real hardware:** the window opened from a file manager, a profile with real pads, a logout and login, on Plasma and on one machine that isn't NixOS. Then this plan is migrated and deleted.

## Open questions

1. **Is it wanted beside the Flatpak?** It is a second experimental channel to try at each release, for one request so far. *Recommended: yes,* since it reuses the packages' binaries and jobs. If only one is worth keeping, this one lacks less.
2. **Start at login: on or off to begin with?** The switch would write the same units and bus files under the home directory and enable them, and remove them when turned off. The Flatpak's switch starts on. *Recommended: off for the AppImage,* so that trying a downloaded file leaves nothing behind; the setting's default then depends on the channel.
3. **Which icon?** The format requires a picture. *Recommended: the project's own, `docs/artwork/icon_48.svg`,* which needs no third-party notice, where the Flatpak carries Breeze's. The files are in Git LFS, which the release job doesn't fetch today, so the recipe's copy would live under `packaging/`.

## Left for later

Each becomes an entry in `docs/ideas/` when the plan retires.

- **Updates in place.** An AppImage can name where its next release is, for AppImageUpdate and Gear Lever to fetch; it takes a `.zsync` file for each asset. Until then a newer one is downloaded by hand.
- **A launcher entry.** Tools such as Gear Lever and AppImageLauncher make one from the desktop entry inside. Writing our own is more to leave in the home directory.
- **Installing the hiding service from it,** by a command run as root. It is what the AppImage and the [Flatpak](../ideas/flatpak-host-hiding-service.md) both lack most, and the same work for both.

## Deviations

None yet.
