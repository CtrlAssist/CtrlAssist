# CtrlAssist - controller assist for gaming on Linux (Rust)

## Project overview

CtrlAssist lets several physical game controllers act as one virtual controller, or one as several, so a second person can help someone play. It reads pads through the Linux input subsystem, routes their events through a graph, and writes the result to virtual pads that games read instead.

The rewrite on the TisVlay template merged as 0.5.0. [docs/architecture.md](../docs/architecture.md) is the design; what has not been tried or reviewed is under [docs/concerns/](../docs/concerns/README.md), and work in flight is under [docs/plans/](../docs/plans/README.md).

## Current structure

```
Cargo.toml                    # workspace root: one version, the lint table, the profiles
justfile, prek.toml           # every project command, and the commit hooks that run them
flake.nix, rust-toolchain.toml # the dev shell every tool comes from, and the toolchain
crates/
  ctrlassist/                 # the client SDK
  ctrlassist-bridge/          # how a client that can't open a zenoh session, a page in a
                              # browser, reaches the daemon through one that can
  ctrlassist-core/            # the routing model; no dependencies
  ctrlassist-cli/             # the ctrlassist binary: `service daemon`, `service tray`, `service web`, `status`,
                              # `diagnostics`, `pads`, `identities`, `identify`, `forget`, `profile`,
                              # `start`, `stop`, `reload`, `select`, `setups`, `tui`;
                              # shell completions
  ctrlassist-daemon/          # the control side, and the setups' audio (audio/)
  ctrlassist-device/          # the kernel side: pads, virtual pads, the input thread,
                              # a Steam Controller through its raw node (steam/), and
                              # what is known of Moonshine, a game-streaming host
                              # (moonshine.rs)
  ctrlassist-diagnostic/      # the diagnostic bundle, made alike by the window and the command
  ctrlassist-docgen/          # writes the user guide's generated pages
  ctrlassist-gui/             # the settings window's compiled Slint UI (ui/*.slint;
                              # lib name ctrlassist_gui_ui)
  ctrlassist-gui-app/         # the code that drives the window, its tests and the
                              # ctrlassist-gui binary (lib name ctrlassist_gui); built
                              # for a browser too, as the web service's page (platform/)
  ctrlassist-hider/           # the hiding service: its library and its binary
  ctrlassist-icons/           # freedesktop icon-theme lookup
  ctrlassist-protocol/        # what the daemon and its clients agree on
  ctrlassist-runtime/         # what the services share by linking, a feature each: logging,
                              # durable writes, the user's directories, the bus name, the
                              # host report's reader
  ctrlassist-tray/            # the system tray, with a gettext domain of its own
  ctrlassist-tui/             # the terminal interface, `ctrlassist tui`
  ctrlassist-web/             # the web service: the page's files and the bridge, on a loopback port
  ctrlassist-web-page/        # the page a browser runs: the settings window on a canvas
  ctrlassist-test/            # fake pads, the ctrlassist-fixture binary the VM checks
                              # drive, ctrlassist-bench and ctrlassist-sdl-probe
docs/
  architecture.md             # the design, and what the platform was observed to do
  build.md                    # gates, toolchain, lint policy, CI, dependency review triggers
  testing.md                  # the test layers, the fake pads, the VM checks
  i18n.md                     # the settings window's and the tray's translations
  diagnostics.md              # the bundle for a bug report, which the window's About pane copies
                              # and `ctrlassist diagnostics` prints
  conventions.md              # code conventions (imported below)
  book/                       # the user guide, an mdBook; src/generated is written by
                              # `just docs-gen`, and README.md has its rules
  plans/                      # the plans in flight, one file each
  concerns/, ideas/           # one doc per item; each README.md is its index
  gui/, kde/                  # the settings window's theme, key navigation and help, and
                              # what KDE was seen to do when it is launched
  screenshots/, artwork/      # LFS-tracked pictures: the window's (`just
                              # docs-screenshots`), the tray's (`just docs-tray-shots`),
                              # the banner and the icon
packaging/                    # README.md says what a package installs, and how to release
  nix/                        # the Nix package, the NixOS module, the VM checks
                              # (test-*.nix) and the pinned tools; its README lists them
  systemd/                    # the units, the session bus service files that start
                              # the window, the daemon and the tray, and the real-time drop-in
  freedesktop/                # the settings window's desktop entry and its metainfo
  flatpak/                    # the Flatpak's manifest: experimental, and AI-written, so
                              # never for Flathub
  udev/                       # two rules: the seat user's access to uinput, uhid and a
                              # Steam Controller's raw node, and what the hiding
                              # service's group may do
  sysusers/                   # the hiding service's user and group
  scripts/, modules-load/     # what the deb, rpm and Arch packages run at install and
                              # removal, and the modules they have loaded at boot
  licensing/                  # deny.toml, about.toml and its template, and NOTICE
.config/                      # the tools' own settings: nextest, clippy, typos, tombi,
                              # actionlint, release-plz, Read the Docs
.cargo/config.toml            # cargo's settings for the workspace
.github/                      # the workflows, the contributing guide, the security
                              # policy and the issue forms
.vscode/tasks.json            # editor tasks that start, stop and restart the dev stack
.claude/CLAUDE.md             # this file
.claude/slint.md              # Slint and its MCP server: what was learned building the
                              # window, TisVlay's notes; read before working on ui/*.slint
.mcp.json                     # the window's Slint MCP server, which `just gui-start` opens
```


What each crate holds is in [the architecture's Crates table](../docs/architecture.md#crates).

## References

- **The plans in flight** are listed in [docs/plans/README.md](../docs/plans/README.md); a plan can stay listed after its code merges, held open by what it owes (looks on a screen, a real pad). Each plan's State says where it stands and what is next, as of its last commit: check it against `git log origin/main`, since a State written on a branch can lag what has merged since. The settings window's decisions are in [docs/gui/](../docs/gui/) and the architecture's sections on the tray, the control plane and a pad's state.
- **A plan in flight** is the source of truth for its decisions and order of work. When work departs from it, record what changed and why in its Deviations section, in the same commit.
- **Cutting a release:** [packaging/README.md](../packaging/README.md#releasing) § Releasing. The bump runs locally (`just release-bump`): the release-PR workflow's pull request gets no CI.
- **TisVlay** ([github.com/TisVlay/TisVlay](https://github.com/TisVlay/TisVlay), usually checked out at `~/ws/lgtv/orlgtv`) is the template for tooling, lint policy, CI, docs layout, release flow and code conventions. Stay aligned with it wherever that makes sense, so an improvement in one project carries to the other: copy from it and trim, don't re-derive or restyle, and name the TisVlay commit copied from in the commit message. Its `.claude/CLAUDE.md`, `docs/conventions.md`, `docs/build.md` and `docs/testing.md` say how things are done there. The SDK's and the protocol crate's names here lead TisVlay's since [conventions § Names](../docs/conventions.md#names): carry them there, don't copy its older ones back.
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

The settings window, the tray and the SDK's interface model (`ctrlassist::interface`) are wired for gettext; only English ships. After changing a string any of them shows, run `just i18n-extract` and commit the templates: the commit hook is the only check of the window's, CI not running it. Nothing may start a thread ahead of the tray's `service::main`, which takes its locale first and is `unsafe` for it. [docs/i18n.md](../docs/i18n.md) has the rest.

## Tasks and commands (`just`)

All project commands live in the `justfile` at the repo root: prek hooks, editor tasks and CI dispatch through it, and a prek hook's id is the recipe it runs. Run `just` to list the recipes. Every tool a recipe calls comes from the flake's dev shell. A recipe, hook, workflow or tool is added in the commit that first gives it something to do. `just check` runs every gate, the validation of the metainfo and the desktop entry among them; [docs/build.md](../docs/build.md#gates) has the table. The Flatpak's recipes are in [packaging/README.md](../packaging/README.md#flatpak).

The dev stack's recipes (`hider-dev`, `daemon-start`, `tray-start`, `gui-start`, `cli`, `stop-all`) are in the [contributing guide's Setup](../.github/CONTRIBUTING.md#setup). The dev daemon uses an installed daemon's socket, so an installed one is stopped first.

After a `flake.nix` change, run `direnv reload` before relying on the shell.

## CI and tests

- **A draft runs only the fast checks.** A push made while a pull request is a draft skips the tests, coverage, packages and Flatpak; marking it ready starts the full run, so mark it ready before reading CI as a verdict ([build.md § CI](../docs/build.md#ci)).
- **A red `codecov/patch` blocks a merge for the maintainer,** though `CI result` is the only required check. Cover the change's own lines, or say which can't be reached and why.
- **CI's runner doesn't run the Steam Controller tests,** its kernel being older than their driver, so the code only they reach counts as uncovered there.
- **Close Steam, programs built on SDL3 and Chromium browsers before tests that make pads:** each takes a fake's gamepad mid-test. A test that can't run where it is skips and says why, or fails where fake pads are required, as in CI; the VM checks (`just vm <name>`, KVM) never skip. [testing.md § Fake pads](../docs/testing.md#fake-pads) has every case.
