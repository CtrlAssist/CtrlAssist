# A Flatpak, from 0.4.0's and what the rewrite changes

## State

- **Status:** drafted, not approved. Research and a plan only: nothing is built, and nothing here was run in a Flatpak.
- **Next action:** the maintainer's answers to [Open questions](#open-questions).

## Goal

Ship the daemon, the tray, the settings window and the CLI as one Flatpak, for machines where a package can't be installed: SteamOS and Bazzite first (legacy issue #13).

0.4.0 had a Flatpak, and it is the starting point. The maintainer's expectation is that the rewrite's would lack only the hiding service. The research below finds that it lacks more than that, and says what.

Why now: the maintainer asked; and the one thing Flathub refused 0.4.0 for, being a tray and a command with no window, the rewrite has since put right.

## What was found

Read on 2026-12-09. Each finding says where it is from and whether it is **verified** (read in the named source) or **unverified** (reasoned, remembered, or read only in a search result). Nothing was tried in a sandbox.

### 0.4.0's Flatpak

From `git show v0.4.0:flatpak/`, the 0.4 checkout, and Flathub's tracker. All verified.

- **What it was.** One binary, `ctrlassist`, on `org.freedesktop.Platform` 25.08 with the `rust-stable` SDK extension, built offline from a committed `cargo-sources.json` with `cargo build --release --all-features`. Its app ID was `io.github.ruffsl.ctrlassist`.
- **What it asked for.** `--device=all`, `--filesystem=~/.local/share/Steam/config:rw`, `--talk-name=org.freedesktop.Notifications` and `--talk-name=org.kde.StatusNotifierWatcher`. No network, no display socket, no udev.
- **How it started.** The launcher entry ran `ctrlassist tray`, by hand. The tray ran the mux in its own process: there was no daemon, and nothing started at login. In a sandbox the tray gave up its well-known bus name (`ashpd::is_sandboxed`, then ksni's `disable_dbus_name(true)`). The CLI was `flatpak run io.github.ruffsl.ctrlassist <verb>`.
- **What it lacked.** Its README said hiding by permissions needed root and was "not possible via Flatpak sandbox", and to use Steam's blacklist there. It reached the blacklist of a Steam installed by a distribution only, not of Steam's own Flatpak. It said nothing of who grants `/dev/uinput`.
- **Where it was published.** As a bundle, `ctrlassist.flatpak`, on GitHub's releases. It was offered to Flathub ([flathub/flathub#7421](https://github.com/flathub/flathub/pull/7421), opened 2025-12-28) and closed unmerged on 2026-01-24: the reviewers held that a command and a tray applet aren't accepted. `https://flathub.org/api/v2/appstream/io.github.ruffsl.ctrlassist` answers 404. So no install anywhere follows a Flathub remote under the old ID.
- **Still open from then.** Issue #13: on a Steam Deck, 0.4.0's virtual pad was listed by `ctrlassist` and not seen by Steam. The cause was never found.

### Devices

- **`--device=all` binds the host's whole `/dev`; `--device=input` binds `/dev/input` and nothing else.** So `input` has no `/dev/uinput`, no `/dev/uhid` and no hidraw node, and `all` is needed. `input` is in Flatpak since 1.15.6 (2023-11-14; 1.16.0, the first stable release with it, is 2025-01-09), and does nothing on an older one. Verified: [`flatpak-run.c`](https://github.com/flatpak/flatpak/blob/main/common/flatpak-run.c) on `main` (`FLATPAK_CONTEXT_DEVICE_ALL`, `FLATPAK_CONTEXT_DEVICE_INPUT`), its [NEWS](https://github.com/flatpak/flatpak/blob/main/NEWS), and the [permissions page](https://docs.flatpak.org/en/latest/sandbox-permissions.html). Which distributions ship which release: unverified.
- **The host's permissions still decide who may open a node.** The sandbox shows the nodes as they are, and the process is the same user. So a Flatpak user needs the same grant a package installs (`packaging/udev/70-ctrlassist.rules`, `packaging/modules-load/ctrlassist.conf`), and a Flatpak can't install it. Verified for the binding (same source); that the ACL applies unchanged inside is unverified, though 0.4.0 worked so.
- **Steam's rules grant `/dev/uinput` to the seat user and not `/dev/uhid`.** Verified: [`60-steam-input.rules`](https://github.com/ValveSoftware/steam-devices/blob/master/60-steam-input.rules) (last changed 2026-06-25), which is also what `docs/ideas/uhid-behind-the-service.md` says. So on a machine with Steam's rules and nothing else, a Flatpak can make a uinput virtual pad and no virtual DualSense. Whether SteamOS and Bazzite carry further rules that grant uhid: unverified.
- **Sunshine's Flatpak installs its rule on the host with a script,** run by hand once: `flatpak-spawn --host pkexec` writes `/etc/udev/rules.d/60-sunshine.rules` and `/etc/modules-load.d/60-sunshine.conf`, loads uhid, and triggers udev. It needs `--talk-name=org.freedesktop.Flatpak`, which lets the app run any command outside the sandbox. Verified: [`additional-install.sh`](https://github.com/LizardByte/Sunshine/blob/master/packaging/linux/flatpak/scripts/additional-install.sh) and [its manifest on Flathub](https://github.com/flathub/dev.lizardbyte.app.Sunshine/blob/master/dev.lizardbyte.app.Sunshine.yml). Flathub's linter marks that permission as a warning (`finish-args-flatpak-spawn-access`).

### udev inside the sandbox

This is what the rewrite added over 0.4.0, and what matters most. The daemon's watch for pads is a libudev monitor; what it knows of a pad (`ID_INPUT_JOYSTICK`, `ID_SERIAL_SHORT`) is udev's record; and a virtual pad is handed out only once udev has announced it, with no time limit, after asking whether `/run/udev/control` is there (`crates/ctrlassist-device/src/announce.rs`, `hotplug.rs`). 0.4.0 waited on none of that.

- **Flatpak doesn't show `/run/udev`.** Nothing in `flatpak-run.c` binds it; of `/sys` it binds `/sys/block`, `/sys/bus`, `/sys/class`, `/sys/dev` and `/sys/devices`. Verified, same source. So as the daemon is today, in 0.4.0's sandbox: `udev_runs()` is false, **no virtual pad is made at all**, and the daemon runs without its watch for pads. That is the architecture's "where udev's daemon isn't running" state, reached on a machine where udev runs.
- **`--filesystem=/run/udev:ro` is allowed and has precedent.** Every subpath of `/run` but `/run/flatpak` and `/run/host` may be named ([permissions page](https://docs.flatpak.org/en/latest/sandbox-permissions.html)). Steam's and RetroArch's manifests on Flathub have it, beside `--device=all` and `--share=network`. Verified: [Steam](https://github.com/flathub/com.valvesoftware.Steam/blob/master/com.valvesoftware.Steam.yml), [RetroArch](https://github.com/flathub/org.libretro.RetroArch/blob/master/org.libretro.RetroArch.json).
- **udev's events reach only the host's network namespace, and Flatpak leaves it unless `--share=network` is set.** systemd's own monitor says so: "only AF_NETLINK sockets from the main network namespace will get hardware events". Flatpak passes `--unshare-net` to bubblewrap without that share. Verified: [`device-monitor.c`](https://github.com/systemd/systemd/blob/main/src/libsystemd/sd-device/device-monitor.c), `flatpak-run.c`. So the daemon, which opens no network socket, would need the network share for udev alone. The permissions page notes that the share also opens every abstract Unix socket on the host.
- **libudev trusts udev's events from inside a user namespace since 2022.** It used to drop any event whose sender wasn't uid 0, and in an unprivileged user namespace the host's root isn't mapped. systemd commit `c0aa23cf1e` (2022-09-08) trusts a sender from outside the namespace. Verified in the source; the release it first shipped in wasn't looked up (252, by its date). The library in use is the Flatpak runtime's, not the host's.
- **Whether events then arrive in a Flatpak: unverified.** By the three findings above they should, with `--device=all`, `--share=network` and `/run/udev` shown. Nothing found says anyone relies on it, and SDL doesn't: in a sandbox it turns its udev code off and watches `/dev/input` with inotify, classifying pads by their capabilities ([`SDL_sysjoystick.c`](https://github.com/libsdl-org/SDL/blob/main/src/joystick/linux/SDL_sysjoystick.c), "Container detected, disabling udev integration"; verified). The commit that did so gave user namespaces as its reason, which the 2022 change answers (read in a search result, not in the commit).
- **udev's record is read by another release's library.** The runtime's libudev reads `/run/udev/data` as the host's udev wrote it. Whether its format is kept between releases: unverified.
- **Without the network share a made pad would be waited for without end.** With `/run/udev` shown, the control socket is there, the daemon listens, and nothing comes. The manifest sets the share; a user who takes it away with `flatpak override` is in the state of `docs/concerns/udev-sockets-without-its-service.md`. No level was found that tells the daemon so from inside: the sandbox's `/proc/1` is its own.

### A daemon in a Flatpak

- **No systemd units.** A Flatpak exports desktop entries, icons, D-Bus service files and metainfo, each named by the app ID, and nothing else reaches the host ([conventions](https://docs.flatpak.org/en/latest/conventions.html); verified). So the user units, `Restart=on-failure`, and the real-time drop-in on `user@.service` are all lost.
- **The Background portal starts one command at login.** `RequestBackground` takes `autostart`, a `commandline` and `dbus-activatable`, and answers whether each was granted ([portal docs](https://flatpak.github.io/xdg-desktop-portal/docs/doc-org.freedesktop.portal.Background.html), version 2; verified). It is asked from inside the sandbox, so something has to run first. Where the entry is written, and whether anything runs it in SteamOS's Gaming Mode, which is no desktop session: unverified, and the second decides whether a Deck gets a daemon at all without a desktop.
- **The daemon, the tray and the window can be three commands of one app.** Every instance of one app ID shares its `$XDG_RUNTIME_DIR` since Flatpak 1.11.1 (2021-04-26; NEWS, and `flatpak_instance_ensure_per_app_xdg_runtime_dir` in `flatpak-run.c`; verified). So `$XDG_RUNTIME_DIR/ctrlassist/zenoh.sock` is one socket to all of them with no permission. That shared directory isn't the host's: on the host the socket is somewhere under Flatpak's own runtime directory.
- **The CLI is `flatpak run --command=ctrlassist io.github.ctrlassist.CtrlAssist <verb>`,** a new instance that finds the socket by the same sharing. Shell completions aren't exported. Unverified beyond the sharing.
- **A process the window starts dies with the window,** being in its sandbox; one started through the Flatpak portal's `Spawn` is a sandbox of its own, killed with its caller only if asked (`FLATPAK_SPAWN_FLAGS_WATCH_BUS`; [the portal's interface](https://github.com/flatpak/flatpak/blob/main/data/org.freedesktop.portal.Flatpak.xml), verified). The first half is unverified.
- **State and profiles** land under `~/.var/app/<app ID>/`: Flatpak sets `XDG_CONFIG_HOME` and, since 1.13, `XDG_STATE_HOME` (conventions page; verified).
- **Logs.** `flatpak-run.c` binds no journal socket, so `tracing-journald` finds none and the daemon logs to stderr, as `logging.rs` falls back. Verified in both sources; where an autostarted app's stderr goes is unverified.
- **Real-time scheduling is refused,** as on a stock machine: the limit comes from whatever starts the sandbox. `packaging/README.md` already names rtkit, through the portal, as the one way open in a Flatpak, with why it is no fit. Unverified in a sandbox.

### The tray, notifications and the window

- **The tray needs `--talk-name=org.kde.StatusNotifierWatcher`, and must not ask for a well-known name.** An app may own only its own ID and names under it. ksni 0.3.8 has `disable_dbus_name` for a sandbox (read in the crate's source; verified). 0.4.0 called it; the rewrite's tray doesn't (`desktop.rs`), so it would fail to register.
- **The tray's composed icons are at a path the host can't read.** It joins the theme's files into SVGs under `$XDG_RUNTIME_DIR/ctrlassist/tray-icons` and names that directory to the panel as its icon theme path (`desktop.rs`). In a sandbox that path is the app's shared runtime directory, not the host's. `--filesystem=xdg-run/ctrlassist:create` makes the two the same directory, which also lets a client on the host reach the daemon's socket. Verified by reading the code and the permissions page; untried.
- **The desktop's icon theme is only partly visible.** The host's themes are bound at `/run/host/share/icons` (`flatpak-run.c`; verified). The tray learns KDE's chosen theme from `kdeglobals` in `XDG_CONFIG_HOME`, which in a sandbox is the app's own and empty (`ctrlassist-icons`). Whether the lookup searches `/run/host/share/icons`: unverified.
- **Notifications** go through `notify-rust` to `org.freedesktop.Notifications`, so `--talk-name` for it, as 0.4.0 and Steam's manifest have. A notification portal exists, and Flathub's requirements make a portal mandatory "when a suitable XDG portal exists"; its linter has no rule against this name. Verified: [requirements](https://docs.flathub.org/docs/for-app-authors/requirements), [linter](https://docs.flathub.org/docs/for-app-authors/linter).
- **The window's bus name and desktop entry don't fit the app ID.** They are `io.github.ctrlassist.Gui` (`crates/ctrlassist-gui-app/src/lib.rs`, `packaging/freedesktop/`, `packaging/systemd/io.github.ctrlassist.Gui.service`, and the tray's `settings.rs`). A Flatpak's desktop entry must be named `<app ID>.desktop`, an exported service file by the app ID or a name under it, and only such names may be owned (conventions and permissions pages; verified). `io.github.ctrlassist.Gui` can't be the app ID either: Flathub's linter looks for the repository the ID names.
- **The window also uses** the settings portal for the accent color, which needs no permission, and `org.freedesktop.FileManager1` to show the profiles' directory, which needs a `--talk-name` or the OpenURI portal in its place. It links Wayland alone (`backend-winit-wayland`), so `--socket=wayland` and no X11.
- **No part uses logind or the system bus.** Only the hiding service asks about seats, on the host. Verified by grep over `crates/`.

### Hiding

- **A Flatpak cannot install the hiding service.** The service is a system unit, a socket under `/run/ctrlassist`, a user of its own and two udev rules; a Flatpak puts files under its own prefix and exports the four kinds above. Sunshine needing `pkexec` on the host for one rule shows the same. Verified. A Flatpak extension is mounted into the sandbox and installs nothing on the host either (unverified: not read tonight).
- **Without it the daemon grabs and uses Steam's blacklist,** as [the architecture](../architecture.md#without-the-hiding-service) describes. What games then see is its [hiding mechanisms table](../architecture.md#hiding-mechanisms): a grabbed pad is silent to evdev readers, still visible to Steam, and a PlayStation pad still read by Steam and SDL through hidraw; the blacklist takes a model from Steam at Steam's next start, twins and a virtual pad of the same model with it.
- **More goes with the service than hiding.** A pad's raw node comes only from the service, so a Flatpak has no motion or touchpad from a real DualSense or DualShock 4, no lights or trigger effects passed through to one, and no copy of a DualSense's own data. Verified in the architecture.
- **The blacklist's paths are wrong in a sandbox.** The daemon looks under `XDG_DATA_HOME` for a distribution's Steam (`crates/ctrlassist-daemon/src/lib.rs`), which a Flatpak sets to the app's own directory; the host's is in `HOST_XDG_DATA_HOME` (conventions page). The path for Steam's Flatpak is from the home directory and stands. Each needs a `--filesystem` permission; 0.4.0 had the first only.
- **A daemon in a Flatpak could use a hiding service installed on the host,** with `--filesystem=/run/ctrlassist`: descriptors pass over a Unix socket across the sandbox, and the service judges its client by user. Unverified, and it has consequences: the mount is made as the instance starts, so a service installed later is found only by a daemon started after; and the two would be of different releases.
- **What a user on an immutable system can do for the host side.** Bazzite layers a local rpm with `rpm-ostree install`, without updates (its docs, read in a search result: unverified), which is the whole native package and leaves the Flatpak no purpose there. On SteamOS, `/usr` is read-only and replaced by updates; whether a rule and units under `/etc` survive them wasn't found tonight. Bazzite 44 uses InputPlumber, which hides pads itself (`docs/ideas/inputplumber.md`; its being the default is from a news item, unverified).

### Flathub

- **The app ID** is `io.github.ctrlassist.CtrlAssist`, as `docs/ideas/flatpak.md` has it: the `io.github.` prefix, the organization in lowercase, four components. It is verified by logging in to Flathub as an admin of the organization. Verified: [requirements](https://docs.flathub.org/docs/for-app-authors/requirements), [verification](https://docs.flathub.org/docs/for-app-authors/verification).
- **A rename means nothing for existing installs,** the old ID never having been on Flathub. A 0.4.0 bundle stays as installed until removed; its data is under `~/.var/app/io.github.ruffsl.ctrlassist/` and is of a format the rewrite doesn't read anyway.
- **The 0.4.0 refusal no longer applies as made:** there is a window, and it is the default command. Two other clauses now do. "Applications that rely on host components or complicated post installation setups for core functionality will not be accepted", with exceptions case by case: a virtual pad needs a udev rule on the host wherever Steam's aren't installed. And static permissions "must be kept to an absolute minimum": `--device=all` and, for udev, `--share=network`. The linter has no rule against either, and many apps there have both. How a review would go: unverified.
- **Flathub needs** a metainfo file that validates, of a desktop application, with screenshots (not SVG, and mirrored by Flathub); a desktop entry; and an icon of the app's own, an SVG or a 256-pixel PNG named by the app ID. The rewrite ships no metainfo and its entry uses a theme's icon (`docs/ideas/appstream-metainfo-and-icon.md`). `docs/artwork/icon_48.svg` is what 0.4.0 installed. The guide's screenshots are made by `just docs-screenshots`.
- **Builds have no network,** so every crate is a source in the manifest. `flatpak-cargo-generator` reads `Cargo.lock` and writes them, a git dependency among them, which it turns into a `git` source (read in [its source](https://github.com/flatpak/flatpak-builder-tools/tree/master/cargo); not run). The lockfile has 773 packages and one git source, the evdev fork.
- **`--all-features` must go.** It turns on the window's `screenshots` feature, which brings Slint's Skia renderer: `skia-bindings` fetches a prebuilt library or builds one with clang. Verified in `Cargo.lock` and `crates/ctrlassist-gui-app/Cargo.toml`; that the build then needs nothing else from the network is unverified.
- **The compiler is the SDK extension's,** 1.98 on its 25.08 and 26.08 branches as read tonight ([rust-stable](https://github.com/flathub/org.freedesktop.Sdk.Extension.rust-stable)), above `rust-version` (1.95) and below the pin in `rust-toolchain.toml` (1.100.1), which only rustup reads. As with the Nix package, the build is by the consumer's compiler.
- **The runtime.** Steam's manifest is on `org.freedesktop.Platform` 26.08. The window draws itself and needs OpenGL, fontconfig, Wayland and libxkbcommon, which that runtime has (unverified: by its contents as remembered); the KDE runtime would add Qt, which nothing uses.

### What can be checked away from the maintainer's desk

| What | Where it can be shown |
|---|---|
| The manifest builds offline; the lint passes; the metainfo validates | A CI job with `flatpak-builder` and `flatpak-builder-lint` |
| udev's events and record reach a process in a sandbox made as Flatpak makes one | A NixOS VM check running the packaged daemon under bubblewrap with Flatpak's arguments, with and without `/run/udev` and the network share. No Flatpak runtime is needed, which a VM check couldn't fetch |
| The daemon starts in the real sandbox, makes a virtual pad, and the CLI in a second instance reads it | The CI job, on a runner with uinput and uhid loaded and opened |
| The tray registers and its icon is drawn | A Plasma session in a VM with the bundle installed, by hand or as `shots-tray.nix` does it, if a VM can be given the runtime |
| Steam and a game see the virtual pad; the blacklist; a grabbed pad; hotplug of a real pad, Bluetooth included | Real pads, on any machine with the bundle |
| Gaming Mode: whether the daemon starts, and whether Steam sees the virtual pad (issue #13) | A Steam Deck or a Bazzite machine only |
| InputPlumber beside it | Bazzite only |

## What changes from 0.4.0

| | |
|---|---|
| **Carried over as is** | The freedesktop runtime with the `rust-stable` extension; an offline build from generated cargo sources; `--device=all`; the talk names for the tray and notifications; Steam's blacklist as the hiding there is; the tray without a well-known bus name; a bundle on GitHub's releases; `docs/artwork/icon_48.svg` as the icon |
| **Improved by the rewrite** | A window, so a launcher entry that opens something and a case for Flathub; a daemon apart from the tray, so a tray crash drops no virtual pad; a grab beside the blacklist; the blacklist of Steam's own Flatpak; profiles kept by the daemon; an app ID in the organization |
| **Lost or changed** | The hiding service, and with it a real pad's motion, touchpad, lights and trigger effects; nothing starts at login until the portal is asked; no restart on failure; real-time scheduling refused; udev needed inside, by two more permissions, the network share among them; a virtual DualSense only where the host grants uhid, which no stock or Steam rule does; the CLI behind `flatpak run --command=`; no shell completions; the default command is the window, not the CLI |

**Whether the expectation held:** no. The hiding service is the largest loss, but not the only one, and the one that decides whether the Flatpak works at all is udev: as the daemon is today, in 0.4.0's sandbox it makes no virtual pad.

## Decisions

Only what the findings force or the maintainer has said.

- **0.4.0's Flatpak is the starting point:** its runtime family, its offline build, its bundle. The maintainer's.
- **No hiding service in the Flatpak.** The maintainer's, and a Flatpak can't install one. The daemon grabs and uses Steam's blacklist, as it already does without the service.
- **The app ID is `io.github.ctrlassist.CtrlAssist`.** The idea's, and what Flathub's rule gives the organization; nothing follows the old one.
- **`--device=all`.** `input` has neither uinput nor uhid.
- **The default command is the window,** and the metainfo is a desktop application's. Flathub refuses a command and a tray alone, and a launcher entry should open something.
- **The build names its packages and features;** no `--all-features`.
- **The tray gives up its well-known bus name in a sandbox,** as 0.4.0's did.
- **No new time limit anywhere.** Where udev's events can't arrive, the answer is a permission or a question, not a wait that gives up.

## Open questions

Each with a recommendation, to be answered in a few words.

1. **Where is it published first?** *Recommended: a bundle on GitHub's releases, as 0.4.0; Flathub once someone has run it on a Deck or Bazzite.* Flathub's host-components clause and its review of `--device=all` with the network share are unknowns, and nothing is checked on hardware yet.
2. **Does the window take the app ID's name in every channel?** *Recommended: yes, `io.github.ctrlassist.Gui` becomes `io.github.ctrlassist.CtrlAssist` in the packages and Nix too.* One name; the other way is a build-time switch for the Flatpak alone. It renames the installed desktop entry and service file.
3. **udev in the sandbox: two permissions, or a second way of watching?** *Recommended: the permissions (`--filesystem=/run/udev:ro`, `--share=network`), if step 1 shows events arrive; no second code path.* SDL's way, inotify and reading capabilities, would need its own answer to when a made pad's node may be handed out, which today is udev's announcement and nothing else. If step 1 fails, this comes back as a question of its own.
4. **What starts the daemon and the tray?** *Recommended: the window, in a sandbox and finding no daemon, offers "start at login"; it asks the Background portal for one autostart command that runs the tray beside the daemon in one sandbox, and starts the same now through the Flatpak portal.* The other way is a user unit written into `~/.config/systemd/user`, as Sunshine does, which restarts on failure and may be the only thing that runs in Gaming Mode, at the cost of a permission Flathub wants explained. Not restarted on failure, under the recommendation: accepted?
5. **Is that one command a new verb or a line of shell?** *Recommended: a line in the autostart entry, `sh -c 'ctrlassist service tray & exec ctrlassist service daemon'`, no code.* A verb that runs both is the tidier and can be tested; it is also a third way to run the daemon.
6. **How does a Flatpak user get the uinput and uhid rule?** *Recommended: the window says what the host doesn't grant, which its diagnostics already read, and the guide gives the rule to copy by hand; no script and no `org.freedesktop.Flatpak` permission.* Sunshine's script is the precedent for the other way, at the price of a permission that is a way out of the sandbox.
7. **A hiding service on the host for Flatpak users?** *Recommended: not in this plan; an idea of its own, and no `/run/ctrlassist` permission until it exists.* It is a second channel to build and keep: a hider-only install for a read-only system.
8. **Which runtime?** *Recommended: `org.freedesktop.Platform` 26.08.* 0.4.0's family, current, and nothing needs Qt.
9. **Is `cargo-sources.json` committed?** *Recommended: no; a `just` recipe generates it, and CI and a release run the recipe.* 0.4.0 committed it, and it went stale with every lockfile change. Flathub's own repository holds a copy for each release.
10. **Notifications by talk name or by the portal?** *Recommended: the talk name, as now; the portal if Flathub's review asks.* The portal is new code in the tray for one channel.
11. **Does the app's icon come from `docs/artwork/icon_48.svg`, for the Flatpak alone?** *Recommended: yes, and the packages keep the theme's icon.* Flathub requires an icon of the app's own; changing the packages' is `docs/ideas/appstream-metainfo-and-icon.md`'s to decide.
12. **Real-time scheduling in the Flatpak?** *Recommended: left refused, and said so, as on a stock machine.* rtkit's terms are why the packages don't use it.

## Steps

Commit-sized. Steps 2 to 9 assume the recommendations; an answer that differs changes the step, not the order.

1. **A check that udev reaches a sandbox.** A NixOS VM check, `sandbox`, runs the packaged daemon under bubblewrap with the arguments Flatpak gives it for `--device=all`, in three sandboxes: as 0.4.0's was; with `/run/udev` shown; with that and the host's network namespace. A fake pad is plugged in and a profile started in each. Verified by the check's assertions: in the third the pad is published and a virtual pad is made; in the first the daemon says udev isn't running; what the second does is recorded. **Stops for the maintainer** if the third fails: question 3 is then open again.
2. **The window by the app ID's name.** The constant, the desktop entry, the bus service file, the tray's activation, the Nix package's entry, the packages' file lists. Verified by the window's and the tray's tests, `just package-test`, and `just vm gui`.
3. **The daemon and the tray in a sandbox.** The tray gives up its well-known name where `/.flatpak-info` is; the daemon finds a distribution's Steam through `HOST_XDG_DATA_HOME`; the tray's theme lookup reads the host's themes. Verified by unit tests of each choice with the environment set, and step 7 for the whole.
4. **Metainfo, icon and a desktop entry for the Flatpak.** `packaging/flatpak/` holds `io.github.ctrlassist.CtrlAssist.metainfo.xml` with a release list and the guide's screenshots at a tag's URLs. Verified by `appstreamcli validate` in a `just` recipe, which the file checks run.
5. **The manifest, and its recipes.** `packaging/flatpak/io.github.ctrlassist.CtrlAssist.yml`: the build of `ctrlassist` and `ctrlassist-gui` by name, the permissions each with its reason beside it, the files installed. `just flatpak-sources`, `flatpak-build`, `flatpak-lint`, `flatpak-bundle`. Verified by the build and `flatpak-builder-lint` passing where `flatpak-builder` is; what the lint objects to is recorded under Deviations.
6. **Start at login, from the window.** The switch, the two portal calls, and what the window says when the portal refuses. Verified by the window's tests against a stand-in portal on the test bus, and by hand in step 7's bundle.
7. **CI builds and runs it.** A workflow that builds the bundle, lints it, installs it on the runner, starts the daemon in the sandbox with uinput and uhid opened, starts a profile on fake pads, and reads the virtual pad back from the host and from the CLI in a second instance. Verified by the job; it runs on changes under `packaging/flatpak/` and at a release, which attaches the bundle.
8. **The guide.** Installation gets a Flatpak section: the bundle, the rule the host needs, what is missing against a package, the CLI's long form. Verified by `just docs-links` and the book's checks.
9. **On hardware, by whoever has it.** A list in the plan, each line answered with what was seen: Desktop Mode and Gaming Mode on a Deck, Bazzite with InputPlumber on and off; whether the daemon starts, whether Steam sees a virtual pad (issue #13), the blacklist with Steam as SteamOS installs it and as a Flatpak, a grabbed DualSense in a game. Nothing here can be verified from the maintainer's desk.
10. **Flathub,** if question 1 says so and step 9 has answers: the submission, its review, and the ID's verification.
11. **Retire the plan.** The channel into `packaging/README.md`; the sandbox's limits into the architecture's "Without the hiding service"; what step 9 left open into `docs/concerns/`; `docs/ideas/flatpak.md` and, if step 4 covered it, `appstream-metainfo-and-icon.md` deleted with their index entries.

## Deviations

None yet.
