# A runtime crate, and one snapshot for every client

## State

- **Status:** planned with the maintainer on 2026-12-24, by question and answer; the decisions below are theirs but where one is marked open. Nothing is built.
- **Branch:** `refactor/runtime-crate`, from `main` as of [#150](https://github.com/CtrlAssist/CtrlAssist/pull/150)'s merge.
- **Next action:** the maintainer's reading of this, and their word on the two under [Open questions](#open-questions); then step 1.

## Goal

The tray, the settings window, the terminal interface and the bundle's library depend on the daemon's crate for a handful of small things: the logging every service starts with, the write that survives a crash, the user's directories, the session bus name a daemon is found and started by, and since #150 the reader of a host report. That one dependency brings the whole daemon into each of their builds: the routing model, the hiding service's client, PipeWire, Opus, the store. None of them uses any of it.

The first half of this plan moves those five things into a crate of their own, `ctrlassist-runtime`, each behind a feature, so that a client links what it calls and the dependency graph says what each program can do. [The idea](../ideas/runtime-crate.md) has waited for it since the tray was built.

The second half takes what the clients each wrote for themselves and could share. Three of them read the mirror into a type of their own, and two have the same function for a pad's tag. Both go into the SDK, where the clients' other helpers already are.

## Why now

- **The bundle's library is the fifth user,** and the first that is a library: `ctrlassist-diagnostic` links the daemon for one function, so whatever links it links the daemon too.
- **The diagnostics plan said this comes next,** and put the host report's reader in the daemon only until it did.
- **Nothing else is in the way.** The SDK's names settled in #149, and no other plan in flight touches these modules.

## What is there now

What each crate takes from `ctrlassist-daemon` outside its tests:

| Crate | Takes |
|---|---|
| `ctrlassist-tray` | `logging::init`, `durable::write`, `default_config_dir`, `NoUserDirectory`, `given_or`, `bus::{take, Taken, ask}` |
| `ctrlassist-gui-app` | `logging::init`, `durable::write`, `default_config_dir`, `NoUserDirectory`, `given_or`, `default_hider_socket`, `bus` |
| `ctrlassist-tui` | `bus` |
| `ctrlassist-cli` | `given_or`, `bus::ask`, and `service::{main, Args}`, which is the daemon itself |
| `ctrlassist-diagnostic` | `host::read` |

Their tests take more: `Daemon` and `Paths`, to start a daemon in the test's own process. That stays, as a dev-dependency.

The modules, all in `crates/ctrlassist-daemon/src`:

| Module | Lines | Needs |
|---|---|---|
| `logging.rs` | 170 | `tracing-subscriber`, `tracing-journald`, `tracing-log`, `anyhow` |
| `durable.rs` | 75 | the standard library |
| the directories and `given_or`, in `lib.rs` | about 100 | the standard library; `default_hider_socket` reads a constant of the hiding service's crate |
| `bus.rs` | 372 | `zbus`, `tokio`, the protocol crate |
| `host.rs`, `sessions.rs` | 399 | the protocol crate, the device crate, `rustix`, and systemd's login library, which `seat.rs` links too |

The clients' own copies:

- **The mirror read at one moment** is the terminal interface's `View` (`view.rs`), the tray's `View` (`state.rs`) and the window's `Snapshot` (`state.rs`). All three hold whether the mirror is hydrated, the pads, the profiles, the setups and a preset's fields. The tray's and the terminal interface's also hold the daemon's state whole, whether it is there and a version it can't talk to; the window's holds a presence of three states and the daemon's state field by field, with the tray's presence, version and settings beside. The tray's counts the daemon's lifetimes and the terminal interface's says whether the presence is known.
- **A pad's tag,** the last five characters of what a pad is known by when that is its own, is `tag_of` in the window's `pads.rs` and in the terminal interface's `view.rs`, the same eight lines.

## Decisions

- **`ctrlassist-runtime` holds what the services share by linking:** the logging, the durable write, the directories and `given_or`, the bus name, and the host report's reader. `Paths` stays in the daemon, describing a daemon.
- **A feature per module, none by default,** as TisVlay's runtime crate has it, so the two stay comparable and a program builds only what it calls:

  | Feature | Module | Turned on by |
  |---|---|---|
  | `logging` | `logging` | the daemon, the tray, the window |
  | `fs` | `durable` | the daemon, the tray, the window |
  | `dirs` | the directories, `NoUserDirectory`, `given_or` | the daemon, the tray, the window, the command |
  | `bus` | `bus` | the daemon, the tray, the window, the terminal interface, the command |
  | `host` | `host`, `sessions` | the daemon, the bundle's library |

- **The host report's reader moves in behind `host`,** which brings the device crate and the login library. So the tray and the terminal interface stop linking the device crate, and the window and the command keep it through the bundle's library, for the one thing they use it for.
- **The daemon uses the runtime crate and doesn't keep the modules under its own name.** No re-export stands in for a moved module: each caller names the new crate, this project keeping no shims.
- **The names move as they are,** but for what [the naming rules](../conventions.md#names) ask of new code in a crate that is new: the modules are `logging`, `fs`, `dirs`, `bus` and `host`, after their features, and what is in them keeps its name.
- **The clients' shared snapshot and the tag go in the SDK,** not in a `client` module of the runtime crate as TisVlay has one. The SDK here already holds what TisVlay keeps there: `lanes` is its coalescer and `picks` its reconciler. And [the Terms](../architecture.md#terms) already say what a snapshot is: all a client has mirrored at one moment.
  - `DaemonClient::snapshot()` returns a `Snapshot`: whether the mirror is hydrated, the daemon's state, the pads, the profiles and the setups, read together.
  - `Pad::tag()` in the protocol crate is the tag.
  - Each client's own type keeps what only it has, the tray's lifetime count and the window's presence among it, around a `Snapshot`.
- **Two pull requests under this one plan,** the moves first. The second changes three clients' state code, and a problem there shouldn't hold up the first.

## Steps

Each step is a commit that passes `prek run -a`. The tests that make pads run in CI.

The first pull request, the runtime crate:

1. **The crate, with `logging` and `fs`.** `crates/ctrlassist-runtime`, its two modules moved with their tests, and the daemon, the tray and the window calling it. Verified by the moved tests and each caller's own.
2. **`dirs`.** The directories, `NoUserDirectory` and `given_or`, with the command calling it too. Verified by the command's tests of a missing runtime directory, which read these errors' text.
3. **`bus`.** With the terminal interface calling it, which then depends on the daemon for its tests alone. Verified by the tray's and the window's tests of a name taken and a daemon asked for.
4. **`host`.** The reader and the sessions, with the daemon's rpc and the bundle's library calling it. Verified by the reader's own tests, the rpc's test over a live daemon, and the command's `diagnostics` tests.
5. **The dependency moves to the tests.** `ctrlassist-daemon` becomes a dev-dependency of the tray, the window, the terminal interface and the bundle's library. Verified by `cargo tree` for each: the window's has no PipeWire, Opus or hiding client; the tray's and the terminal interface's have no device crate either. The architecture's crates table, the project's structure list and the idea doc follow in this commit.

The second pull request, the snapshot:

6. **`Snapshot` and `Pad::tag`,** in the SDK and the protocol crate, with tests: a snapshot of a live daemon holds what each list read holds, and a tag is empty for a pad known only by its model.
7. **The terminal interface on them,** its `View` around a `Snapshot` and its `tag_of` gone.
8. **The window on them,** likewise.
9. **The tray on the snapshot.** It has no tag.
10. **The plan retired,** with what lasts in the architecture and the idea doc removed or cut down to what is left.

No step changes what a program does, so none needs a look on a screen. What is owed on hardware is none.

## Not in it

- **A shared type for all a client shows.** The three clients' types stay three: only what they have in common is shared.
- **`Paths`, the daemon's `service` and anything else of the daemon's own.**
- **The command's dependency on the daemon,** which it runs: `ctrlassist service daemon` is the daemon.
- **A Flatpak of the window alone,** which this makes possible to think about and doesn't attempt.

## Open questions

- **Where the hiding service's socket path lives.** `default_hider_socket` reads `ctrlassist_hider::SOCKET_PATH`, so moving it as it is would have the runtime crate, and so the window, depend on the hiding service's crate. Proposed: the constant moves to the protocol crate, which the hiding service doesn't use today and would for this one word; or it stays in the hiding service's crate and `dirs` repeats it, with a test in the daemon that the two agree. The second adds no dependency to a program that runs as root.
- **Whether a preset's fields belong in `Snapshot`.** All three clients hold them, but they are asked for by an rpc and aren't mirrored, so a read of the mirror can't fill them. Proposed: they stay beside the snapshot in each client, as they are.

## Deviations

None yet.
