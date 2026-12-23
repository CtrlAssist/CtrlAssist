# An AppImage

## State

- **Status:** a plan, nothing built. Asked for in [#145](https://github.com/CtrlAssist/CtrlAssist/issues/145). The maintainer has said yes to the channel, chosen the icon and settled the start at login, on 2026-12-23.
- **Next action:** the maintainer reads this and answers the two [open questions](#open-questions). The spike isn't started before that.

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
- **What the format's own docs ask,** read from [their source](https://github.com/AppImage/docs.appimage.org) at `08855f1`. They are about building the file, and say nothing of a background service, a systemd unit or a start at login. What bears on this:
  - An AppImage doesn't need to be installed, and may be kept anywhere. A launcher entry is left to tools the user picks, such as AppImageLauncher, which asks first.
  - Whatever needs the file's own path uses `APPIMAGE`.
  - Libraries that can't be expected on every target system are carried, and the build is made on the oldest Ubuntu LTS still supported. The glibc here is newer than that, so [AppImageHub](https://github.com/AppImage/AppImageHub), whose rules require that release, isn't open to this file.
  - **Portable mode:** with a directory named for the file plus `.config` or `.home` beside it, the runtime points `XDG_CONFIG_HOME` or `HOME` there. A unit or an autostart entry written by those variables would then be where the desktop doesn't look.

### How others start from an AppImage

Read from each project's source on 2026-12-23.

| Project | What it starts | How | Asks first? |
|---|---|---|---|
| [appimaged](https://github.com/probonopd/go-appimage/blob/master/src/appimaged/prerequisites.go), from an AppImage author | A daemon | Run by hand, it writes a user unit with the AppImage's path under `~/.config/systemd/user`, enables it, and has systemd run it | No |
| [Sunshine](https://github.com/LizardByte/Sunshine/blob/master/packaging/linux/AppImage/AppRun), the nearest to this one: a service that makes virtual pads | A daemon | `--install` writes a user unit with the AppImage's path in the home directory, and the udev rule and modules through `sudo`; `--remove` undoes it | It is a command of its own |
| [Nextcloud](https://github.com/nextcloud/desktop/blob/master/src/common/utility_unix.cpp) | A tray app, at login | `~/.config/autostart`, with `Exec=` the path from `APPIMAGE` | A setting |
| [Tauri's autostart plugin](https://github.com/tauri-apps/plugins-workspace/blob/v2/plugins/autostart/src/lib.rs) | An app, at login | An autostart entry with the path from `APPIMAGE` | The app's choice |

So a daemon as a **systemd user unit naming the AppImage** is what others do, and so is a **desktop autostart entry** for a tray. None of the four writes its unit in the runtime directory: that part of the recommendation below is this plan's own.

## Decisions

- **The packages' binaries, unchanged.** `package-build` already builds them for an old glibc and the standard ELF interpreter. A separate build would be a second thing to test, and these come with their SBOMs.
- **No library is carried.** Most of what is linked is on the exclude list, and the other three are on any machine with systemd and a Wayland desktop. Set aside: carrying glibc and everything above it, as some AppImages do to run anywhere, which means also carrying or finding Mesa's drivers.
- **`mksquashfs` and a pinned runtime, joined by the recipe,** and not `appimagetool`. nixpkgs doesn't have `appimagetool`, and what it does here is that joining. The runtime is release `20251108`, fetched by its digest, one for each architecture. Its license is MIT, with LGPL libfuse linked in, so the image carries a notice for it, as the Flatpak does for its icon.
- **`AppRun` picks the program:** the window with no arguments, else `ctrlassist` with the arguments given. It is a few lines of `sh`, shipped content and not tooling. `ctrlassist service daemon` and `service tray` need nothing more.
- **Never over an installed CtrlAssist.** The runtime directory comes first, so its files would shadow a package's. Where the bus can already start the daemon's name from a file the AppImage didn't write, it writes nothing and says which is used.
- **It knows itself by its place:** `APPIMAGE` is set and the running binary is under `APPDIR`. `APPIMAGE` alone isn't enough, since a terminal that is itself an AppImage hands it to all it starts.
- **`KillMode=mixed` in its units.** The process that serves the FUSE mount is in the unit's control group, and by default systemd's stop signals it with the daemon: the daemon's own binary could go from under it while it gives the pads back. `mixed` signals the daemon alone and ends the rest after it. This is read from the runtime's source; step 1 tries it.
- **Not in the AppImage's own running:** the hiding service, which runs as a user of its own from a system unit; the udev rules; the real-time drop-in; shell completions. A hiding service the host has is found at its socket, as by any daemon. What of these a command puts on the host is [question 2](#open-questions).
- **Released as the packages are:** built in the same job for both architectures, under the same provenance and SBOM attestations, checked by `just verify-assets`. Unlike the Flatpak it needs no job of its own.
- **Experimental,** with a page beside the Flatpak's, until someone other than us has used it.
- **Its icon is Breeze's gamepad,** the one the Flatpak carries, so the two look alike. It needs the same LGPL notice and is fetched by the same pinned address and digest. The format wants a PNG too, `.DirIcon`, which is drawn from the SVG as the file is built.
- **It starts at login unless told not to,** so that a package, the Flatpak and the AppImage behave the same. The window's switch, on to begin with, writes one file, `~/.config/autostart/io.github.ctrlassist.CtrlAssist.desktop`, which runs the tray, which asks the bus for the daemon: what the Flatpak's portal writes.
  - `TryExec=` names the AppImage, and the autostart specification says an entry whose program isn't there must not be started. A deleted AppImage leaves a file that does nothing.
  - The entry is written again with the current path each time the window opens, so a newer download takes over from the older.
  - What it costs: opening the file once is enough to have it at each login, until the switch is turned off. The guide is to say so.
  - In portable mode the switch isn't offered.
  - Set aside: off to begin with, this plan's first recommendation, whose reason was a unit left pointing at a deleted file.

## Risks

- **The input thread's code is read through FUSE.** A page of the binary not in memory is fetched by a user process that decompresses it, and nothing locks the daemon's memory. A page evicted under memory pressure, as beside a large game, could stall input longer than a disk would. Step 1 measures it; if it shows, the AppImage's units run a copy unpacked in the runtime directory.
- **A stale path.** A file deleted or renamed while its daemon runs can't be started again until it is next opened. The error is systemd's, and Troubleshooting is to name it.
- **Two versions at once.** Opening a newer AppImage beside a running older daemon is the packages' upgrade case, which the check of releases already reports. The files written last win at the next start.

## Steps

1. **Spike:** an AppImage put together by hand from the packaged binaries. Does it run with `fusermount3` alone, and by extract-and-run? Do hand-written runtime units and bus files start the daemon on dbus-broker and on dbus-daemon? Does the daemon outlive the window's mount, and stop cleanly with `KillMode=mixed` and without? What is input latency with the page cache dropped, against the unpacked binary? Findings are written here, then **stop for review**.
2. **The recipe:** `just package-appimage`, `AppRun`, the notice and the icon, with `mksquashfs` in the dev shell. `just package-test` runs its command by extract-and-run in the same four containers, FUSE not being allowed there, and in openSUSE Tumbleweed.
3. **Starting the daemon and the tray,** by the answer to question 1: finding that it is an AppImage, writing the files, and leaving an installed CtrlAssist alone. Unit tests over a temporary directory and a private bus; the AppImage's units checked to differ from the packages' only in path and `KillMode`.
4. **Start at login:** the window's switch offered in an AppImage, with the autostart entry written in place of the portal's. Tests over a temporary directory, portable mode among them.
5. **A VM check,** `just vm appimage`: the file run in a NixOS machine with FUSE and no CtrlAssist installed; the daemon started through the bus, a profile started on fake pads, the daemon killed and seen to restart, then stopped with its pads given back.
6. **CI and release:** the `packages` job builds it, `build-packages.yml` stages and signs it, and `release.yml` and `verify-assets` list it.
7. **The guide and docs:** an AppImage page under Experimental, a line in Installation and Requirements, the supply-chain page, `packaging/README.md`, the architecture, and a concern listing what is untried.
8. **By hand, on real hardware:** the window opened from a file manager, a profile with real pads, a logout and login, on Plasma and on one machine that isn't NixOS. Then this plan is migrated and deleted.

## Open questions

1. **How are the daemon and the tray started?** Not decided. In each of A to C the AppImage's path is in the files, and the bus starts what they name.
   - **A. User units and bus files in the runtime directory,** written each time the window, the tray or a command that acts is run. The daemon restarts and logs as a package's does. Nothing of it outlasts the session, so nothing is left to remove, and a moved file is right again when next opened. The directories are documented for files made as a session runs, but no other AppImage was found doing it. *Recommended.*
   - **B. The same files in the home directory,** as appimaged does. The best trodden way. They stay after the AppImage is deleted, and need a way to be removed.
   - **C. The same as B, written only by an install command,** as Sunshine does. Nothing is written unasked, but a file that is only opened shows a window with no daemon.
   - **D. The window starts them as its children.** No files, no restart, and a second way of starting beside the bus.
2. **What does a command put on the host, and is it shared with the Flatpak?** Not decided; the maintainer asked for this to be thought through. The name is a placeholder: `sudo ./ctrlassist-….AppImage system install`, with `system remove` beside it.

   **Two layers, unlike in kind.** Sunshine's `--install` has only the first.

   | | Device access | The hiding service |
   |---|---|---|
   | Put on the host | `70-ctrlassist.rules` and the `modules-load.d` file | A user, a socket, a service, `72-ctrlassist-hide.rules` and a binary |
   | Runs as | Nothing: udev and the kernel read them | A system service, started by its socket |
   | With the AppImage gone | Works on | Works on only from a copy of the binary |
   | A new release | Seldom changes them | Replaces the binary and restarts the service |
   | Removal | Two files, and udev reloaded | The service stopped first, so that it gives the pads back before its rule goes, as `preremove.sh` does |

   The binary has to be a copy that root owns. A system service mustn't run a file its user can rewrite, and a FUSE mount is by default closed to every user but the one who made it.

   **What it shares with the Flatpak.** Both lack the same two layers, and once on the host neither layer knows which channel put it there: the Flatpak's manifest already shares `/run/ctrlassist`, and its daemon was seen using a host's hiding service. So one command can serve both. Who runs it differs:
   - **The AppImage runs it itself,** through `sudo`.
   - **The Flatpak can't.** Running a command on the host takes a permission that lets an app out of its sandbox, already turned down for the udev rule ([packaging](../../packaging/README.md#flatpak)). Its user would download the AppImage, run the one command from it, and could delete it after: nothing installed points back at it. The Flatpak itself needs no change, only its guide.
   - Set aside: running the Flatpak's own copy from where Flatpak keeps it on the disk, since that is built against the runtime's C library and may not start on the host; and a separate installer on the releases page, one more thing to build and sign that holds what the AppImage holds.

   **What isn't known, all of it about the second layer:**
   - *Where the binary goes.* `/usr` is read-only on SteamOS and on Fedora's atomic systems. On the latter SELinux stops a system service from running a program in a home directory, and may elsewhere under `/var` without the right label.
   - *Whether it outlasts a SteamOS update.* Since 3.6 an update keeps only the files under `/etc` that a list names, and [a file in `/etc/atomic-update.conf.d`](https://blogs.igalia.com/berto/?p=954) adds to that list. Both layers would need it. Nobody here has tried it.
   - *A service older than the daemon.* A package upgrades both together. Here the daemon would meet a service from another release, whose release it reads and shows, and nothing says yet which pairs work.

   *Recommended:* **one command for both channels, in two pull requests.** This one brings the command with device access, which is what makes virtual pads work at all on a host without the rule, and points the Flatpak's guide at it. The next adds the hiding service to the same command, planned on its own around the three unknowns, with someone to try it on SteamOS. Doing both here would hold the AppImage up for the hardest part, on systems nobody here has.

   Either way the command is Rust and not a script, takes the files from the ones the packages ship, writes under `/etc`, refuses where a package has already installed them, and in a Flatpak says what to do instead.

## Left for later

Each becomes an entry in `docs/ideas/` when the plan retires.

- **Updates in place.** An AppImage can name where its next release is, for AppImageUpdate and Gear Lever to fetch; it takes a `.zsync` file for each asset. Until then a newer one is downloaded by hand.
- **A launcher entry.** Tools such as Gear Lever and AppImageLauncher make one from the desktop entry inside. Writing our own is more to leave in the home directory.
- **The hiding service put on the host by the same command,** if question 2 is answered as recommended: it takes over from [the Flatpak's idea](../ideas/flatpak-host-hiding-service.md), being the same work for both.

## Deviations

None yet.
