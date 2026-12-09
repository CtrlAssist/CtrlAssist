# A Flatpak, from 0.4.0's and what the rewrite changes

## State

- **Status:** revised after three reviews (design, correctness, maintainability). The udev probe (step 2) was run on 2026-12-09 and its result is under [What the probe saw](#what-the-probe-saw): udev's events and record reach a libudev monitor in the real runtime with `--share=network` and `--filesystem=/run/udev:ro`, and with neither alone. Nothing of CtrlAssist has been built as a Flatpak yet.
- **Next action:** the smallest slice to a locally built bundle, by the maintainer's answers of 2026-12-09.
- **Tester:** the maintainer, on NixOS with Flatpak, as for 0.4.0's. Nobody with a Deck or Bazzite is named: what only that hardware can answer (step 1) stays open and doesn't block the bundle.

## After the review

What this revision changed, and which review raised it.

- **0.4.0's Flatpak worked, and the plan now says so** (the maintainer, 2026-12-09; the correctness review's reading of the code agrees). The draft's "no virtual pad is made at all" was about the rewrite's daemon in 0.4.0's sandbox, and read as if it were about 0.4.0.
- **Facts corrected** (correctness, W1 to W10): logs reach the journal; `--all-features` brings no Skia; `HOST_XDG_DATA_HOME` is set only where the host sets `XDG_DATA_HOME`; the host's icon themes are already searched and it is the chosen theme's name that is missing; exported names and owned names are wider than the draft said; the release that libudev's change first shipped in; where the Background portal writes its entry and what it does to an instance without a window; a third Flathub clause; the kernel driver a virtual DualSense needs; what the daemon does in each sandbox, more exactly.
- **One fact added in revising, raised by no review:** Flathub's requirements forbid AI-generated or AI-assisted content in a manifest. It is under [Flathub](#flathub) and is question 15.
- **Hardware first** (design 1). The three things that decide whether the audience gets anything need no Flatpak to answer, so they are step 1, not step 9.
- **What a player gets, per platform** (design 2), under Goal, and "is it worth shipping" as question 1.
- **A probe in the real runtime ahead of the bubblewrap VM check** (design 3, maintainability 9, correctness S2 and S3). Whether the VM check is kept at all is question 4: the reviews disagree.
- **`/.flatpak-info` as the level that ends the endless wait** (design 4, maintainability 7), with every other wait the reviews flagged given its event.
- **Rules that hold everywhere over "if sandboxed" branches** (maintainability 6).
- **The rename's full list,** 0.5.0 having shipped the old name, and no alias (maintainability 5; its timing is question 5, where design 8 differs).
- **CI as a job in the existing workflow, tools from the dev shell or a declared exception, the license bundle, and owners for the recurring costs** (maintainability 1, 2, 4, 8; correctness S4 to S6).
- **The plan ends where it can retire** (design 6, maintainability 11): at a bundle CI builds and runs and a guide that documents it. The hardware list and Flathub move out at retirement.
- **Start at login moved after the hardware answer,** the shell line removed as unworkable (correctness S1), a hand-copied user unit and D-Bus activation added as options (design 5, maintainability 3).
- **Decisions cut to what is forced or said** (design 8); the rest are questions, 12 before and 21 now. The draft's first question, where it is published first, is gone: the plan ends at the bundle, and Flathub is an idea at retirement.

One name per thing, as chosen here (maintainability 12): **app ID** (not "application id"); **desktop entry** (not "launcher entry"); **the Flatpak** for the channel and the app as packaged, **bundle** only for the one `.flatpak` file on a release; **start at login** (the portal's own option keeps its name, `autostart`); **the network share** for `--share=network`; **virtual pad** throughout, not "made pad"; **the tester** for whoever has a Deck or Bazzite.

Review points not taken:

| Point | Why not |
|---|---|
| Bound the VM check's second sandbox in the test driver and expect the hang (correctness S2, design 3) | The standing rule: no new bound. The `/.flatpak-info` refusal makes that arm answer at once; S2's other conditions are kept in question 4. |
| "Dropping `--all-features` is correct: `screenshots` gates the Skia path" (maintainability, checked and found sound) | Contradicted by `cargo tree` (correctness W2). The decision stands on other grounds. |
| "Journald is unreachable", so every bug report arrives without logs (maintainability 11) | Its premise was the draft's error (correctness W1). What survives is in step 8: the guide's `journalctl --user -u` advice doesn't apply as written. |
| Icon lookup to always include `/run/host/share/icons` (maintainability 6) | It already does, through `XDG_DATA_DIRS` (correctness W4). No code. |
| A locally built bundle as the first answer on udev (maintainability 9) | The Sdk probe (design 3) answers the same in the same runtime with no CtrlAssist build. |
| A Flatpak-only panel in the window for what the host doesn't grant (the draft's question 6; design 7 in part) | Maintainability 6: the existing refusal reason and diagnostics cover it, once the daemon stops offering an identity it can't make (step 3). |

## Goal

Ship the daemon, the tray, the settings window and the CLI as one Flatpak, for machines where a package can't be installed: SteamOS and Bazzite first (legacy issue #13).

0.4.0 had a Flatpak that worked, with Steam's blacklist as its hiding, and it is the starting point. The maintainer's expectation is that the rewrite's would lack only the hiding service. It lacks more than that: see [What changes from 0.4.0](#what-changes-from-040).

Why now: the maintainer asked; and the one thing Flathub refused 0.4.0 for, being a tray and a command with no window, the rewrite has since put right.

The plan ends at a bundle that CI builds and runs in the real sandbox and that the guide documents. Flathub, and what is seen on hardware after that, are not in it.

### What a player gets

Reasoned from [the architecture's hiding mechanisms table](../architecture.md#hiding-mechanisms) and the findings below; none of it was seen on hardware. Step 1 replaces this table with what is seen.

| Where | Virtual pad | Real pads, to Steam and games | Started by |
|---|---|---|---|
| A package, for comparison | Any identity | Hidden by the hiding service; a DualSense's motion, touchpad, lights and trigger effects passed through | User units, restarted on failure |
| Steam Deck, Desktop Mode | Generic or Xbox, if Steam's rules are what grants `/dev/uinput` there. No DualSense without a rule and a module added by hand, and then one with no motion | Grabbed only. An Xbox pad stays listed and silent. A PlayStation pad is still read through hidraw: double input beside the virtual pad. The blacklist takes a model from Steam at Steam's next start | By hand, or by question 9's answer |
| Steam Deck, Gaming Mode | The same; whether Steam sees it is issue #13 | The same, and Steam runs for the whole session, so the blacklist takes effect at the next session at the earliest | Unknown. A user unit probably; a desktop's autostart entry probably not (both recalled) |
| Bazzite | The same | InputPlumber hides and remakes pads itself; what the daemon sees beside it is unknown. Layering the rpm gives the whole package instead | As a Deck |

So it is a second-tier bundle, about 0.4.0's plus a window and a daemon apart from the tray, not parity with a package. Whether that is worth shipping is question 1.

## What was found

Read on 2026-12-09. Each finding is **verified** (read in the named source), **recalled** (a reviewer's memory, not re-read), **unverified** (reasoned), or **run** (seen in a sandbox, with the date and the machine). Only what is marked run was tried in a sandbox. Upstream was read at: flatpak `main` 7f83d9ed (2026-12-03), systemd `main` 6c73e3a7 (2026-12-08), xdg-desktop-portal `main` 68809391ea (2026-12-03), Flathub's Steam manifest `master` 6e7846ff (2026-09-26), and Flathub's and Flatpak's documentation at their heads that day.

### 0.4.0's Flatpak

From `git show v0.4.0:flatpak/`, 0.4.0's source, and Flathub's tracker. Verified but for the first line, which is the maintainer's.

- **It worked,** "but needed the steam hide workaround" (the maintainer, 2026-12-09). Its mux read `/dev/input` and made a virtual pad through `/dev/uinput`, both of which `--device=all` shows, and asked udev nothing: the only udev code in 0.4.0 is an enumerator in its hiding by permissions (`v0.4.0:src/utils/hide.rs`), which a Flatpak couldn't use anyway. Nowhere did it wait for udev to announce a pad.
- **What it was.** One binary, `ctrlassist`, on `org.freedesktop.Platform` 25.08 with the `rust-stable` SDK extension, built offline from a committed `cargo-sources.json` with `cargo build --release --all-features`. Its app ID was `io.github.ruffsl.ctrlassist`. It had a desktop entry and a metainfo file of its own.
- **What it asked for.** `--device=all`, `--filesystem=~/.local/share/Steam/config:rw`, `--talk-name=org.freedesktop.Notifications` and `--talk-name=org.kde.StatusNotifierWatcher`. No network, no display socket, no `/run/udev`.
- **How it started.** The desktop entry ran `ctrlassist tray`, by hand. The tray ran the mux in its own process: there was no daemon, and nothing started at login. In a sandbox the tray gave up its well-known bus name (`ashpd::is_sandboxed`, then ksni's `disable_dbus_name(true)`).
- **The workaround.** Its README said hiding by permissions needed root and was "not possible via Flatpak sandbox", and to use Steam's blacklist there. It reached the blacklist of a Steam installed by a distribution only, not of Steam's own Flatpak.
- **Where it was published.** As a bundle on GitHub's releases. It was offered to Flathub ([flathub/flathub#7421](https://github.com/flathub/flathub/pull/7421), opened 2025-12-28) and closed unmerged on 2026-01-24, a reviewer holding that a tray applet isn't suitable. `https://flathub.org/api/v2/appstream/io.github.ruffsl.ctrlassist` answers 404. So no install follows a Flathub remote under the old ID.
- **One report against it.** Issue #13: on a Steam Deck, 0.4.0's virtual pad was listed by `ctrlassist` and not seen by Steam. That is the reporter's result; its cause was never found, and it doesn't say 0.4.0's Flatpak didn't work elsewhere.

### What the rewrite's daemon asks of udev

This is what changed. The rewrite's daemon watches for pads with a libudev monitor; what it knows of a pad (`ID_INPUT_JOYSTICK`, `ID_SERIAL_SHORT`) is udev's record; and it hands out a virtual pad only once udev has announced it, with no time limit, after asking whether `/run/udev/control` is there (`crates/ctrlassist-device/src/announce.rs:31`, `:95-101`, `:370`, `:471-483`; `hotplug.rs:142-154`, `:274-279`). Verified. What it would do in each sandbox, by the code; the probe below saw the same of a bare libudev monitor, and the daemon itself is untried:

| Sandbox | Pads listed | A setup's start |
|---|---|---|
| 0.4.0's permissions | None, those already connected included: the monitor can't be made (`hotplug.rs:274`), and the daemon warns that "no pad will be seen and no setup can start" | Refused: udev isn't running. The window is still told each identity can be made wherever `/dev/uinput` opens (`reactor.rs`, `publish_identities`), so it offers what can't be |
| With `/run/udev` shown, no network share | Those connected at start (enumeration needs no netlink); hotplug is silent | The uinput device is created, then waited for without end, leaving an orphan visible on the host |
| With the network share, no `/run/udev` | None at start: the daemon asks for `/run/udev/control` first, and an enumeration there reads no record. The probe heard hotplug events with their properties all the same | Refused: udev isn't running |
| With `/run/udev` and the network share | Listed at start and on hotplug, by the probe | Expected to work: a virtual pad's announcement is such an event |

- **Flatpak doesn't show `/run/udev`.** Of `/sys` it binds `/sys/block`, `/sys/bus`, `/sys/class`, `/sys/dev` and `/sys/devices`, read-only (`flatpak-run.c:2345-2352`, `:2452-2457`). Verified.
- **`--filesystem=/run/udev:ro` is allowed and has precedent.** Every subpath of `/run` but `/run/flatpak` and `/run/host` may be named (`sandbox-permissions.rst:240-241`). Steam's and RetroArch's manifests on Flathub have it, beside `--device=all` and `--share=network`. Verified. That RetroArch's udev joypad driver hot-plugs through a libudev monitor, and so relies on events arriving, is recalled by the design review, not re-read.
- **udev's events reach only the host's network namespace, and Flatpak leaves it without the network share.** `device-monitor.c:190-198`; `flatpak-run.c:406-410` passes `--unshare-net`. Verified. So the daemon, which opens no network socket and has zenoh's scouting off (`bootstrap.rs`), needs the share for udev alone. The share also opens every abstract Unix socket on the host (`sandbox-permissions.rst:578-582`).
- **libudev trusts udev's events from inside a user namespace since systemd 252.** Commit c0aa23cf1ed4 (2022-09-08); current code at `device-monitor.c:482-507`. Verified. The library in use is the Flatpak runtime's; freedesktop-sdk ships `libudev.so` on 25.08 and 26.08, and 26.08's is systemd 261's (run, below).
- **Flatpak's seccomp filter allows `AF_NETLINK`** (`flatpak-run.c:2115`). Verified.
- **SDL doesn't rely on it.** In a container it turns its udev code off and watches `/dev/input` with inotify (`SDL_sysjoystick.c:1000-1003`). Its commit 8e2746cfb6 (2020-11-23) gave user namespaces as the reason, which the 2022 change answers. Verified.
- **`/.flatpak-info` tells an instance its own permissions.** Flatpak writes the final context into it, the user's overrides and `flatpak run`'s own flags merged in (`flatpak-run.c:3377-3390`, saved at `:1669`, bound read-only at `:1705-1707`), with `shared`, `devices` and `filesystems` under `[Context]`, a key being left out when empty (`flatpak-context.c:3105-3225`). Verified in the source by this revision, and read in a running sandbox by the probe. The draft said no level tells the daemon the network share is gone; this is one.

### What the probe saw

Run on 2026-12-09 on the maintainer's desk: NixOS, kernel 7.3.6, systemd and udev 262.2 on the host, Flatpak 1.18.4, in `org.freedesktop.Platform//26.08` (freedesktop-sdk-26.08.6), whose libudev is systemd 261's (`libudev.so.1.7.14`; the Sdk's `pkg-config --modversion libudev` says 261). A libudev monitor of about sixty lines of C was compiled in `org.freedesktop.Sdk//26.08` and run with `flatpak run --command=`, listening on both of libudev's netlink groups for the `input` subsystem; for each set of permissions a uinput pad was made on the host with the test fixture and removed, the host's own `udevadm monitor` showing udev's `add` and `remove` for it each time. The probe's source wasn't kept.

| Permissions | `/run/udev/control` | Enumeration of `input` | The pad made on the host |
|---|---|---|---|
| `--device=all --share=network --filesystem=/run/udev:ro` | There | 84 devices, all with udev's record; the 3 pads then connected carried `ID_INPUT_JOYSTICK=1` | `add` and `remove` heard from udev, with `ID_INPUT_JOYSTICK=1`; the kernel's own events heard too |
| `--device=all --filesystem=/run/udev:ro`, no network share | There | The same 84, records read | Nothing heard, from udev or the kernel; `enable_receiving` reports no error |
| `--device=all --share=network`, no `/run/udev` | Missing | 84 devices listed from `/sys`, none with a record: no `ID_INPUT_JOYSTICK` anywhere | Heard as in the first row, `ID_INPUT_JOYSTICK=1` included: the properties travel in the event itself |
| 0.4.0's: `--device=all --filesystem=~/.local/share/Steam/config:rw` and its two talk names | Missing | As the third row | Nothing heard |

- **Both permissions are needed, and with both it works.** Events need the network share and nothing else. The record of a pad already connected needs `/run/udev`, and so does the daemon's question whether udev runs. Run.
- **A runtime's libudev reads another release's udev:** 261 inside read 262's messages and its `/run/udev/data`. One pair of releases, one host. Run.
- **`/.flatpak-info`'s `[Context]` holds what the source says.** In the four runs: `shared=network;` or no `shared` key at all; `devices=all;`; `filesystems=/run/udev:ro;`, `filesystems=~/.local/share/Steam/config;` (a `:rw` suffix isn't written), or no key. Each value ends in a semicolon. Run. A bare runtime run this way has `[Runtime]` where an app has `[Application]`. Not yet seen: the file after a `flatpak override` takes the share away, which the bundle's own trial shows.
- **The journal's sockets are bound in every run:** `/run/systemd/journal/socket` and `stdout` are there under each of the four sets. Run.

### Devices

- **`--device=all` binds the host's whole `/dev`; `--device=input` binds `/dev/input` and nothing else** (`flatpak-run.c:412-416`, `:552-558`, whose own message is "raw and virtual input currently require --device=all"). `input` is in Flatpak since 1.15.6 (2023-11-14). Verified. No portal for making a gamepad or for hidraw is known (recalled, design review), which Flathub's rule on portals asks.
- **The host's permissions still decide who may open a node.** The process is the same user, so the host's ACL applies unchanged (reasoned; 0.4.0 worked so). A Flatpak user needs the grant a package installs (`packaging/udev/70-ctrlassist.rules`, `packaging/modules-load/ctrlassist.conf`), and a Flatpak can't install it.
- **Steam's rules grant `/dev/uinput` to the seat user and not `/dev/uhid`,** and load no module ([`60-steam-input.rules`](https://github.com/ValveSoftware/steam-devices/blob/master/60-steam-input.rules), last changed 2026-06-25). Verified. That SteamOS and Bazzite both carry them, and nothing wider: unverified, and step 1's to see.
- **A virtual DualSense needs two things of the host:** `/dev/uhid` opened, and the kernel's PlayStation driver loaded, without which the daemon refuses (`dualsense.rs:1253-1258`). So the `hid-playstation` line of `packaging/modules-load/ctrlassist.conf` as well as the rule. Verified.
- **Sunshine's Flatpak installs its rule on the host with a script,** run by hand once through `flatpak-spawn --host pkexec`. It needs `--talk-name=org.freedesktop.Flatpak`, which lets the app run any command outside the sandbox and which Flathub's linter marks as a warning (`finish-args-flatpak-spawn-access`). Verified.

### A daemon in a Flatpak

- **No systemd units.** A Flatpak exports desktop entries, icons, D-Bus service files, metainfo and search providers, named `<app ID>`, `<app ID>.<name>` or `<app ID>-<name>` (`conventions.rst`). Verified. So the user units, `Restart=on-failure`, and the real-time drop-in are all lost.
- **The Background portal starts one command at login.** `RequestBackground` takes `autostart`, a `commandline` and `dbus-activatable` (version 2). The portal itself writes `~/.config/autostart/<desktop file id>` (`background.c:803-804`), and writes the command unquoted (`xdp-app-info-flatpak.c:341-344`), so a command holding a shell line doesn't survive: `sh -c '… & exec …'` becomes `sh -c ctrlassist` with the rest as arguments. Verified. Gamescope's session running neither the portal's backend nor autostart entries is recalled, not read.
- **The portal watches for instances with no window.** "If the permission is NO, we kill it; if the permission is YES or ASK, we notify the user" (`background.c:38-41`). The daemon and the tray are such instances. Verified.
- **The daemon, the tray and the window can be three commands of one app.** Every instance of one app ID shares its `$XDG_RUNTIME_DIR` since Flatpak 1.11.1 (2021-04-26), at `$XDG_RUNTIME_DIR/.flatpak/<app ID>/xdg-run` on the host (`flatpak-run.c:3789-3804`, `flatpak-instance.c:742`). Verified. So `ctrlassist/zenoh.sock` is one socket to all of them with no permission.
- **The CLI is `flatpak run --command=ctrlassist io.github.ctrlassist.CtrlAssist <verb>`,** a new instance that finds the socket by the same sharing. Shell completions aren't exported. Unverified beyond the sharing.
- **A process the window starts dies with the window** (unverified); one started through the Flatpak portal's `Spawn` is a sandbox of its own, killed with its caller only under `FLATPAK_SPAWN_FLAGS_WATCH_BUS` (verified).
- **State and profiles** land under `~/.var/app/<app ID>/`: Flatpak sets `XDG_CONFIG_HOME` and, since 1.13.1, `XDG_STATE_HOME`. Verified.
- **Logs reach the host's journal.** Flatpak binds the journal's sockets for every run (`flatpak-run-sockets.c:56-73`, called unconditionally at `:234`), so `tracing-journald` should connect and a daemon without a terminal logs there alone (`logging.rs:58-59`); the fallback to stderr applies only where the host has no journald. Read in the source; the sockets were seen bound by the probe, and the daemon logging through them is untried. The entries carry no `ctrlassist-daemon` unit, so the guide's `journalctl --user -u` line doesn't find them.
- **Real-time scheduling is refused,** as on a stock machine. `packaging/README.md` names rtkit, through the portal, as the one way open in a Flatpak, with why it is no fit. Unverified in a sandbox.

### The tray, notifications and the window

- **The tray must not ask for a well-known name it may not own.** By default an app owns its own ID and names under it (`--own=<app ID>.*`; a manifest can add `--own-name=`, as Steam's does). ksni asks for `org.kde.StatusNotifierItem-<pid>-<id>` unless `disable_dbus_name` is set. 0.4.0 set it; the rewrite's tray doesn't (`desktop.rs:121`), so it would warn and idle with no icon. Verified.
- **The tray's composed icons are at a path the host can't read.** It writes SVGs under `$XDG_RUNTIME_DIR/ctrlassist/tray-icons` and names that directory to the panel (`desktop.rs:116-117`). `--filesystem=xdg-run/ctrlassist:create` makes the app's directory and the host's the same one. That also puts the daemon's socket at the host's path, so a client on the host reaches it, and a package's daemon and the Flatpak's on one machine contend for one socket. Untried.
- **The host's icon themes are searched; the chosen theme's name is what is missing.** The runtime's `XDG_DATA_DIRS` ends in `/run/host/user-share:/run/host/share`, which `freedesktop-icons` searches. Verified. The name comes from `kdeglobals` in `XDG_CONFIG_HOME`, which in a sandbox is the app's own and empty (`ctrlassist-icons`, `lib.rs:171-180`). `--filesystem=xdg-config/kdeglobals:ro` is a likely route: untried.
- **Notifications** go through `notify-rust` to `org.freedesktop.Notifications`, so a `--talk-name`, as 0.4.0 and Steam's manifest have. A notification portal exists, and Flathub makes a portal mandatory "when a suitable XDG portal exists"; its linter has no rule against this name. Verified.
- **The window's names don't fit the app ID.** They are `io.github.ctrlassist.Gui`, and a Flatpak's exported desktop entry and service file must carry the app ID. Verified. `io.github.ctrlassist.Gui` can't be the app ID either: Flathub's linter looks for the repository the ID names.
- **The window also uses** the settings portal, which needs no permission, and `org.freedesktop.FileManager1`, which needs a `--talk-name` or the OpenURI portal in its place. It links Wayland alone, so `--socket=wayland` and no X11. It loads GL, EGL, Wayland and xkbcommon at run time, which no linker lists, so a build can pass and the window fail to open.
- **No part but the hiding service uses logind or the system bus.** Verified by grep.

### Hiding

- **A Flatpak cannot install the hiding service:** a system unit, a socket under `/run/ctrlassist`, a user of its own and two udev rules. Verified.
- **Without it the daemon grabs and uses Steam's blacklist,** as [the architecture](../architecture.md#without-the-hiding-service) describes, and has no motion or touchpad from a real DualSense or DualShock 4, no lights or trigger effects passed through, and no copy of a DualSense's own data: a pad's raw node comes only from the service. Verified.
- **The blacklist of a distribution's Steam is looked for in the wrong place.** The daemon tries `XDG_DATA_HOME`, which a Flatpak sets to the app's own directory, and Steam's Flatpak from the home directory (`crates/ctrlassist-daemon/src/lib.rs:91-97`). Flatpak sets `HOST_XDG_DATA_HOME` only where the host sets `XDG_DATA_HOME` (`flatpak-context.c:4171-4172`), which is unusual; `HOME` is unchanged. Each path needs a `--filesystem` permission; 0.4.0 had the first only. Verified.
- **A daemon in a Flatpak could use a hiding service installed on the host,** with `--filesystem=/run/ctrlassist`. Reasoned, by the plan and by the correctness review alike. The mount is made as the instance starts, so a service installed later is found only by a daemon started after.
- **What an immutable system allows on the host.** Bazzite layers a local rpm with `rpm-ostree install` (read in a search result: unverified), which is the whole package. On SteamOS, units and rules under `/etc` with a binary under `/var` or the home directory, as Decky Loader does, is recalled by the design review; whether they survive an update wasn't found. Bazzite 44 using InputPlumber by default is from a news item.

### Flathub

- **The app ID** is `io.github.ctrlassist.CtrlAssist`, verified to Flathub by logging in as an admin of the organization. Nothing follows the old one, and a 0.4.0 bundle's data is of a format the rewrite doesn't read. Verified.
- **0.4.0's refusal no longer applies as made:** there is a window. Three other clauses may. "Applications that rely on host components or complicated post installation setups for core functionality will not be accepted"; "System utilities which are generally used on host will not be accepted"; and static permissions "must be kept to an absolute minimum". The linter has no rule against `--device=all`, `--share=network` or `/run/udev`. Verified; how a review would go is not. If Steam's rules are on SteamOS and Bazzite, a generic virtual pad needs no host step there, which weakens the first.
- **`--filesystem=~/.config/systemd` is a lint error,** `finish-args-systemd-filesystem-access`, with an exception "granted on sufficient explanation". Exceptions live in the linter's own repository. Verified.
- **A manifest may hold nothing an LLM wrote or helped write.** "Flathub manifests must not contain AI-generated or AI-assisted content. Disclosure does not exempt manifests." Other generated material in the app must be disclosed and is judged at a reviewer's discretion; AI tools must not open the submission or write its commit messages, descriptions or replies; and the linter's page asks the same of exception requests. Verified, in Flathub's requirements under "Generative AI policy".
- **Flathub needs** a metainfo file that validates, with screenshots that Flathub mirrors; a desktop entry; and an icon of the app's own, an SVG or a 256-pixel PNG named by the app ID. The rewrite ships no metainfo and its entry uses a theme's icon (`docs/ideas/appstream-metainfo-and-icon.md`). `docs/artwork/icon_48.svg` and `docs/screenshots/*.png` are in git LFS (`docs/.gitattributes`), so a raw URL at a tag, or a checkout without LFS, gives a pointer and not the file.
- **Builds have no network.** `flatpak-cargo-generator` turns `Cargo.lock` into sources, a git dependency into a `git` source (read, not run). The lockfile has 773 packages and one git source, the evdev fork. The build scripts fetch nothing. The one thing an offline build can't make is the license bundle: `THIRD-PARTY-LICENSES.html` is written by cargo-about in every other package build, and the window's `build.rs` falls back to a placeholder without saying so.
- **`--all-features` builds what isn't shipped,** the `ctrlassist-screenshots` binary and Slint's software renderer. It brings no Skia: `skia-bindings` is in the lockfile as an optional dependency nothing enables (`cargo tree -i skia-bindings` prints nothing). Verified.
- **The compiler is the SDK extension's,** 1.98.1 on its 25.08 branch and 1.98.0 on 26.08, above `rust-version` (1.95) and below the pin (1.100.1). Verified. That the Sdk has a `.pc` file for each of libudev, fontconfig and wayland wasn't checked.
- **The runtime.** Steam's manifest is on `org.freedesktop.Platform` 26.08. That it has what the window loads is as remembered; the KDE runtime would add Qt, which nothing uses.

### Where each thing can be shown

| What | Where |
|---|---|
| Steam sees a virtual pad; what starts in Gaming Mode; a grabbed pad and the blacklist there; InputPlumber beside it | A Deck and a Bazzite machine, with the plain binary: step 1 |
| udev's events and record reach the real runtime's libudev, and what `/.flatpak-info` holds | Shown on 2026-12-09 at the maintainer's desk: [What the probe saw](#what-the-probe-saw). One host's udev against the runtime's libudev; a tester can run the same on a Deck |
| The manifest builds offline; the metainfo validates | The dev shell and a CI job |
| The daemon starts in the real sandbox, makes a virtual pad, and the CLI in a second instance reads it | The CI job, on the runner's host, where uinput, uhid and hid-playstation are already loaded for the tests (`ci.yml:191-199`). Not checked: whether Ubuntu 24.04's Flatpak runs a 26.08 runtime, and whether its AppArmor limit on user namespaces lets bubblewrap start |
| The window opens; the tray registers and draws its icon | By hand from the bundle, or a Plasma VM if one can be given the runtime |

## What changes from 0.4.0

| | |
|---|---|
| **Carried over** | The freedesktop runtime with the `rust-stable` extension; an offline build from generated cargo sources; `--device=all`; the talk names for the tray and notifications; Steam's blacklist as the hiding there is; a bundle on GitHub's releases |
| **Better by the rewrite** | A window; a daemon apart from the tray, so a tray crash drops no virtual pad; a grab beside the blacklist; the blacklist of Steam's own Flatpak; profiles kept by the daemon; an app ID in the organization |
| **New needs** | udev inside the sandbox, by two more permissions, the network share among them, both shown to be needed: 0.4.0 needed neither |
| **Still lacking, as 0.4.0** | Hiding by the system; a start at login; a restart on failure |
| **Lacking against the rewrite's packages** | The hiding service, and with it a real pad's motion, touchpad, lights and trigger effects; a virtual DualSense unless the host is given a rule and a module by hand; real-time scheduling; shell completions; the CLI without `flatpak run --command=` |

**Whether the expectation held:** in part. 0.4.0's Flatpak worked, and the hiding service is the largest thing the rewrite's would lack against a package. But the rewrite's daemon also needs udev, which 0.4.0 never did: carried into 0.4.0's sandbox unchanged it would list no pad and start no setup.

## Decisions

Only what the findings force or the maintainer has said.

- **0.4.0's Flatpak is the starting point:** its runtime family and its offline build. The maintainer's.
- **A Flatpak installs no hiding service.** It can't. In it the daemon grabs and uses Steam's blacklist, as it already does without the service.
- **The app ID is `io.github.ctrlassist.CtrlAssist`,** and the Flatpak's exported desktop entry and service file carry it. Flathub's rule and Flatpak's.
- **`--device=all`.** `input` has neither uinput nor uhid.
- **The build names its packages, its features and the `dist` profile;** no `--all-features`, which builds what isn't shipped. It doesn't set `CARGO_BUILD_WARNINGS=deny`, for the reason the Nix build doesn't: the compiler is the consumer's.
- **No alias for a renamed name.** The standing rule against shims; a rename is noted in the changelog as breaking.
- **No shell line as the portal's command.** The portal writes it unquoted.
- **No new time limit, bound or grace period.** The standing rule. Each wait the reviews flagged, and what ends it:

| Wait | Ends on |
|---|---|
| A virtual pad's announcement, where udev's events can't arrive | Never begun: the daemon reads `/.flatpak-info`'s `[Context]` once at start, and refuses a setup's start at once, naming the permission that is missing |
| CI waiting for the daemon in the sandbox | The CLI's own wait for a daemon, inside a `just flatpak-test` recipe as `package-test` is; the job's `timeout-minutes` is the only bound, as for every job |
| The VM check's sandbox without the network share, if question 4 keeps the check | The same refusal, from a `/.flatpak-info` the check writes |
| The window waiting for a daemon it asked to be started, if question 9 ever builds that | The socket and querier matching it already waits on |
| A Background portal request where no backend runs | The interface isn't exported, so the call fails at once (recalled: to verify), and the window shows that as a state |

Proposed by the reviews and assumed by the Steps; the maintainer's to strike:

- **A rule that holds everywhere over an "if sandboxed" branch.** A branch only a Flatpak takes is tested only where a Flatpak runs. What can't be a rule everywhere goes behind one function that takes its inputs as arguments, as `announce.rs`'s `runs_at(control)` does, in one crate, tested with fixture text. `/.flatpak-info` is read in that one place.
- **CI is a job in `ci.yml`,** counted by `CI result`, not a workflow of its own.
- **The manifest carries each permission with its reason,** and the guide and the architecture link to it and never list them again.

## Open questions

Each to be answered in a few words. Where two reviews disagree, both positions are given.

1. **Is a second-tier bundle worth shipping at all?** *Recommended: yes, as an experimental bundle, if step 1 shows Steam seeing the virtual pad on a Deck; no, if issue #13 reproduces with the plain binary.* 0.4.0's users had as much and it worked for them; [What a player gets](#what-a-player-gets) is the whole offer.
2. **With no tester named, what goes ahead?** Design: nothing before step 1. Maintainability: the smallest slice ships as an experimental bundle, and step 1's questions are answered by whoever installs it. *Recommended: steps 2 and 3 now, and a call for a tester on issue #13; packaging waits for step 1.* Step 2 costs no code, step 3's rules are right in every channel, and the rest is a week of work that step 1 can make worthless.
3. **udev in the sandbox: two permissions, or a second way of watching?** **Answered by the probe, 2026-12-09: the two permissions, `--share=network` and `--filesystem=/run/udev:ro`, and no second code path.** Events arrive with the first and a connected pad's record with the second; with either missing the daemon would see less than it needs. *Was recommended: the permissions, if step 2 shows events arrive.*
4. **Is the bubblewrap VM check written at all?** Design: yes, after the probe, as the regression guard. Maintainability: it is a spike, run only when typed, with hand-copied arguments that go stale, to be deleted once CI asserts the same. *Recommended: not written; step 2 by hand, then the CI job in the real sandbox as the guard.* It can't see the one unknown left, a runtime's libudev against another release's udev, since inside and outside are one build in the VM. If kept: it runs as an ordinary user with `--unshare-user --disable-userns --unshare-pid`; binds the five `/sys` directories read-only over an empty root; plugs the pad in after the daemon starts; has a row in `docs/testing.md` saying it is hand-run; and records that it has no seccomp filter, no per-app runtime directory and the host's own libudev.
5. **Does the window take the app ID's name in every channel, and when?** Maintainability: everywhere, early; a build-time switch is a standing fork. Design: not before the Flatpak is shown to work, since every channel pays. *Recommended: everywhere, as the step before the manifest, once question 1 is yes.* 0.5.0 shipped the old name, so each release that waits adds users whose pins and window rules the rename breaks.
6. **Does the tray give up its well-known bus name in every channel?** *Recommended: yes, if a Plasma session shows the panel needs only the unique name; else only where `/.flatpak-info` is, as 0.4.0 did.* One path, which `just vm daemon` and `docs-tray-shots` then test.
7. **Is the default command the window?** *Recommended: yes.* A desktop entry should open something, and Flathub refuses a command and a tray alone. The other way is 0.4.0's: the CLI as the command, the entry starting the tray.
8. **The tray's icons: a shared directory, or pixels over D-Bus?** Maintainability: a permission, not code. Design: `IconPixmap`, which needs no `--filesystem=xdg-run/ctrlassist:create` and doesn't put the daemon's socket at the host's path. *Recommended: the permission, with the guide saying one channel to a machine.* No new code path; step 3 reads what a second daemon does at a socket already bound, and that answer may reverse this.
9. **What starts the daemon and the tray?** To be answered after step 1. *Recommended: two user units the guide gives to copy, beside the rule already copied, with `ExecStart=flatpak run --command=ctrlassist …`; no code, and a start-at-login switch through the portal becomes an idea.* It needs no permission, restarts on failure, logs under a unit's name, and is likely the only thing that runs in Gaming Mode. The others: the Background portal with a new verb that runs both, which a user who answers No sees killed and which Gaming Mode may never run; D-Bus activation by an exported service file, at the cost of a bus name for the daemon; a unit the app writes itself, which is a lint error or Sunshine's sandbox escape.
10. **How does a Flatpak user get the host's rule?** *Recommended: the guide; the uinput line only where Steam's rules are absent, and the uhid rule with the `hid-playstation` module as an opt-in that says what it brings, a virtual DualSense without motion. No script and no `org.freedesktop.Flatpak` permission.* The text is included from `packaging/udev/` and `packaging/modules-load/`, not copied.
11. **A hiding service on the host for read-only systems: filed as an idea now?** *Recommended: yes, an idea of its own, and no `/run/ctrlassist` permission until it exists.* It is the only way back to hiding and a DualSense's motion for this audience, and a second channel to build and keep.
12. **Which runtime?** *Recommended: `org.freedesktop.Platform` 26.08.* 0.4.0's family, current, and nothing needs Qt.
13. **Where do the tools come from, and is the lint a gate?** *Recommended: `flatpak`, `flatpak-builder`, `appstream`, `desktop-file-utils` and the cargo generator from the dev shell; the runtime's download from Flathub and the runner's own Flatpak as exceptions declared in `docs/build.md`, as docker is for `package-test`; `flatpak-builder-lint` not run until Flathub.* The linter isn't in nixpkgs, and a gate with standing objections is red forever. Unverified: that a Flatpak from Nix can't start under Ubuntu's AppArmor limit, which is why the runner's own is proposed.
14. **Cargo sources: the generator, or `cargo vendor`?** Maintainability: `cargo vendor` into a `type: dir` source would leave the Python generator out of the first slice (unverified). *Recommended: the generator, through `just flatpak-sources`, its output not committed.* It is read to handle the git pin, 0.4.0 used it, and Flathub needs it in the end. 0.4.0 committed the output and it went stale with every lockfile change.
15. **Who writes the manifest?** *Recommended: the maintainer, by hand, from this plan's findings.* Flathub forbids AI-assisted content in a manifest, so one written with an LLM's help could never be submitted, and a second would be kept beside it.
16. **The release: attested, and for which architectures?** *Recommended: built in `build-packages.yml`, attested, checksummed and checked by `just verify-assets` as every asset is; x86_64 only; named experimental in the release notes.* The Deck and Bazzite's handhelds are x86_64.
17. **The app's own icon and a metainfo file: for the Flatpak alone, or every channel?** Design: the Flatpak alone, as the draft had it. Maintainability: every channel, or the desktop entry gains a third copy that differs in `Icon=`. *Recommended: every channel.* One desktop entry and one metainfo, and `docs/ideas/appstream-metainfo-and-icon.md` retires.
18. **What writes the metainfo's release list?** *Recommended: `ctrlassist-docgen`, from the workspace version and the changelog, with a `-check` as `docs-gen-check` is.* release-plz doesn't write it, and a hand-copied date is forgotten.
19. **Is the window opened in CI?** *Recommended: no; "open the window from the bundle" goes on the release checklist, said to be by hand.* The job starts the daemon and the CLI; a compositor on the runner is new machinery for one assertion.
20. **Notifications by talk name or by the portal?** *Recommended: the talk name; the portal if Flathub's review asks.* The portal is new code in the tray for one channel.
21. **Real-time scheduling in the Flatpak?** *Recommended: left refused, and said so, as on a stock machine.* rtkit's terms are why the packages don't use it.

## Steps

Commit-sized, but for steps 1 and 2, which change only this plan. Steps 3 to 9 assume the recommendations; an answer that differs changes the step. A step that adds a check or a tool edits `docs/build.md` or `docs/testing.md` in the same commit.

1. **On hardware, before any packaging.** The tester runs the release's plain `ctrlassist`, with no hiding service, on a Deck in Desktop Mode, on a Deck in Gaming Mode from a hand-written user unit, and on Bazzite with InputPlumber on and off. Each line is answered in this plan with what was seen: whether `/dev/uinput` and `/dev/uhid` open, and by whose rule; whether Steam sees the virtual pad (issue #13); whether the user unit starts in Gaming Mode, and whether an entry in `~/.config/autostart` does; what Steam shows for a grabbed Xbox pad and a grabbed DualSense; when the blacklist takes effect; whether files under `/etc` outlast a SteamOS update. Nothing here can be verified from the maintainer's desk. **Stops for the maintainer** whatever it finds: question 1 is answered on it, and questions 9 and 10 after it.
2. **The udev probe, in the real runtime.** *Done on 2026-12-09, but for the `flatpak override` run and a second host: [What the probe saw](#what-the-probe-saw).* A spike: its findings are written here, and nothing else is committed. In `org.freedesktop.Sdk//26.08`, `flatpak run --device=all --share=network --filesystem=/run/udev:ro --command=sh`, a libudev monitor of a few lines is compiled and a pad plugged in on the host; then again without each permission, and once with the network share taken away by `flatpak override`. In each, what the monitor hears, what an enumeration reads of the pad's record, and what `/.flatpak-info`'s `[Context]` holds. The tester can run the same on a Deck, for a second host's udev. **Stops for the maintainer** if events don't arrive with both permissions: question 3 is then open again.
3. **Rules that hold in a sandbox and out.** The daemon's candidates for a distribution's Steam gain `HOST_XDG_DATA_HOME` where set and `$HOME/.local/share`, beside the two it has. It offers the DualSense identity only where `/dev/uhid` opens and the PlayStation driver is loaded. One function in `ctrlassist-device` takes `/.flatpak-info`'s text and answers which permission udev needs is missing; the daemon reads the file once at start, and a setup's start is refused at once with that reason, a sibling of `NotAnnounced::UdevNotRunning`, where today it would hang or say udev isn't running. The tray takes the window's name from the one constant, and by question 6 gives up its well-known name. What a second daemon does at a socket already bound is read and written here. Verified by unit tests on fixture text and arguments, with none setting the process's environment; by `just vm daemon`; and by step 7 for the whole.
4. **The window by the app ID's name.** The constant; the object path `/io/github/ctrlassist/Gui` and the interface `io.github.ctrlassist.Gui1` (`settings.rs`, `dbus.rs`); the desktop entry and its `StartupWMClass`; the bus service file; `packaging/nix/package.nix`; `crates/ctrlassist-cli/Cargo.toml`'s file list; `justfile`'s `package-test` list; `packaging/nix/test-gui.nix`; `docs/architecture.md`, `docs/kde/gui-application-activation.md`, `docs/plans/review.md`; and `docs/plans/gui.md`, which records the old name with its reason and is amended, not contradicted. The changelog notes it as breaking, with no alias, and the release notes say what an upgrade costs: pins, favorites and window rules keyed on the old entry are lost, and a tray still running from before finds no window until the next login. Verified by the window's and the tray's tests, `just package-test`, and `just vm gui`.
5. **Metainfo, icon and one desktop entry.** By question 17, in every channel: `io.github.ctrlassist.CtrlAssist.metainfo.xml`, started from 0.4.0's, its release list by question 18, its screenshots at URLs that serve the LFS files themselves and not their pointers; the app's icon installed under the app ID. `appstream` joins the dev shell and the `checks` job; `appstreamcli validate --no-net` is a `just` recipe and a prek hook of the same name, with `--no-net` so a tag not yet pushed doesn't fail it. Verified by the hook, `just package-test`, and the idea's doc retiring with its index entry.
6. **The manifest, and its recipes.** `packaging/flatpak/io.github.ctrlassist.CtrlAssist.yml`, by question 15's hand: `ctrlassist` and `ctrlassist-gui` built by name on the `dist` profile; each permission with its reason beside it; the files installed, `NOTICE` and the license bundle among them. `just flatpak-build` depends on `licenses-html` and gives the bundle to the build as a source, the window's placeholder page being a failure there and not a fallback; the source skips `target/`. `just flatpak-sources`, `flatpak-build`, `flatpak-bundle`, `flatpak-test`. `docs/build.md` gains the tools' exception, a clause in its Toolchain rule naming the extension's compiler beside nixpkgs', a line on whether moving the evdev pin is a fifth edit (derived from `Cargo.lock`, it shouldn't be), and two review triggers: the runtime's branch, yearly; and the `rust-stable` extension against `rust-version`. Its Slint rows gain "open the window from the bundle". Verified by `just flatpak-build` and `just flatpak-test` at the maintainer's desk.
7. **CI builds and runs it.** A `flatpak` job in `ci.yml`, by a third output of the `changes` job that covers `packaging/flatpak/`, `Cargo.lock`, the root `Cargo.toml`, the built crates' manifests, `rust-toolchain.toml` and the justfile, with `packaging/flatpak/` taken out of `packaging` as `packaging/nix/` is; counted by `ci-result`. It calls the `just flatpak-*` recipes, checks out with LFS, and installs and runs the bundle with the runner host's Flatpak, not in a builder container, which has a network namespace of its own and no `/run/udev`. `flatpak-test` starts the daemon in the sandbox, starts a profile on fake pads, and reads the virtual pad back from the host and from the CLI in a second instance. The release's bundle is built in `build-packages.yml`, by question 16. `docs/build.md`'s CI table and `packaging/README.md`'s Releasing and release checklist change in the same commit. Verified by the job. It is the first evidence anywhere of a runtime's libudev against a host's in the real sandbox with the daemon, on one host, the runner's. The two unchecked conditions under [Where each thing can be shown](#where-each-thing-can-be-shown) are its risks.
8. **The guide,** in the guide's own words for a reader ("controller"). Installation: the bundle, the host's rule by question 10, how it is started by question 9, how it is removed, and one sentence telling a Bazzite reader whether to take the rpm section or this one. Requirements: what is missing against a package, once. Troubleshooting: a Flatpak clause in "no daemon is running", "no virtual pad can be made", "The tray icon is missing" and "Where to look first", the last with how the journal is read without a unit's name. Command Line: the long form, once. That a package and the Flatpak aren't installed together. Verified by `just docs-links` and the book's checks.
9. **Retire the plan.** The channel into `packaging/README.md`; the sandbox's limits into the architecture's "Without the hiding service"; what step 1 left unseen, and issue #13 if still unexplained, into a doc under `docs/concerns/`; Flathub, with its three clauses, its AI rule, the linter and the second manifest each release would need, as what `docs/ideas/flatpak.md` becomes; start at login through the portal and the hiding service on the host as ideas of their own, by questions 9 and 11. Then the sweep the plans' README asks for, and `.claude/CLAUDE.md`'s structure block, `docs/testing.md` and the root README.

## Deviations

None yet.
