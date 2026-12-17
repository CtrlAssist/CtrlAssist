# CtrlAssist - controller assist for gaming on Linux (Rust)

## Project overview

CtrlAssist lets several physical game controllers act as one virtual controller, or one as several, so a second person can help someone play. It reads pads through the Linux input subsystem, routes their events through a graph, and writes the result to virtual pads that games read instead.

The rewrite on the TisVlay template merged as 0.5.0. [docs/architecture.md](../docs/architecture.md) is the design; what has not been tried or reviewed is under [docs/concerns/](../docs/concerns/README.md), and work in flight is under [docs/plans/](../docs/plans/README.md).

## Current structure

```
Cargo.toml                    # workspace root: one version, the lint table, the profiles
crates/
  ctrlassist/                 # the client SDK: a daemon client that checks the daemon's
                              # release and mirrors its state, a state watcher, the
                              # lanes a client asks on, the picks a client holds until
                              # the daemon publishes them, and a pad's mirror
  ctrlassist-core/            # the routing model: controls, pad state, groups, mux, demux
                              # and audio nodes, the graph, the feedback router. No dependencies.
  ctrlassist-cli/             # the ctrlassist binary: `service daemon`, `service tray`, `status`, `pads`,
                              # `identities`, `identify`, `forget`, `profile`, `start`,
                              # `stop`, `update`, `reload`, `select`, `setups`, `tui`; shell completions
                              # that ask the daemon for names
  ctrlassist-daemon/          # the control side: the session, liveliness, the reactor
                              # that owns the known pads, the profiles and the setups
                              # and serves the rpcs, the hotplug watch, the stores on
                              # disk, the publisher of each watched pad's mirror, the
                              # thread that keeps the setups' audio in PipeWire
                              # (audio/), and the logging every service shares
  ctrlassist-device/          # the kernel side: pads read from descriptors, the kernel
                              # gamepad layout (face buttons held by position, a driver's
                              # by-label ones converted in layout.rs), the controller
                              # database and its pinned snapshot, uinput and uhid
                              # virtual pads, a Steam Controller read and presented
                              # through its raw node (steam/), the input thread, the
                              # views of a setup's pads it fills while one is watched,
                              # hotplug
  ctrlassist-docgen/          # writes the user guide's generated pages (the CLI
                              # reference) from the code they document
  ctrlassist-gui/             # the settings window's compiled Slint UI (ui/*.slint):
                              # tokens, theme, widgets and the shell (lib name
                              # ctrlassist_gui_ui)
  ctrlassist-gui-app/         # the code that drives the window, its tests and the
                              # ctrlassist-gui binary (lib name ctrlassist_gui)
  ctrlassist-hider/           # the hiding service: its wire types and client as a library,
                              # and the binary, which runs as a user of its own
  ctrlassist-icons/           # freedesktop icon-theme lookup: a name, with fallbacks, to
                              # a file in the desktop's theme
  ctrlassist-mic-filter/      # the one program with a privilege: started for each
                              # request of the hiding service, it loads a filter into
                              # the kernel (src/filter.bpf.c, built by clang) that keeps
                              # a Bluetooth DualSense's microphone from being read as
                              # its buttons, hands it over and ends
  ctrlassist-protocol/        # what the daemon and its clients agree on: the profile
                              # schema; session configuration, keys, payloads (a pad's
                              # mirror among them), the rpc table,
                              # typed wire errors and the version check; APP_ID, the
                              # one name the window has on the bus, in Wayland and in
                              # its desktop entry and service file
  ctrlassist-tray/            # the system tray: the menu as plain data from the SDK's
                              # mirror, each profile's fields in it, notifications from
                              # what changes, and the ksni item that renders them; its
                              # words go through a gettext domain of its own
  ctrlassist-tui/             # the terminal interface, `ctrlassist tui`: a snapshot of the
                              # SDK's mirror, the interface's state moved by keys as plain
                              # data, and ratatui drawing of the two
  ctrlassist-test/            # fake pads made through uinput and uhid, one with rumble
                              # motors and a Steam Controller the kernel's hid-steam
                              # binds, the ctrlassist-fixture binary the VM checks drive,
                              # ctrlassist-bench, which times the input path, and
                              # ctrlassist-sdl-probe (feature `sdl-probe`), which says
                              # what SDL3 makes of a pad
docs/
  architecture.md             # the design, and what the platform was observed to do
  build.md                    # gates, toolchain, lint policy, dependency review triggers
  testing.md                  # the test layers, the fake pads, the VM checks
  i18n.md                     # the settings window's and the tray's translations:
                              # gettext, the two templates, what a first language needs
  diagnostics.md              # the bundle the window's About pane copies for a bug report
  conventions.md              # code conventions (imported below)
  book/                       # the user guide, an mdBook; src/generated is written by
                              # `just docs-gen`
  plans/                      # the plans in flight, one file each
  concerns/, ideas/           # one doc per item; each README.md is its index
  gui/, kde/                  # the settings window's theme, key navigation and help, and
                              # what KDE was seen to do when it is launched
  screenshots/, artwork/      # LFS-tracked pictures: the window's (`just
                              # docs-screenshots`), the tray's (`just docs-tray-shots`),
                              # the banner and the icon
packaging/
  nix/                        # package.nix and module.nix (CtrlAssist as installed on
                              # NixOS), crate.nix (one crate's binaries, for the VM
                              # checks' fixture), the VM checks (test-*.nix), the
                              # pinned tools (slint-viewer, cargo-about),
                              # slint-runtime.nix (libraries the window loads at run
                              # time), shots-tray.nix (the guide's tray pictures) and
                              # evdev-tests.nix (the evdev fork's tests, for
                              # `just evdev-test`)
  systemd/                    # the hiding service's socket and service units, the
                              # daemon's and the tray's user units, the session bus
                              # service file that starts the settings window, and a
                              # drop-in for the user manager that lets the daemon ask
                              # for real-time priority
  freedesktop/                # the settings window's desktop entry and its metainfo
  flatpak/                    # the Flatpak's manifest: the window, the daemon, the tray
                              # and the command as one app, experimental, built in CI and
                              # attached to each release; AI-written, so never for
                              # Flathub (packaging/README.md, Flatpak)
  udev/                       # two rules: the seat user's access to uinput and uhid,
                              # and what the hiding service's group may do (hide a
                              # pad's nodes, re-bind its driver)
  sysusers/                   # the hiding service's user and group
  scripts/, modules-load/     # what the deb, rpm and Arch packages run at install and
                              # removal, and the modules they have loaded at boot
  licensing/                  # deny.toml (license policy and the one-version gate),
                              # about.toml and its template (the third-party license
                              # bundle the packages ship), and NOTICE
.vscode/tasks.json            # editor tasks that start, stop and restart the dev stack
.claude/CLAUDE.md             # this file
.claude/slint.md              # Slint and its MCP server: what was learned building the
                              # window, TisVlay's notes; read before working on ui/*.slint
.mcp.json                     # the window's Slint MCP server, which `just gui-start` opens
```

What each crate holds is in the architecture's Crates table.

## References

- **The plans in flight** are listed in [docs/plans/README.md](../docs/plans/README.md); a plan can stay listed after its code merges, held open by what it owes (looks on a screen, a real pad). Each plan's State says where it stands and what is next, as of its last commit: check it against `git log origin/main`, since a State written on a branch can lag what has merged since. The [GUI plan](../docs/plans/gui.md) holds the settings window's decisions.
- **A plan in flight** is the source of truth for its decisions and order of work. When work departs from it, record what changed and why in its Deviations section, in the same commit.
- **Cutting a release:** [packaging/README.md](../packaging/README.md#releasing) § Releasing. The bump runs locally (`just release-bump`, merged as a `chore(release)` change), then a `v*` tag builds the signed packages and the Flatpak bundle. The release-PR workflow runs only when started by hand, and its pull request gets no CI.
- **TisVlay** ([github.com/TisVlay/TisVlay](https://github.com/TisVlay/TisVlay), usually checked out at `~/ws/lgtv/orlgtv`) is the template for tooling, lint policy, CI, docs layout, release flow and code conventions. Stay aligned with it wherever that makes sense, so an improvement in one project carries to the other: copy from it and trim, don't re-derive or restyle, and name the TisVlay commit copied from in the commit message. Its `.claude/CLAUDE.md`, `docs/conventions.md`, `docs/build.md` and `docs/testing.md` say how things are done there.
- **The legacy version** (0.4.0) is at the `v0.4.0` tag; there is no legacy branch on GitHub, though a local `legacy/0.4` worktree may have the tag checked out. It is a reference for what users could do, not a compatibility target and not a design to follow. Build it from a `git worktree`; it carries its own flake.

## How changes land

Anything beyond a small fix follows a plan in `docs/plans/` ([convention](../docs/plans/README.md)). Plan revisions are committed as they are made, so they read as diffs. The [contributing guide](../.github/CONTRIBUTING.md) has the same for contributors.

## Working rules

- Commit coherent checkpoints with [Conventional Commits](https://www.conventionalcommits.org/) subjects. No `Co-Authored-By` trailer. Never amend or force-push; fixes are new commits.
- Run `prek run -a` before committing; it runs every gate. Outside the dev shell, prefix project commands with `nix develop -c`. For a docs-only change, `prek run -a --skip build --skip clippy --skip doc --skip test`.
- No backward compatibility with 0.4.0: no config migration, no CLI aliases, no shims.
- No plan step or spike numbers in code comments or durable docs; they go stale.
- The justfile and the workflows follow TisVlay, bash included: sharing patterns between the two projects is worth more than a different shell here. No standalone script files for tooling; logic that outgrows a recipe becomes a Rust binary. The maintainer's own shell is fish, so a command suggested for them to type should work there.
- Ask before launching agents.
- Stop for the maintainer's review each time a spike finding is written.
- A new timeout or grace period is a design smell: look for the state or event that makes it unnecessary, and ask if none does.
- American English. Markdown isn't hard-wrapped: one paragraph per line.

## Terms

One word per thing, in code, docs and messages. The table is in [the architecture](../docs/architecture.md#terms). The ones most often got wrong: a physical controller is a *pad*, never a "controller" or "device" outside crate names; the system service that hides pads is the *hiding service*, and *assist* is the helping player's pad. A setup *holds* a Steam Controller by its open raw node, which is neither *hiding* the pad nor a setup *held* for a missing pad.

@../docs/conventions.md

## Translations

The settings window and the tray are wired for gettext (`@tr()` in Slint, `gettext()` in the window's Rust, the tray's own `i18n::gettext`); only English ships. After changing a string either shows, run `just i18n-extract` and commit both templates; `just i18n-check` compares them without writing. It runs as a commit hook and not in CI, whose gettext can't read Rust, so the hook is the only check of the window's template. The tray takes its locale before any thread exists, which is why its `service::main` is `unsafe`: nothing may start a thread ahead of it. `just i18n-pseudo` and `just i18n-pseudo-tray` show the window and the tray in a made-up language, to find what isn't wrapped or doesn't fit. [docs/i18n.md](../docs/i18n.md) has the rest.

## Tasks and commands (`just`)

All project commands live in the `justfile` at the repo root: prek hooks, editor tasks and CI dispatch through it, and a prek hook's id is the recipe it runs. Run `just` to list the recipes. Every tool a recipe calls comes from the flake's dev shell. A recipe, hook, workflow or tool is added in the commit that first gives it something to do. `just check` runs every gate, the validation of the metainfo and the desktop entry among them; [docs/build.md](../docs/build.md#gates) has the table. `just flatpak-sources`, `flatpak-build` and `flatpak-bundle` build the Flatpak; CI and the release run them in the flake's smaller `flatpak` shell (`nix develop .#flatpak`).

The dev stack's recipes (`hider-dev`, `daemon-start`, `tray-start`, `gui-start`, `cli`, `stop-all`) are in the [contributing guide's Setup](../.github/CONTRIBUTING.md#setup). The dev daemon keeps its files under `target/` but uses an installed daemon's socket, so an installed one is stopped first.

After a `flake.nix` change, run `direnv reload` before relying on the shell.

## CI and tests

- **A draft runs only the fast checks.** A push made while a pull request is a draft skips the tests, coverage, packages and Flatpak; marking it ready starts the full run, so mark it ready before reading CI as a verdict ([build.md § CI](../docs/build.md#ci)).
- **A red `codecov/patch` blocks a merge for the maintainer,** though `CI result` is the only required check. Cover the change's own lines, or say which can't be reached and why.
- **The Steam Controller tests need a kernel whose `hid-steam` knows the pad** (Linux 7.3 or later) and skip without it, even where fake pads are required, so CI's runner doesn't run them and the code only they reach counts as uncovered there ([testing.md § Fake pads](../docs/testing.md#fake-pads)).
- **Runners whose kernel built `hid-playstation` without rumble** skip a virtual DualSense's rumble and say so ([concern](../docs/concerns/playstation-driver-without-rumble.md)).
- **Tests that make pads** skip where uinput or uhid isn't writable. The Steam Controller tests also skip while Steam runs, and a program built on SDL3 or a Chromium browser with a page that asks for pads takes a fake's gamepad mid-test, so close those first; the fakes are marked, so a daemon in use ignores them. The VM checks (`just vm <name>`, KVM) run as root and never skip ([testing.md](../docs/testing.md)).
