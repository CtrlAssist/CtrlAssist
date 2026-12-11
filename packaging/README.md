# Packaging

How CtrlAssist is put on a machine. After TisVlay's packaging, which has the longer account of why the pipeline is shaped this way.

| Channel | Where | What it is |
|---|---|---|
| NixOS | [`nix/package.nix`](nix/package.nix), [`nix/module.nix`](nix/module.nix) | The flake's `packages.default`, `overlays.default` and `nixosModules.default`. `services.ctrlassist.enable = true` is the whole installation. [`nix/README.md`](nix/README.md) has how it builds. |
| Flatpak, experimental | [`flatpak/`](flatpak/) | A bundle built by `just flatpak-bundle`: the window, the daemon, the tray and the command, without the hiding service. Not on Flathub. [Flatpak](#flatpak) has what it is and isn't. |
| deb, rpm, Arch | `[package.metadata.nfpm]` in [`crates/ctrlassist-cli/Cargo.toml`](../crates/ctrlassist-cli/Cargo.toml) | One package per format from the same list of contents, by `just package-deb`, `package-rpm`, `package-archlinux` or `package-all`. |

## What a package installs

- `/usr/bin/ctrlassist`, which is the command, the daemon (`service daemon`) and the tray (`service tray`), and `/usr/bin/ctrlassist-hider`, the hiding service.
- `/usr/bin/ctrlassist-gui`, the settings window, with its entry in the launcher ([`freedesktop/`](freedesktop/)) and a session bus service file by which the bus starts it: a second launch, and the tray's Settings, raise the window that is open. The Nix package writes the entry with nixpkgs' helper, so the two are kept the same by hand; `just desktop-entry` validates the one here, as the helper does its own. Beside the entry, `io.github.ctrlassist.CtrlAssist.metainfo.xml`, which is what a software center shows of CtrlAssist; `just metainfo` validates it. It carries no release list yet. The entry's icon is the theme's `applications-games`, as the tray's and the window's logo are; only the Flatpak carries a picture for it.
- The hiding service's socket and service as system units; the daemon and the tray as user units, enabled for every user and started at their next login.
- The hiding service's own user and group, `ctrlassist-hider`, from a `sysusers.d` file ([`sysusers/`](sysusers/)); the NixOS module declares them itself. The service runs as that user with no capabilities.
- A udev rule that gives uinput and uhid to the user at the seat, and the raw node a Steam Controller (2026) is read through, for that controller's four product numbers and its driver's client device alone ([the concern](../docs/concerns/steam-raw-node-grant.md)), and a `modules-load.d` file that loads both, and the kernel's PlayStation driver, which a virtual DualSense is a pad of.
- The hiding service's udev rule, `72-ctrlassist-hide.rules`, which is all the power the service has: it hides the nodes of pads named by marker files in the service's runtime directory, gives the service's group the `uevent` file of each pad's HID device or USB interface and re-binds a pad's driver when the service writes a marked event there, and gives the group PlayStation pads' raw nodes. It runs `chgrp`, `chmod` and `udevadm` from `/usr/bin`, which the Nix package points at the store. The [architecture](../docs/architecture.md#hiding) has why.
- A drop-in on `user@.service` that lets users' services ask for real-time scheduling up to priority 10, which the daemon's input thread does. It reaches no login shell. Removing the file turns it off; [Real-time scheduling](#real-time-scheduling) has what was measured and why this way.
- Completions for bash, zsh and fish.
- The tray's translations, under `/usr/share/locale`: a catalog for each language in the tree. There is none yet, so nothing is installed there ([Translations](#translations)).
- `NOTICE`, which carries the bundled controller database's license, and `THIRD-PARTY-LICENSES.html`, the license of every crate built in, under `/usr/share/doc/ctrlassist/`.

The scripts in [`scripts/`](scripts/) run at install, upgrade and removal:

- `postinstall.sh` makes the hiding service's user with `systemd-sysusers`, loads the modules, reloads udev and systemd, applies the rules to pads already connected, enables the units, and on an upgrade restarts a running hiding service onto the new binary, its socket listening throughout, or with none running restarts the socket, whose listener keeps the settings it was made with until then. deb and rpm run it on an install and on every upgrade; the Arch package runs it as `post_install` and as `post_upgrade`, since pacman runs only the second on an upgrade. If the user can't be made, it says so and fails the install, as TisVlay's does: the hiding service can't run without its user, and udev drops what the rule assigns to a group that doesn't exist.
- `preremove.sh`, on a removal and never on an upgrade (an rpm count of 1 or more), disables the units and stops the hiding service, which restores whatever it had hidden, and waits for udev to finish the re-binds that asks for, before the rule that does them is deleted.
- `postremove.sh`, once the files are gone, has systemd and udev read what is left, so the units and the real-time drop-in are forgotten and the rule's grant of uinput, uhid and a Steam Controller's raw node is no longer applied. Whether a grant already made is taken back before the next boot is udev's and logind's to decide. PlayStation pads' raw nodes go back to root alone. The hiding service's user stays, as system users do when their package goes.

Users' running daemons, trays and windows are left running, as TisVlay leaves its user services: a package script has no safe hold on a live user manager, and stopping a daemon would take its virtual pads from under a game. They run from the removed binaries until each user logs out; `preremove.sh` says so, with the command to stop them sooner.

## How the binaries are built

`just package-build` builds with the `dist` profile through cargo-zigbuild, with zig as the linker and `x86_64-unknown-linux-gnu.2.39` as the target. The binaries then name the standard ELF interpreter, not a Nix store path, and use no glibc symbol newer than 2.39, so they run on Ubuntu 24.04, Debian 13, Fedora and Arch. The baseline is no older because the linker also checks what the build machine's libudev and libsystemd need for themselves, which on the release's runners is glibc 2.39. They link libudev, and the hiding service libsystemd, by their plain sonames, which each package declares as a dependency, with systemd and udev themselves at 248 or newer. The window links fontconfig too, so the loader needs it before the window's first line runs, and loads OpenGL, EGL, the Wayland client libraries and libxkbcommon at run time, which no linker lists; each package declares all of them, and the Nix package puts them on the window's rpath.

## Real-time scheduling

The daemon runs as a systemd user service and its input thread asks for first-in-first-out scheduling at priority 10, which a stock machine refuses. Three ways of allowing it were measured on 2026-11-21, each on a NixOS virtual machine of its own built from the pinned nixpkgs:

| Machine | In a user service | In a login shell | The user's service manager |
|---|---|---|---|
| Stock | limit 0, refused | limit 0 | limit 0 |
| Drop-in: `LimitRTPRIO=10` on `user@.service` | limit 10, granted | limit 0 | limit 10 |
| PAM: `security.pam.loginLimits`, rtprio 10 for the user | limit 10, granted | limit 10 | limit 10 |

- **The drop-in and a PAM limit both work for a user service.** They differ in reach: the drop-in raises the limit for every user's services and nothing else, while a PAM limit raises it for the users named, for everything they run, shells included. Elsewhere than NixOS a PAM limit reaches the user manager only where the distribution's PAM setup for it calls `pam_limits`: systemd's own `systemd-user` fragment hasn't since version 232, though Debian adds it directly and Fedora and Arch through the `system-auth` they include (read from their packaging, not measured).
- **`LimitRTPRIO=` in the daemon's own unit changes nothing,** on any machine: a user's service manager is unprivileged, and `systemd.exec(5)` says such a setting in a user service can't raise a limit above the manager's; systemd lowers the request to the manager's hard limit without a word (`setrlimit_closest`). So the line can cap, never grant, and the daemon's unit doesn't carry it.
- **rtkit is no alternative here.** It grants only to a user with a login session, so not to a daemon started by lingering; only with an `RLIMIT_RTTIME` of 200 ms or less set first; and only round-robin. A thread that then runs 200 ms without blocking gets the whole process killed, which for the daemon is every virtual pad. It is the one of the three available inside a Flatpak, through the portal.

The drop-in is the narrowest that works, user services only, priority 10 only, with no group to join and no CPU-time limit, and is what openSUSE ships for PipeWire. Not tried: Debian, Fedora or Arch themselves, a Flatpak, the portal. The spike that measured this, a NixOS test of five machines, is in the history at `cf28e7a` under `spikes/realtime/`.

## Trying a package

`just package-test` installs each package with its distribution's own package manager in a clean container (Debian 13, Ubuntu 24.04 as the oldest glibc covered, Fedora, Arch) and checks that the command runs there, reports no daemon, completes its own words, that the hiding service runs and refuses what isn't a pad, and that every shipped file is in place. It needs docker. The containers have no systemd, so the units are checked for being there, not for starting; the NixOS VM check `daemon` starts them.

## Flatpak

An experimental second channel, for machines where a package can't be installed. [The plan](../docs/plans/flatpak.md) has what was found, what was tried and what wasn't; the user guide's Installation page has how it is installed and started.

**The manifest, [`flatpak/io.github.ctrlassist.CtrlAssist.yml`](flatpak/io.github.ctrlassist.CtrlAssist.yml), was written with an AI tool.** Flathub's requirements forbid AI-generated or AI-assisted content in a manifest, disclosed or not, so this manifest is not eligible for a Flathub submission. One for Flathub would be written by hand.

- **What it is.** One app, `io.github.ctrlassist.CtrlAssist`, on `org.freedesktop.Platform`. Its command is the settings window; the daemon, the tray and the CLI are `flatpak run --command=ctrlassist io.github.ctrlassist.CtrlAssist` with `service daemon`, `service tray` or a verb. Every instance shares the app's own runtime directory, so they meet at the daemon's socket there, which nothing outside the sandbox sees.
- **What it asks for** is in the manifest, each permission with its reason, and nowhere else.
- **What it can't install:** the hiding service, so a profile's controllers are grabbed and listed in Steam's blacklist, as on any machine without the service; the udev rule and the modules, which the host must already have; user units, so nothing starts it at login or restarts it; the real-time drop-in; completions. It installs the packages' desktop entry, metainfo and bus service file, `NOTICE` and the license bundle.
- **Its icon.** A Flatpak exports an icon only under the app ID, and its metainfo can't be composed without one. So the Flatpak, and only it, carries a picture: the `applications-games` of KDE's Breeze icons, which the manifest fetches at a pinned release and installs under the app ID, and its copy of the desktop entry names that where the packages' names the theme's. [Licenses](#licenses) has its notice.
- **How it is built.** `just flatpak-sources` writes the build's crate sources from `Cargo.lock` with `flatpak-cargo-generator`; `just flatpak-build` writes the license bundle, then runs `flatpak-builder`, which builds `ctrlassist-cli` and `ctrlassist-gui-app` offline on the `dist` profile with the Sdk's `rust-stable` extension; `just flatpak-bundle` writes `target/flatpak/ctrlassist-<arch>.flatpak`. The tools are the dev shell's; the runtime and the Sdk are installed from Flathub into the user's own installation. Nothing in CI builds it yet, and no release carries it.
- **Trying it:** `flatpak install --user target/flatpak/ctrlassist-x86_64.flatpak`, then as the guide says. `flatpak uninstall --user io.github.ctrlassist.CtrlAssist` removes it, and `--delete-data` with it what it kept under `~/.var/app/`.

## Translations

The tray reads its catalogs from `share/locale` under its binary's prefix ([docs/i18n.md](../docs/i18n.md#the-trays-domain)), so each channel installs them there.

- **deb, rpm, Arch.** `just i18n-compile`, which `package-build` runs first, compiles each of the tray's `.po` files under `target/share/locale`, and each catalog has a line of its own in the `contents`, to the same path under `/usr/share/locale`. `package-build` fails on a compiled catalog that has none. A single `type = "tree"` entry for the directory was tried and set aside: nfpm 2.49 writes a tree's directories with the build tree's times, so the package differs from one build to the next, and with a mode that carries a bit pacman doesn't expect, so every install on Arch warned that the permissions of `/usr/share/locale` differ (755 and 755).
- **Nix.** `postInstall` runs the same loop into `$out/share/locale`, as it writes the shell completions itself: the sandbox has no `just`.
- **Flatpak.** The manifest runs the loop into `/app/share/locale`, with the Sdk's `msgfmt`. flatpak-builder moves each language from there into the app's `.Locale` extension and leaves a link in its place, so an installation carries the languages its machine is set to.
- **A catalog that fails `msgfmt --check` fails the build** in each. The check for a translation that drops a `{0}` needs a gettext that knows Rust's format strings: the dev shell's and nixpkgs' do, and one that doesn't compiles the catalog without it.
- **With no language in the tree** the Nix package and the Flatpak carry the empty directory and the others nothing, so nothing checks an installed catalog yet: `just package-test` and the virtual machine checks have no file to look for until a language lands ([docs/ideas/translation-followups.md](../docs/ideas/translation-followups.md)).
- **The window's catalogs aren't packaged:** it doesn't read installed ones yet ([docs/i18n.md](../docs/i18n.md#the-first-translation)).

## Licenses

Two files in [`licensing/`](licensing/) say what may be depended on, and two say what was:

- `deny.toml` is the policy: `just deny` fails on a license outside its list, a crate in two versions, or a source that is neither crates.io nor a fork `deny.toml` allows.
- `about.toml` and `about.html.hbs` drive cargo-about, which writes `THIRD-PARTY-LICENSES.html` for the packages (`just licenses-html`, and the Nix package's own build). It fails on a crate whose license `about.toml` doesn't accept, so the two lists are kept the same; a dependency that brings a new license fails both until it is looked at.
- `NOTICE` is the project's own, and carries the license of the one thing bundled that isn't a crate: the controller database snapshot.
- [`flatpak/NOTICE.flatpak`](flatpak/NOTICE.flatpak) is the Flatpak's alone, for the one thing it carries that no package does: its icon, from KDE's Breeze icons, which are LGPL-3.0-or-later. The Flatpak installs it beside `NOTICE`, and Breeze's own `COPYING-ICONS`, which holds the license's text, beside `LICENSE`. Neither the icon nor that file is in this repository: the manifest fetches both from the release it pins. `deny.toml` and `about.toml` list crates' licenses and don't know of it.

The bundle is generated, not committed.

## Releasing

Workflows after TisVlay's, without its crates.io phase: nothing here is published to crates.io.

1. **Bump.** `just release-bump` runs release-plz, which picks the version from the commit history and writes the CHANGELOGs; merge that as a `chore(release)` change. `release-plz.yml` opens the same change as a pull request on each push to `main`.
2. **Tag.** Pushing `vX.Y.Z` runs `release.yml`. It calls `build-packages.yml`, which builds the three packages and one SBOM per binary for x86_64 and arm64, checks each SBOM against what its binary embeds, and signs them through Sigstore: a provenance attestation over the packages and binaries, and an SBOM attestation per binary. Building and signing are separate jobs, so the job that runs every dependency's build scripts holds no signing token.
3. **Verify.** The workflow then checks every signature as a user would (`just verify-assets`), and only then attaches everything, with a checksum file, to a draft release.
4. **Publish.** `just verify-release vX.Y.Z` repeats the check on the draft from your own machine. Test the packages, then publish the draft by hand.

`audit.yml` checks the dependencies against the RustSec advisory database weekly and whenever the lockfile changes (`just audit`). `pr-title.yml` holds pull request titles, and the commits of a plan-driven one, to Conventional Commits, which is what release-plz reads. `test-report.yml` turns CI's test results into a check run.

The workflows pass `actionlint` and `zizmor`, and `just sbom-check` passes locally.
