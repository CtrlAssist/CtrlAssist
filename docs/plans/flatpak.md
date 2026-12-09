# A Flatpak, from 0.4.0's and what the rewrite changes

## State

- **Status:** a bundle builds locally and its daemon was tried in the real sandbox, on 2026-12-09 at the maintainer's desk: [What the bundle did](#what-the-bundle-did). `just flatpak-bundle` writes `target/flatpak/ctrlassist-x86_64.flatpak`. The plan was revised after three reviews (design, correctness, maintainability), then answered in part by the maintainer on 2026-12-09: [What the maintainer decided](#what-the-maintainer-decided). Every other question is answered by the plan's own recommendation, for the maintainer's veto: [For review](#for-review).
- **Next action:** the maintainer installs the bundle and tries what wasn't: the window and the tray from it, and a profile on real pads. Then the vetoes, and the one question under [Open questions](#open-questions) that is theirs.
- **Not tried:** the window and the tray from the bundle (the display was in use); a profile on real pads; Steam's blacklist written from the sandbox; a virtual DualSense or Xbox pad from it; the icon theme's name read through the `kdeglobals` permission; anything on a Deck or Bazzite. `just package-test` and `just vm gui` weren't run after the rename and the metainfo.
- **Deferred, and not part of this slice:** CI's job, `just flatpak-test` and the release's bundle (step 7); Flathub; anything that starts the daemon or the tray at login (question 9); the metainfo's release list (question 18) and its hook; the metainfo and an icon in the Flatpak itself (the open question); the DualSense identity offered only where it can be made (step 3); the guide's Troubleshooting and Command Line clauses (step 8); what only a Deck or a Bazzite machine can show (step 1); and the plan's retirement (step 9).
- **The manifest in this repository was written with an AI tool** (Claude), by the maintainer's decision of 2026-12-09, to get to a bundle that can be tried. Flathub's requirements forbid AI-generated or AI-assisted content in a manifest, disclosed or not, so this manifest is not eligible for a Flathub submission: one for Flathub would be written by hand.
- **Tester:** the maintainer, on NixOS with Flatpak, as for 0.4.0's. Nobody with a Deck or Bazzite is named: what only that hardware can answer stays open under [Open questions](#open-questions) and doesn't block the bundle.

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

Reasoned from [the architecture's hiding mechanisms table](../architecture.md#hiding-mechanisms) and the findings below; none of it was seen on hardware. What is seen there, by whoever has it, replaces this table.

| Where | Virtual pad | Real pads, to Steam and games | Started by |
|---|---|---|---|
| A package, for comparison | Any identity | Hidden by the hiding service; a DualSense's motion, touchpad, lights and trigger effects passed through | User units, restarted on failure |
| Steam Deck, Desktop Mode | Generic or Xbox, if Steam's rules are what grants `/dev/uinput` there. No DualSense without a rule and a module added by hand, and then one with no motion | Grabbed only. An Xbox pad stays listed and silent. A PlayStation pad is still read through hidraw: double input beside the virtual pad. The blacklist takes a model from Steam at Steam's next start | By hand, or by question 9's answer |
| Steam Deck, Gaming Mode | The same; whether Steam sees it is issue #13 | The same, and Steam runs for the whole session, so the blacklist takes effect at the next session at the earliest | Unknown. A user unit probably; a desktop's autostart entry probably not (both recalled) |
| Bazzite | The same | InputPlumber hides and remakes pads itself; what the daemon sees beside it is unknown. Layering the rpm gives the whole package instead | As a Deck |

So it is a second-tier bundle, about 0.4.0's plus a window and a daemon apart from the tray, not parity with a package. The maintainer's answer to whether that is worth shipping is yes, as an experimental bundle.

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

### What the bundle did

Run on 2026-12-09 on the same machine, from the bundle `just flatpak-bundle` wrote, installed with `flatpak install --user`. The Sdk's `rust-stable` extension on 26.08 is rustc 1.98.0, and built the command and the window on the `dist` profile, offline, in about a minute and a half. The daemon was started with `flatpak run --command=ctrlassist … service daemon` on a socket of its own, taking the tests' fake pads; two uinput pads were made on the host with the test fixture; and the command was run as further instances of the app.

- **The command runs:** `--version` says its release, and `status` says no daemon is running on `/run/user/1000/ctrlassist/zenoh.sock`. The window's binary says its release too, so what it links is in the runtime; that it opens wasn't tried.
- **The daemon lists the host's pads, at start and by their records:** the two fake pads and the two real ones connected. It offers all three identities, `/dev/uinput` and `/dev/uhid` both opening by the rule this machine's package installs.
- **A profile starts, and its virtual pad is on the host:** `start` answered at once, the setup ran, and `CtrlAssist Virtual Pad` was in the host's `/proc/bus/input/devices` with its event node open to the user, so udev's announcement of a pad the sandbox made was heard inside it. `stop` took it away again.
- **Every instance of the app shares one runtime directory,** as the source says: a second instance's command reached the daemon's socket with no permission for it.
- **Without the network share the daemon says so and refuses at once.** Started with `--unshare=network`, it logged the warning with its reason, listed no pads, and answered `start` with "making the virtual pad `virtual` (generic): this Flatpak has no network share, without which udev's announcements don't reach it: it needs --share=network". No uinput device was left on the host.
- **`flatpak override --user --unshare=network` shows in `/.flatpak-info` the same way:** the override's own file says `shared=!network;`, and the instance's `[Context]` then has no `shared` key.
- **Logs reach the host's journal,** under the identifier `ctrlassist-daemon` and with no unit: `journalctl --user -t ctrlassist-daemon` reads them.
- **`--filesystem=xdg-run/ctrlassist/tray-icons:create` shares that directory alone.** Inside, `$XDG_RUNTIME_DIR/ctrlassist` held nothing but the host's `tray-icons`; the host's own daemon's socket beside it wasn't there, and the app's daemon's default socket is its own. With no permission the app's `XDG_CONFIG_HOME` and `XDG_DATA_HOME` are under `~/.var/app/`, `HOST_XDG_*` unset on this machine, and `~/.config/kdeglobals` and Steam's `config` directory are there by their permissions.
- **Flatpak exports the desktop entry with a theme's icon, warning** "Icon not matching app id"; and `appstreamcli compose` fails a metainfo for an app with no icon of its own (`icon-not-found`).
- **nixpkgs' `flatpak-builder` builds on NixOS** into the user's installation, once told `--disable-rofiles-fuse`: its `fusermount3` isn't the setuid one.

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

- **The tray must not ask for a well-known name it may not own.** By default an app owns its own ID and names under it (`--own=<app ID>.*`; a manifest can add `--own-name=`, as Steam's does). ksni asks for `org.kde.StatusNotifierItem-<pid>-<id>` unless `disable_dbus_name` is set. 0.4.0 set it; the rewrite's tray didn't (`desktop.rs:121`), so it would have warned and idled with no icon. Verified. It sets it now, in every channel: a Plasma 6 panel draws the icon registered under the connection's own name (run, 2026-12-09, in the tray's screenshot VM).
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
- **Flathub needs** a metainfo file that validates, with screenshots that Flathub mirrors; a desktop entry; and an icon of the app's own, an SVG or a 256-pixel PNG named by the app ID. The rewrite ships no metainfo and its entry uses a theme's icon (`docs/ideas/appstream-metainfo-and-icon.md`). `docs/artwork/icon_48.svg` and `docs/screenshots/*.png` are in git LFS (`docs/.gitattributes`), so a checkout without LFS gives a pointer and not the file, and so does `raw.githubusercontent.com`. `https://github.com/<owner>/<repo>/raw/<ref>/<path>` redirects to the file itself (seen on 2026-12-09 for `docs/screenshots/pads_pane.png` on `main`: a 302 to `media.githubusercontent.com`, then the PNG), which is the form the metainfo's screenshots use.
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

## What the maintainer decided

On 2026-12-09, each in the maintainer's own words or to their effect.

- **Question 1, is a second-tier bundle worth shipping: yes,** as an experimental bundle on GitHub's releases, not on Flathub. *Was recommended: yes if a Deck shows Steam seeing the virtual pad.* The condition is dropped with the hardware-first step, below.
- **Question 2, what goes ahead with no tester on a Deck: all of it, as far as a local bundle.** The tester is the maintainer, on NixOS, "like before": 0.4.0's Flatpak was tried there and worked, with Steam's blacklist as its hiding. So step 1 no longer comes first or stops anything: NixOS with Flatpak is what can be tried now, and the Deck's and Bazzite's questions stay open as a list for whoever has that hardware. *Design's position was nothing before step 1; maintainability's, the smallest slice as an experimental bundle, which is what was chosen.*
- **The udev probe is run now,** at the maintainer's desk. It was, and it answers question 3: [What the probe saw](#what-the-probe-saw).
- **The rest goes through to a local bundle without stopping,** each remaining question taking the plan's recommendation, recorded under [For review](#for-review) with its alternative, for the maintainer's veto. Where evidence changed a recommendation the entry says so.
- **Question 15, who writes the manifest: an AI tool writes this one,** against the recommendation, which was the maintainer by hand. The cost is the one the recommendation named: this manifest can never be submitted to Flathub, and one for Flathub would be written by hand and kept beside it or in its place. [State](#state) and `packaging/README.md` say so.

## For review

Answered by recommendation on 2026-12-09, for the maintainer's veto. Each is the plan's own recommended answer unless it says the evidence changed it; the alternative is what a veto would choose. The questions as they were asked are in the history, at `66092db`.

| Question | Answered | The alternative |
|---|---|---|
| 3. udev in the sandbox | The two permissions, `--share=network` and `--filesystem=/run/udev:ro`, and no second code path. By the probe: both are needed and with both it works | A second way of watching, as SDL's inotify on `/dev/input`, which would need its own answer to when a virtual pad's node may be handed out |
| 4. The bubblewrap VM check | Not written. The probe was run by hand; the guard is CI's job in the real sandbox, deferred with step 7 | Written as a hand-run regression check, under the conditions the question listed |
| 5. The window by the app ID's name | In every channel, as the step before the manifest, its own `feat!` commit so that it can be reverted alone | Only in the Flatpak, by a build-time switch; or everywhere, but only once the Flatpak is shown to work |
| 6. The tray's well-known bus name | Given up in every channel. The recommendation's condition was that a Plasma session shows the panel needs only the unique name, and one did: the Plasma 6 session of `packaging/nix/shots-tray.nix`, run on 2026-12-09 with the name given up, drew the icon with its mark, its tip and its menu as before. Not seen: GNOME's AppIndicator extension, or any other panel | Given up only where `/.flatpak-info` is, as 0.4.0 did |
| 7. The default command | The window | The CLI as the command and the desktop entry starting the tray, as 0.4.0 |
| 8. The tray's icons | A permission and no new code, but a narrower one than was recommended, by what was seen: `--filesystem=xdg-run/ctrlassist/tray-icons:create` makes that one directory the host's, and the daemon's socket beside it stays in the app's own runtime directory. So the Flatpak's daemon and a package's or a dev stack's don't meet at one socket, which the recommended `xdg-run/ctrlassist:create` would have had them do, and nothing needed reading about a second daemon at a bound socket. The two trays would still write one directory of icons | Pixels over D-Bus (`IconPixmap`), which needs no permission; or the whole directory, so that a command outside the sandbox reaches the Flatpak's daemon |
| 9. What starts the daemon and the tray | By hand in this slice, and the guide says how. Two user units for the guide to give is the recommendation that stands for when this is built; it waits on what Gaming Mode runs | The Background portal with a verb that runs both; D-Bus activation; a unit the app writes |
| 10. The host's rule | The guide, its text included from `packaging/udev/` and `packaging/modules-load/`; no script and no `org.freedesktop.Flatpak` permission | A script run once through `flatpak-spawn --host pkexec`, as Sunshine's |
| 11. A hiding service on the host | An idea of its own, written when the plan retires; no `/run/ctrlassist` permission until it exists | The permission now, so that a service installed by hand is found |
| 12. The runtime | `org.freedesktop.Platform` 26.08, which Flathub has and the probe ran in | 25.08, 0.4.0's branch; or the KDE runtime |
| 13. Where the tools come from | The dev shell: `flatpak`, `flatpak-builder`, `flatpak-builder-tools` for the cargo generator, and `appstream`; nixpkgs has them all, and `desktop-file-utils` wasn't needed. The runtime, the Sdk and its Rust extension from Flathub, into the user's installation, as a declared exception. `flatpak-builder-lint` isn't run | Flathub's own builder, `org.flatpak.Builder`, for all of it, and the linter as a gate |
| 14. Cargo sources | The generator, through `just flatpak-sources`, its output not committed | `cargo vendor` into a `type: dir` source; or the output committed, as 0.4.0 |
| 16. The release's bundle | Deferred with step 7. The recommendation stands: built in `build-packages.yml`, attested and checksummed, x86_64 only, named experimental | Attached to a release by hand, unattested |
| 17. The icon and the metainfo | The metainfo: every package, one file beside the one desktop entry, but not the Flatpak, where composing it fails for want of an icon (`icon-not-found`). **The icon: not answered by recommendation, and open for the maintainer** under [Open questions](#open-questions). The evidence stands against taking it unasked: `docs/plans/setup-status.md` records one theme's pad, `applications-games`, for the desktop entry and every other face of CtrlAssist, chosen from the maintainer's looks; and the only icon of the app's own is in git LFS. The bundle builds and installs with the theme's icon | The Flatpak alone, with a desktop entry of its own that differs in `Icon=` |
| 18. The metainfo's release list | Deferred: the metainfo carries no release list yet. The recommendation stands: `ctrlassist-docgen` writes it, with a check | Kept by hand at each release |
| 19. The window in CI | Deferred with step 7; the recommendation stands: not opened there, and "open the window from the bundle" on the release checklist | A compositor on the runner |
| 20. Notifications | The talk name, `org.freedesktop.Notifications` | The notification portal, which is new code in the tray |
| 21. Real-time scheduling | Left refused, and said so | rtkit through the portal, on the terms `packaging/README.md` gives |

Nothing in this work keeps an older client, tray, package or configuration working: no alias for the window's old name, no second bus name, no lookup of the old desktop entry or service file, no migration and no warning. What the maintainer may want said in the release notes instead:

- **The rename.** A pin, a launcher favorite or a window rule keyed on `io.github.ctrlassist.Gui` is lost on an upgrade from 0.5.0, and a tray left running from before opens no window until the next login. The `feat!` commit's body says so, for the changelog.
- **The tray's bus name.** A script or a panel rule that found the tray by `org.kde.StatusNotifierItem-<pid>-<id>` no longer does: it registers under its connection's own name.

## Open questions

One for the maintainer, which the bundle doesn't wait on:

- **Does the desktop entry take the app's own icon, in every channel?** Question 17 recommended it, so that one entry serves the Flatpak and the packages and Flathub's requirement is met. Two things the recommendation didn't weigh. `docs/plans/setup-status.md` settled on one theme's pad, `applications-games`, for the tray, the notifications, the window's logo and the desktop entry alike, from the maintainer's looks at them: the app's own icon in the entry puts a second picture in the launcher and the task switcher beside the theme's everywhere else. And `docs/artwork/icon_48.svg`, 0.4.0's icon, is in git LFS: a source archive, and a Nix build from a clean tree, get its pointer and not the picture, so an icon the packages install would have to live outside `docs/` or be fetched with LFS in every build. Flatpak exports the entry with the theme's icon and warns ("Icon not matching app id"); the launcher then draws the host theme's. A yes also lets the Flatpak install the metainfo, which `appstreamcli compose` refuses without an icon of the app's own. *Not done in this slice. If yes: the icon as a plain file under `packaging/freedesktop/`, installed under the app ID in every channel, and `Icon=` changed in the one entry and in `package.nix`.*

What only hardware can answer, for whoever has a Deck or a Bazzite machine. None of it blocks the bundle; each line is answered here with what was seen, by running the release's plain `ctrlassist` or the bundle.

- Do `/dev/uinput` and `/dev/uhid` open on a Deck and on Bazzite, and by whose rule?
- Does Steam see the virtual pad on a Deck, in Desktop Mode and in Gaming Mode (issue #13)?
- Does a hand-written user unit start in Gaming Mode, and does an entry in `~/.config/autostart`?
- What does Steam show for a grabbed Xbox pad and a grabbed DualSense there, and when does the blacklist take effect?
- On Bazzite, what does the daemon see with InputPlumber on, and with it off?
- Do files under `/etc` outlast a SteamOS update?
- Do udev's events reach a Flatpak there as they did on NixOS? The probe is a few lines of C: [What the probe saw](#what-the-probe-saw).

## Steps

Commit-sized, but for steps 1 and 2, which change only this plan. Steps 3 to 9 assume the recommendations, as [For review](#for-review) now records them; a veto there changes the step. What of them this slice leaves out is under [State](#state). A step that adds a check or a tool edits `docs/build.md` or `docs/testing.md` in the same commit.

1. **On hardware.** *No longer first, and no longer a stop: by the maintainer's decision of 2026-12-09 it is the list under [Open questions](#open-questions), for whoever has the hardware.* The tester runs the release's plain `ctrlassist`, with no hiding service, on a Deck in Desktop Mode, on a Deck in Gaming Mode from a hand-written user unit, and on Bazzite with InputPlumber on and off. Each line is answered in this plan with what was seen: whether `/dev/uinput` and `/dev/uhid` open, and by whose rule; whether Steam sees the virtual pad (issue #13); whether the user unit starts in Gaming Mode, and whether an entry in `~/.config/autostart` does; what Steam shows for a grabbed Xbox pad and a grabbed DualSense; when the blacklist takes effect; whether files under `/etc` outlast a SteamOS update. Nothing here can be verified from the maintainer's desk. **Stops for the maintainer** whatever it finds: question 1 is answered on it, and questions 9 and 10 after it.
2. **The udev probe, in the real runtime.** *Done on 2026-12-09, but for the `flatpak override` run and a second host: [What the probe saw](#what-the-probe-saw).* A spike: its findings are written here, and nothing else is committed. In `org.freedesktop.Sdk//26.08`, `flatpak run --device=all --share=network --filesystem=/run/udev:ro --command=sh`, a libudev monitor of a few lines is compiled and a pad plugged in on the host; then again without each permission, and once with the network share taken away by `flatpak override`. In each, what the monitor hears, what an enumeration reads of the pad's record, and what `/.flatpak-info`'s `[Context]` holds. The tester can run the same on a Deck, for a second host's udev. **Stops for the maintainer** if events don't arrive with both permissions: question 3 is then open again.
3. **Rules that hold in a sandbox and out.** *Done on 2026-12-09, after step 4, but for two things left out of this slice: the DualSense identity offered only where it can be made, and what a second daemon does at a socket already bound, which the tray's narrower permission (question 8) makes moot. Beyond the list here, the icon theme's name is looked for in the session's config directory beside the one the process was given, by the same rule as Steam's. The refusal is two reasons, one for each permission, read by one function, `kept_by_flatpak` in `announce.rs`; a daemon that lacks either runs, sees no pad and says why, as one where udev isn't running does.* The daemon's candidates for a distribution's Steam gain `HOST_XDG_DATA_HOME` where set and `$HOME/.local/share`, beside the two it has. It offers the DualSense identity only where `/dev/uhid` opens and the PlayStation driver is loaded. One function in `ctrlassist-device` takes `/.flatpak-info`'s text and answers which permission udev needs is missing; the daemon reads the file once at start, and a setup's start is refused at once with that reason, a sibling of `NotAnnounced::UdevNotRunning`, where today it would hang or say udev isn't running. The tray takes the window's name from the one constant, and by question 6 gives up its well-known name. What a second daemon does at a socket already bound is read and written here. Verified by unit tests on fixture text and arguments, with none setting the process's environment; by `just vm daemon`; and by step 7 for the whole.
4. **The window by the app ID's name.** *Done on 2026-12-09, ahead of step 3; the one constant is `ctrlassist_protocol::APP_ID`, which the tray and the window both take. Owed: `just package-test` and `just vm gui`, neither run; the VM check's derivation evaluates.* The constant; the object path `/io/github/ctrlassist/Gui` and the interface `io.github.ctrlassist.Gui1` (`settings.rs`, `dbus.rs`); the desktop entry and its `StartupWMClass`; the bus service file; `packaging/nix/package.nix`; `crates/ctrlassist-cli/Cargo.toml`'s file list; `justfile`'s `package-test` list; `packaging/nix/test-gui.nix`; `docs/architecture.md`, `docs/kde/gui-application-activation.md`, `docs/plans/review.md`; and `docs/plans/gui.md`, which records the old name with its reason and is amended, not contradicted. The changelog notes it as breaking, with no alias, and the release notes say what an upgrade costs: pins, favorites and window rules keyed on the old entry are lost, and a tray still running from before finds no window until the next login. Verified by the window's and the tray's tests, `just package-test`, and `just vm gui`.
5. **Metainfo, icon and one desktop entry.** *The metainfo done on 2026-12-09, in every channel, with `just metainfo` and `appstream` in the dev shell; without a release list (question 18, deferred), without the prek hook, which waits for CI's `checks` job to be given the tool, and without the icon, which is an open question. `just package-test` is owed.* By question 17, in every channel: `io.github.ctrlassist.CtrlAssist.metainfo.xml`, started from 0.4.0's, its release list by question 18, its screenshots at URLs that serve the LFS files themselves and not their pointers; the app's icon installed under the app ID. `appstream` joins the dev shell and the `checks` job; `appstreamcli validate --no-net` is a `just` recipe and a prek hook of the same name, with `--no-net` so a tag not yet pushed doesn't fail it. Verified by the hook, `just package-test`, and the idea's doc retiring with its index entry.
6. **The manifest, and its recipes.** *Done on 2026-12-09, by an AI tool and not question 15's hand, without `flatpak-test`, and without the metainfo in the Flatpak: see [Deviations](#deviations). The license bundle is in the `dir` source as a generated file, and the manifest's first command fails without it.* `packaging/flatpak/io.github.ctrlassist.CtrlAssist.yml`, by question 15's hand: `ctrlassist` and `ctrlassist-gui` built by name on the `dist` profile; each permission with its reason beside it; the files installed, `NOTICE` and the license bundle among them. `just flatpak-build` depends on `licenses-html` and gives the bundle to the build as a source, the window's placeholder page being a failure there and not a fallback; the source skips `target/`. `just flatpak-sources`, `flatpak-build`, `flatpak-bundle`, `flatpak-test`. `docs/build.md` gains the tools' exception, a clause in its Toolchain rule naming the extension's compiler beside nixpkgs', a line on whether moving the evdev pin is a fifth edit (derived from `Cargo.lock`, it shouldn't be), and two review triggers: the runtime's branch, yearly; and the `rust-stable` extension against `rust-version`. Its Slint rows gain "open the window from the bundle". Verified by `just flatpak-build` and `just flatpak-test` at the maintainer's desk.
7. **CI builds and runs it.** A `flatpak` job in `ci.yml`, by a third output of the `changes` job that covers `packaging/flatpak/`, `Cargo.lock`, the root `Cargo.toml`, the built crates' manifests, `rust-toolchain.toml` and the justfile, with `packaging/flatpak/` taken out of `packaging` as `packaging/nix/` is; counted by `ci-result`. It calls the `just flatpak-*` recipes, checks out with LFS, and installs and runs the bundle with the runner host's Flatpak, not in a builder container, which has a network namespace of its own and no `/run/udev`. `flatpak-test` starts the daemon in the sandbox, starts a profile on fake pads, and reads the virtual pad back from the host and from the CLI in a second instance. The release's bundle is built in `build-packages.yml`, by question 16. `docs/build.md`'s CI table and `packaging/README.md`'s Releasing and release checklist change in the same commit. Verified by the job. It is the first evidence anywhere of a runtime's libudev against a host's in the real sandbox with the daemon, on one host, the runner's. The two unchecked conditions under [Where each thing can be shown](#where-each-thing-can-be-shown) are its risks.
8. **The guide,** *Installation's section done on 2026-12-09: the bundle built from source, since no release carries one, what the system must allow with the rule's and the modules' text included from `packaging/`, how each part is started by hand, what is missing, and removal. Left for later: the Troubleshooting and Command Line clauses, and the Requirements page.* in the guide's own words for a reader ("controller"). Installation: the bundle, the host's rule by question 10, how it is started by question 9, how it is removed, and one sentence telling a Bazzite reader whether to take the rpm section or this one. Requirements: what is missing against a package, once. Troubleshooting: a Flatpak clause in "no daemon is running", "no virtual pad can be made", "The tray icon is missing" and "Where to look first", the last with how the journal is read without a unit's name. Command Line: the long form, once. That a package and the Flatpak aren't installed together. Verified by `just docs-links` and the book's checks.
9. **Retire the plan.** The channel into `packaging/README.md`; the sandbox's limits into the architecture's "Without the hiding service"; what step 1 left unseen, and issue #13 if still unexplained, into a doc under `docs/concerns/`; Flathub, with its three clauses, its AI rule, the linter and the second manifest each release would need, as what `docs/ideas/flatpak.md` becomes; start at login through the portal and the hiding service on the host as ideas of their own, by questions 9 and 11. Then the sweep the plans' README asks for, and `.claude/CLAUDE.md`'s structure block, `docs/testing.md` and the root README.

## Deviations

- **The hardware-first step isn't first** (2026-12-09). The revision put a Deck and a Bazzite machine ahead of any packaging, with a stop for the maintainer. The maintainer is the tester, on NixOS, so the slice to a local bundle goes ahead and the hardware's questions are a list under [Open questions](#open-questions).
- **The manifest is written with an AI tool** (2026-12-09), where question 15 recommended the maintainer's hand. By the maintainer's decision, for a bundle to try; it costs this manifest its eligibility for Flathub, which [State](#state) says.
- **The Flatpak installs no metainfo** (2026-12-09). Step 5 has one metainfo for every channel; `appstreamcli compose`, which `flatpak-builder` runs where there is one, fails it for an app with no icon exported under its ID. The packages install it; the Flatpak waits for the icon's answer.
- **No `just flatpak-test`** (2026-12-09). The trial was run by hand. As a recipe it would have to wait for the sandboxed daemon to be up, and the command has no wait of its own to wait on: `status` answers at once either way. It comes with CI's job, with that wait found first.
- **The tray's permission is narrower than question 8's recommendation,** by what was seen: under [For review](#for-review).
- **`--disable-rofiles-fuse` in `just flatpak-build`** (2026-12-09), a build problem: the dev shell's `fusermount3` isn't setuid on NixOS.
- **Questions 4 to 21 were answered by recommendation, not by the maintainer** (2026-12-09), at the maintainer's instruction, and are listed under [For review](#for-review) for a veto.
