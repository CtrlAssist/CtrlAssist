# An AppImage

## State

- **Status:** the spike is run and [what it changes](#what-it-changes) decided, on 2026-12-23. Steps 2 to 6 are built: `just package-appimage` makes the file, `just package-test` tries it in containers, and opened, it brings up its daemon and tray through the session bus, which was seen in virtual machines on both buses and with a `noexec` runtime directory; and it starts its tray at the next login. `system install` and `system remove` give and take away device access. `just vm appimage` sees all but the login on both session buses, the rule applied by a real udev among it; a restart after `system install`, and SteamOS, are untried. The full test suite passed on steps 2 to 6 on 2026-12-23. Step 8, the guide's page and the docs, is written. Step 7 is written and was rehearsed at a desk, the release's staging script and `verify-assets` run on a build of x86_64 with a stand-in for GitHub's signatures; the workflows haven't run, and nothing has been built or run on arm64. Asked for in [#145](https://github.com/CtrlAssist/CtrlAssist/issues/145).
- **Next action:** step 9, by hand, with the file built here; and the packages job's verdict on step 7, the pull request being ready for review.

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
- **`mksquashfs` and a pinned runtime, joined by the recipe,** and not `appimagetool`. nixpkgs doesn't have `appimagetool`, and what it does here is that joining. The runtime is release `20251108`, fetched by its digest, one for each architecture. Its license is MIT, with LGPL libfuse and five more libraries linked in, so the image carries a notice for it and each one's license, as the Flatpak does for its icon. What is fetched is listed in [`sources.txt`](../../packaging/appimage/sources.txt), with digests.
- **`AppRun` picks the program:** the window with no arguments, else `ctrlassist` with the arguments given. It is a few lines of `sh`, shipped content and not tooling. `ctrlassist service daemon` and `service tray` need nothing more.
- **Never over an installed CtrlAssist.** The runtime directory comes first, so its files would shadow a package's. Where the bus can already start the daemon's name from a file the AppImage didn't write, it writes nothing and says which is used.
- **It knows itself by its place:** `APPIMAGE` is set and the running binary is under `APPDIR`. `APPIMAGE` alone isn't enough, since a terminal that is itself an AppImage hands it to all it starts.
- **Its daemon and tray run from a copy of the command in the runtime directory,** and not from the mount: `$XDG_RUNTIME_DIR/ctrlassist-appimage/bin/ctrlassist`, with the tray's catalogs under `share/locale` beside `bin`, where it looks for them. Whatever writes the units writes the copy, under a temporary name and then renamed, so a daemon running from the older one keeps it. The units keep systemd's default `KillMode`, and the window still runs from the mount. It holds 20 MB of memory until logout. [The spike](#what-the-spike-found) has the reasons: from the mount, the default crashes the daemon at each stop, and input waits longer when memory is short.
  - Where the runtime directory is `noexec` the copy can't run, and the units name the AppImage with `KillMode=process`.
  - Set aside: that for everyone. It is less code, but keeps the longer waits, and a restart fails once the file has moved. And `KillMode=mixed`, this plan's first choice, which leaves a dead mount at each stop.
- **It writes its units and bus files in the runtime directory, each time it is run.** The window, the tray and a command that acts write the packages' two user units and three bus service files under `$XDG_RUNTIME_DIR` with the paths of the copy and of the AppImage in them, then ask systemd and the bus to reload. From there on everything is as in a package: the bus starts the units, and they restart and log to the journal. Nothing of it outlasts the session, and a moved file is right again when next opened. The directories are documented for files made as a session runs, but no other AppImage was found using them, so the spike tries it first.
  - The fallback, if the spike finds it doesn't hold, is the same files in the home directory, as appimaged does, with a way to remove them.
  - Set aside: the same written only by an install command, as Sunshine does, where a file that is only opened shows a window with no daemon; and the window starting the two as its children, with no restart and a second way of starting beside the bus.
- **Not in the AppImage's own running:** the hiding service, which runs as a user of its own from a system unit; the real-time drop-in; shell completions. A hiding service the host has is found at its socket, as by any daemon.
- **Released as the packages are:** built in the same job for both architectures, under the same provenance and SBOM attestations, checked by `just verify-assets`. Unlike the Flatpak it needs no job of its own.
- **Experimental,** with a page beside the Flatpak's, until someone other than us has used it.
- **Its icon is Breeze's gamepad,** the one the Flatpak carries, so the two look alike. It needs the same LGPL notice and is fetched by the same pinned address and digest. The format wants a PNG too, `.DirIcon`, which is drawn from the SVG as the file is built.
- **It starts at login unless told not to,** so that a package, the Flatpak and the AppImage behave the same. The window's switch, on to begin with, writes one file, `~/.config/autostart/io.github.ctrlassist.CtrlAssist.desktop`, which runs the tray, which asks the bus for the daemon: what the Flatpak's portal writes.
  - `TryExec=` names the AppImage, and the autostart specification says an entry whose program isn't there must not be started. A deleted AppImage leaves a file that does nothing.
  - The entry is written again with the current path each time the window opens, so a newer download takes over from the older.
  - What it costs: opening the file once is enough to have it at each login, until the switch is turned off. The guide is to say so.
  - In portable mode the switch isn't offered.
  - Set aside: off to begin with, this plan's first recommendation, whose reason was a unit left pointing at a deleted file.

### What a command puts on the host

`sudo ./ctrlassist-….AppImage system install`, with `system remove` beside it: a `system` group in the command's own verbs, beside `service`. It is Rust and not a script, takes its files from the ones the packages ship, writes them under `/etc`, refuses where a package has already installed them, and in a Flatpak says what to do instead.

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

**One command for both channels, in two pull requests.** This one brings the command with device access, which is what makes virtual pads work at all on a host without the rule, and points the Flatpak's guide at it. The next adds the hiding service to the same command, planned on its own around the three unknowns, with someone to try it on SteamOS. Doing both here would hold the AppImage up for the hardest part, on systems nobody here has.

## What the spike found

The packaged 0.5.1 binaries and the pinned runtime, joined by hand, in a NixOS virtual machine with the usual ELF interpreter and libraries put where a distribution has them, once with dbus-broker and once with dbus-daemon. The programs are in [`spikes/appimage/`](../../spikes/appimage/default.nix). The maintainer's own session wasn't used, having a daemon in use.

**It runs.** The file is 18.7 MB. With `fusermount3` alone the command starts in 16 ms, and by extract-and-run in 28 ms. The window opened under a bare Wayland compositor and took its bus name. With no `fusermount` nothing starts: the runtime says why on the terminal, which someone who double-clicked won't see.

**The runtime directory works, on both buses.** With the daemon's unit and bus file there, the bus starts the unit, `status` answers at once, a verb that acts starts a stopped daemon, and one killed with `kill -9` is restarted. After a logout the files are gone. dbus-broker needs `ReloadConfig` first. dbus-daemon started the name without it, against its own manual, so it is called for both.

**How the daemon's unit is stopped matters more than expected.** With a profile running, over both machines:

| Runs from | `KillMode` | Stops | Ended cleanly | Mounts left behind |
|---|---|---|---|---|
| The mount | `control-group`, systemd's default | 14 | None: `SIGBUS` each time | 1 |
| The mount | `mixed` | 14 | All | 14 |
| The mount | `process` | 14 | All | None |
| A copy in the runtime directory | `control-group` | 6 | All | None |

The first is the crash the plan foresaw, the daemon's program unmounted under it. Its fix, `mixed`, kills the mount's process before it can unmount. With `process` that process sees the daemon go and unmounts by itself, and systemd logs that it "remains running after unit stopped". No virtual pad was left in any case, the kernel removing a dead process's.

**Read through FUSE, the input path has a longer tail when memory is short.** The bench through the daemon: 1000 events a second for five seconds, three runs of each, the ranges being over the runs. "Reclaimed" has the kernel push what it can of the daemon's memory out some four times a second, far harsher than a game.

| Runs from | Memory | p50 | p99.9 | Slowest |
|---|---|---|---|---|
| The mount | left alone | 110–133 µs | 0.7–0.9 ms | 1.1–1.5 ms |
| Disk | left alone | 101–121 µs | 0.7 ms | 1.0–1.2 ms |
| The copy | left alone | 108–132 µs | 0.7 ms | 0.9–1.4 ms |
| The mount | reclaimed | 105–140 µs | 2.3–4.7 ms | **7.0–9.7 ms** |
| Disk | reclaimed | 107–126 µs | 0.7–0.8 ms | 0.9–2.2 ms |
| The copy | reclaimed | 109–117 µs | 0.8–0.9 ms | 1.1–1.6 ms |

An earlier pair at 250 events a second, reclaimed once a second, gave the same: 9.0 and 9.4 ms from the mount, 1.3 and 0.9 ms from disk. The runtime directory is a tmpfs, whose pages have nowhere to go without swap; the machine had none, so the copy under swap or zram isn't measured.

**The file moved or replaced under a running daemon** does it no harm: it went on, and started a setup after its memory was reclaimed. A restart after a move fails with `Unable to locate executable`, and systemd tries again each time.

### The second round

What the first left out, in the same machine with dbus-broker, the daemon and the tray running from the copy as decided.

**The copy holds.** The bus starts both from it, and the tray reads a catalog put beside it: "Settings" came out in German. Stopped together with a profile running, both ended cleanly every time and left no mount.

**The AppImage can go.** With it moved, and then deleted, each was killed with `kill -9` and came back, was restarted by hand, and was stopped and started again by the bus; a profile then started. The copy replaced by a rename left both running on the old one until they were restarted, and then on the new one. After a logout the runtime directory was gone, the copy with it.

**A `noexec` runtime directory is told beforehand.** `access` with `X_OK` refuses the copy there and allows the AppImage, so whatever writes the units can ask before it writes them. Units that name the copy regardless fail with status 203. Those that name the AppImage with `KillMode=process` ran both, and stopped them cleanly with no mount left, three times of three.

**With swap, the copy still does better than the mount, and no longer as well as the disk.** All of the user's memory pushed out once a second, which is still far harsher than a game; three runs of each:

| Runs from | Compressed swap (zram): p50 | p99.9 | Slowest | Swap on a disk: events lost |
|---|---|---|---|---|
| The mount | 143–152 µs | 10–26 ms | **11–31 ms** | 16–32% |
| Disk | 123–145 µs | 1.0–1.2 ms | 1.5–3.1 ms | 0–4% |
| The copy | 180–201 µs | 1.1–2.1 ms | 1.8–3.2 ms | 6–11% |

With zram, pushed out some four times a second at most, the order was the same: 24–62 ms from the mount, 1.9–4.2 from disk, 2.0–2.9 from the copy. With swap on a disk the bench read back fewer events than it sent, so it gives no latency but for one run from disk, whose slowest was 97 ms. The bench's and the daemon's own data were swapped too, so not all of the loss is the program's place.

That last column is about more than the AppImage: under such pressure a package's daemon loses events too, nothing keeping its memory from being swapped. Locking what the input thread uses would help every channel. It isn't tried, and is no part of this plan: [an idea](../ideas/lock-the-input-threads-memory.md) has it.

**Seen on the way:** with no icon theme installed the tray took four to six seconds to come up, busy for much of it, from the copy and the mount alike, and 5 ms once the machine had Breeze's. It is the search for icons that aren't there, and a package's tray would do the same: [a concern](../concerns/tray-slow-with-no-icon-theme.md) has it.

**Still not tried:** any host but NixOS, SteamOS above all; a real pad; arm64; an icon in a real panel.

### What it changes

Decided by the maintainer on 2026-12-23:

1. **The daemon and the tray run from a copy in the runtime directory,** as [Decisions](#decisions) now has it, which ends the crash, the leftover mounts and the longer waits together.
2. **`KillMode=mixed` goes.**
3. **The guide says what no FUSE looks like,** a double-click that does nothing, with the package to install and `--appimage-extract-and-run`.

## Risks

- **The copy is memory, and memory can be swapped.** A page of it put out to swap is read back when next run, as the daemon's own data is. [Measured](#the-second-round): worse than a program on the disk where swap is a disk, and still better than the mount.
- **A stale path.** The daemon and the tray have the copy, but the window's bus file names the AppImage: with the file moved, the tray can't open the window until the AppImage is next opened. The error is the bus's, and Troubleshooting is to name it.
- **Two versions at once.** Opening a newer AppImage beside a running older daemon is the packages' upgrade case, which the check of releases already reports. The files written last win at the next start.

## Steps

1. **Spike:** an AppImage put together by hand from the packaged binaries. Does it run with `fusermount3` alone, and by extract-and-run? Do hand-written runtime units and bus files start the daemon on dbus-broker and on dbus-daemon? Does the daemon outlive the window's mount, and stop cleanly with `KillMode=mixed` and without? What is input latency with the page cache dropped, against the unpacked binary? Findings are written here, then **stop for review**.
2. **The recipe:** `just package-appimage`, `AppRun`, the notice and the icon, with `mksquashfs` in the dev shell. `just package-test` runs its command by extract-and-run in the same four containers, FUSE not being allowed there, and in openSUSE Tumbleweed.
3. **Starting the daemon and the tray:** finding that it is an AppImage, writing the files, and leaving an installed CtrlAssist alone. Unit tests over a temporary directory and a private bus; the AppImage's units checked to differ from the packages' only in path, and in `KillMode` where the copy can't run.
4. **Start at login:** the window's switch offered in an AppImage, with the autostart entry written in place of the portal's. Tests over a temporary directory, portable mode among them.
5. **`system install` and `system remove`,** for device access, with a keep-list entry for SteamOS. Tests over a temporary root; the reference and the completions regenerated.
6. **A VM check,** `just vm appimage`: the file run in a NixOS machine with FUSE and no CtrlAssist installed; device access put on by the command; the daemon started through the bus, a profile started on fake pads, the daemon killed and seen to restart, then stopped with its pads given back; device access removed.
7. **CI and release:** the `packages` job builds it, `build-packages.yml` stages and signs it, and `release.yml` and `verify-assets` list it.
8. **The guide and docs:** an AppImage page under Experimental, a line in Installation and Requirements, the supply-chain page, `packaging/README.md`, the architecture, and a concern listing what is untried.
9. **By hand, on real hardware:** the window opened from a file manager, a profile with real pads, a logout and login, on Plasma and on one machine that isn't NixOS. Then this plan is migrated and deleted.

## Left for later

Each becomes an entry in `docs/ideas/` when the plan retires.

- **Updates in place.** An AppImage can name where its next release is, for AppImageUpdate and Gear Lever to fetch; it takes a `.zsync` file for each asset. Until then a newer one is downloaded by hand.
- **A launcher entry.** Tools such as Gear Lever and AppImageLauncher make one from the desktop entry inside. Writing our own is more to leave in the home directory.
- **The hiding service put on the host by `system install`,** the next pull request: it takes over from [the Flatpak's idea](../ideas/flatpak-host-hiding-service.md), being the same work for both.

## Deviations

- **The desktop entry inside leaves out `TryExec` and `DBusActivatable`** (step 2). An entry a tool such as Gear Lever makes from it would otherwise be hidden, with no `ctrlassist-gui` on the path, or be started through a service file that isn't there.
- **The units and bus files never name the AppImage itself** (step 3), but a link to it beside the copy, `ctrlassist-appimage/AppImage`. A file's name can hold spaces, `%` and quotes, which systemd and the bus each read their own way; and a moved file changes the link alone, with nothing to reload.
- **The terminal interface writes the files too** (step 3), as the window, the tray and a command that acts do. `status` and the other verbs that only read write nothing.
- **A newer AppImage leaves a running daemon alone** (step 3), the maintainer's choice on 2026-12-23: it is used from the next start, as with a package.
- **Portable mode covers the window alone** (step 3). The bus starts the daemon and the tray in the session's own environment, so their profiles and settings are in the user's home directory wherever `.home` or `.config` points the window. The guide is to say so.
- **On NixOS with dbus-daemon the tray can't open the window** (step 3) unless the bus's `PATH` has `/run/wrappers/bin`, where NixOS keeps `fusermount`. dbus-broker, its default, starts it with the user manager's `PATH`, and does. Elsewhere `fusermount` is in `/usr/bin`.
- **The autostart entry doesn't run the tray, but has the session bus start it** (step 4), by a hidden option, `ctrlassist service tray --by-bus`: a tray run by the entry itself would run from the mount. Where the bus can't start it, that process is the tray.
- **The entry runs the AppImage through `/usr/bin/env`** (step 4). systemd's autostart generator and GLib both look for the program before they make one `%` of the `%%` the format asks for, and so refuse an AppImage with a `%` in its name. One with a `$` in its name still isn't started at login where systemd reads the entry: its generator writes the `$` in a form its own units don't read back.
- **The switch is offered only where the AppImage's own tray is the one the bus starts** (step 4), so not beside an installed CtrlAssist or Flatpak; and an autostart entry of the same name that the AppImage didn't write, as a Flatpak's is, is left alone and said in a toast.
- **A daemon stopped before it has its bus name leaves the bus waiting on that start** (step 4), and whoever asks for one next waits with it: 25 s or more in the virtual machine, and longer with dbus-daemon than with dbus-broker. It takes a stop within about half a second of the start, and a package's units would do the same, so nothing is changed for it.
- **A Flatpak's `system install` sends its user to the guide's steps by hand** (step 5), the maintainer's choice on 2026-12-23, and not to an AppImage to download for the one command, as [above](#what-a-command-puts-on-the-host). The command serves a Flatpak all the same, for whoever has the AppImage.
- **A failure for want of access names the command** (step 5), the maintainer's choice on the same day: from an AppImage's daemon, where neither a package nor the command has put the rule there, the reason a profile didn't start goes on to say to run `sudo`, the AppImage's own path and `system install`. The reason is the daemon's, so the window, the tray and the command line show it alike and no catalog changes.
- **SteamOS's keep list is written where its directory is there** (step 5), not by the system's name, as [Determinate's Nix installer](https://github.com/DeterminateSystems/nix-installer/blob/v0.34.0/src/planner/steam_deck.rs) does. It has no line saying who wrote it, nothing found saying whether the list takes comments.
- **A file put there by hand from the guide counts as the command's own** (step 5), to be replaced or removed; any other file of the same name is left alone, and the command stops before it writes anything.
- **The files under `/etc` have names of their own** (step 5), `70-ctrlassist-local.rules` and `ctrlassist-local.conf`, where [the design](#what-a-command-puts-on-the-host) has the packages' names; the maintainer's choice on 2026-12-23, and the Flatpak guide's steps by hand follow it. Of files with one name udev and systemd read only the one in `/etc`, so a copy left from the AppImage would have hidden a newer rule that a package brings.
  - Tried: with one name, udev read the rule once and `modules-load.d` lost the modules only the package's list had; with two, both were read. The command's rule sorts just before the package's, which so has the last word.
  - Set aside: writing where the packages do, `/usr/lib`, which is read-only on SteamOS and Fedora's atomic systems, and where pacman refuses to install over a file it doesn't own (dpkg and rpm replace it without a word); a notice from the packages' install script; and that script deleting the copy. Sunshine's AppImage writes its packages' names under `/etc`, and so has the clash.
  - What it costs: a copy goes on granting what it grants, should a later rule grant less, until `system remove`. The guide is to say so.
  - `system remove` also takes away unedited files under the packages' names, as the guide has had them put there by hand.
- **`just vm appimage` tries the file `just package-appimage` made** (step 6), and not one built by Nix, whose binaries aren't the released ones. A flake can't see the file, so the recipe names it in the environment and the check is there only then: `nix flake check` doesn't run it.
- **The AppImage is under the SBOMs of the two binaries it carries** (step 7), and not the hiding service's, which it is without. `verify-assets` unpacks it and compares both with the packages'.
- **CI runs the AppImage it builds,** `just appimage-try` (step 7), as far as its release and a `status`: on arm64 nothing else does.
- **By hand it is to be tried on Fedora atomic or Bazzite, and on an ordinary distribution** (step 9), the maintainer's choice on 2026-12-23. SteamOS stays untried, and the guide is to say so.
- **`just package-test` runs its containers side by side** (step 2), there being five now, and names this release's packages, where it took any version's left in the directory.
