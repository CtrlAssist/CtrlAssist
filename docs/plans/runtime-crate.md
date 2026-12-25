# A runtime crate, and one snapshot for every client

## State

- **Status:** planned with the maintainer on 2026-12-24, by question and answer; the decisions below are theirs. Steps 1 to 6, the first pull request, are built: the crate, with `logging`, `fs`, `dirs`, `bus` and `host`; the daemon saying where it reaches the hiding service; and the daemon's crate a dev-dependency of the tray, the window and the terminal interface, and gone from the bundle's library. The tray and the terminal interface link no daemon, device crate, hiding client, PipeWire or Opus; the window links the device crate alone of those, through the bundle's library.
- **Branch:** `refactor/runtime-crate`, from `main` as of [#150](https://github.com/CtrlAssist/CtrlAssist/pull/150)'s merge.
- **Next action:** for the first pull request, [#151](https://github.com/CtrlAssist/CtrlAssist/pull/151), the maintainer's look at the About pane's Hiding row and the merge. The second is on `refactor/client-snapshot`, stacked on the first at the maintainer's word: steps 7 to 11 are built and open as [#154](https://github.com/CtrlAssist/CtrlAssist/pull/154), based on the first's branch, so CI runs on it only once the first has merged and it is retargeted to `main`. What is left is step 12, this plan retired, which waits for the first pull request to merge and for the look it owes, the first pull request, which is open as a draft.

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
| the directories and `given_or`, in `lib.rs` | about 100 | the standard library; `default_hider_socket` reads a constant of the hiding service's crate, and stays |
| `bus.rs` | 372 | `zbus`, `tokio`, the protocol crate |
| `host.rs`, `sessions.rs` | 399 | the protocol crate, the device crate, `rustix`, and systemd's login library, which `seat.rs` links too |

The clients' own copies:

- **The mirror read at one moment** is the terminal interface's `View` (`view.rs`), the tray's `View` (`state.rs`) and the window's `Snapshot` (`state.rs`). All three hold whether the mirror is hydrated, the pads, the profiles, the setups and a preset's fields. The tray's and the terminal interface's also hold the daemon's state whole, whether it is there and a version it can't talk to; the window's holds a presence of three states and the daemon's state field by field, with the tray's presence, version and settings beside. The tray's counts the daemon's lifetimes and the terminal interface's says whether the presence is known.
- **A preset's fields** are asked for by each of the three in a loop of its own: cleared when the daemon isn't there, asked once of each daemon that comes, and asked again on a later turn if the daemon didn't say. The terminal interface asks off its loop and keeps why it was refused, to show it; the other two log it.
- **A pad's tag,** the last five characters of what a pad is known by when that is its own, is `tag_of` in the window's `pads.rs` and in the terminal interface's `view.rs`, the same eight lines.

## Decisions

- **`ctrlassist-runtime` holds what the services share by linking:** the logging, the durable write, the directories and `given_or`, the bus name, and the host report's reader. `Paths` stays in the daemon, describing a daemon.
- **A fact has one source.** Where moving something would have it stated twice, what needs it is changed to read it from who knows it. Two cases follow.
- **The daemon says where it reaches the hiding service.** The window prints that socket's path in its About pane and does nothing else with it, and prints the built-in default even for a daemon started with `--hider-socket`. The daemon's published state gains the path it uses, a required field beside the hiding mechanism and the service's version; the window shows that, and nothing with no daemon, as it says of the service's version that only the daemon can say. `default_hider_socket` and the constant behind it stay with the daemon and the hiding service, the only two that open the socket, and no client holds either.
- **The SDK asks for a preset's fields and keeps them,** once for each lifetime of the daemon, as it keeps the answer to the version check. A client reads them without a call, and its own loop for them goes. Nothing changes on the wire.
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
  - `DaemonClient::snapshot()` returns a `Snapshot`: whether the mirror is hydrated, the daemon's state, the pads, the profiles, the setups and a preset's fields, read together. It is all the SDK holds of the daemon at one moment, what it was sent and what it asked for itself, and the Terms' row for *snapshot* says so.
  - `Pad::tag()` in the protocol crate is the tag.
  - Each client's own type keeps what only it has, the tray's lifetime count and the window's presence among it, around a `Snapshot`.
- **Two pull requests under this one plan,** the moves first. The second changes three clients' state code, and a problem there shouldn't hold up the first.

## Steps

Each step is a commit that passes `prek run -a`. The tests that make pads run in CI.

The first pull request, the runtime crate:

1. **The crate, with `logging` and `fs`.** `crates/ctrlassist-runtime`, its two modules moved with their tests, and the daemon, the tray and the window calling it. Verified by the moved tests and each caller's own.
2. **`dirs`.** The directories, `NoUserDirectory` and `given_or`, with the command calling it too. Verified by the command's tests of a missing runtime directory, which read these errors' text.
3. **The daemon publishes the hiding service's socket.** The field in its state, and the window's About row reading it. The diagnostic bundle leaves the path out, as it takes the daemon's state field by field and carries no path but a node's. The architecture's account of the daemon's state follows. Verified by the daemon's test of its first state, with the default and with a socket given, and the window's `about_pane` tests with and without a daemon.
4. **`bus`.** With the terminal interface calling it, which then depends on the daemon for its tests alone. Verified by the tray's and the window's tests of a name taken and a daemon asked for.
5. **`host`.** The reader and the sessions, with the daemon's rpc and the bundle's library calling it. Verified by the reader's own tests, the rpc's test over a live daemon, and the command's `diagnostics` tests.
6. **The dependency moves to the tests.** `ctrlassist-daemon` becomes a dev-dependency of the tray, the window, the terminal interface and the bundle's library. Verified by `cargo tree` for each: the window's has no PipeWire, Opus or hiding client; the tray's and the terminal interface's have no device crate either. The architecture's crates table, the project's structure list and the idea doc follow in this commit.

The second pull request, the snapshot:

7. **The SDK keeps a preset's fields.** Asked once the version check has settled in each lifetime, cleared with the lifetime, and read by `DaemonClient::preset_form()`; `fetch_preset_form` stays for a caller that wants to ask. They are asked for before the mirror is called hydrated, so a client has them by the `Hydrated` event and no event is added; a request that is refused or unanswered is made again with the backoff the version check already has, so no duration is new; and `preset_form()` gives the fields or why there are none yet, the last error among the reasons, which the terminal interface shows as it does today. Verified by tests over a live daemon and a stand-in that refuses.
8. **`Snapshot` and `Pad::tag`,** in the SDK and the protocol crate, with tests: a snapshot of a live daemon holds what each list read holds, and a tag is empty for a pad known only by its model.
9. **The terminal interface on them,** its `View` around a `Snapshot`, and its `tag_of` and its asking for the fields gone. What it shows for fields that were refused changes with where the reason is kept, and is recorded here when it is built.
10. **The window on them,** likewise.
11. **The tray on the snapshot,** its asking for the fields gone. It has no tag.
12. **The plan retired,** with what lasts in the architecture and the idea doc removed or cut down to what is left.

One thing changes on a screen: the About pane's Hiding row shows the socket the daemon uses, and nothing with no daemon, which the maintainer looks at once. Nothing is owed on hardware.

## Not in it

- **A shared type for all a client shows.** The three clients' types stay three: only what they have in common is shared.
- **`Paths`, the daemon's `service` and anything else of the daemon's own.**
- **The command's dependency on the daemon,** which it runs: `ctrlassist service daemon` is the daemon.
- **A Flatpak of the window alone,** which this makes possible to think about and doesn't attempt.

## Answered

By the maintainer, 2026-12-24.

- **What moves:** all four of the logging, the durable write, the directories and the bus name.
- **The host report's reader:** into the runtime crate, behind a feature.
- **Features:** one per module, as TisVlay.
- **The clients' copies:** both the snapshot and the tag, after a survey of the three; in the SDK; as a second pull request.
- **The hiding service's socket path:** no second statement of it anywhere. The daemon publishes the one it uses.
- **A preset's fields:** kept by the SDK, so the snapshot has them; there by hydration, asked again with the version check's backoff, and with the last error kept for a client to show.

## Deviations

- **The terminal interface says a refusal of the fields once, with why, and that it is asked again,** where it said that `r` asks again: the SDK asks by itself, so a reload no longer has that to do. Its view was read in several reads, with a second look to catch a daemon that went between them; it is one snapshot now, and one flag read again.
- **The window reads the daemon's own state through methods,** `hiding()`, `hider()`, `config()` and the rest, where its snapshot had a field for each: kept as fields beside the SDK's snapshot they would have said the same thing twice. Its tests build a daemon's state where they set a field.
- **`Snapshot` has the identities too,** which the tray and the window hold, and `Pad::tag_of` takes an id beside `Pad::tag`, the window tagging a pad it has only the id of.
- **A preset's fields have an event after all,** `StateEvent::PresetFormChanged`, where the maintainer first chose none and, shown the case, kept it on 2026-12-25: the first answer of a lifetime does come before hydration, but a refusal answered later, and the fields cleared as a daemon goes, would otherwise reach no watcher. What is kept is a `PresetForm`: pending, served, or refused with why.
- **The daemon's crate left each client's dependencies as its last use went,** and not in one step at the end: the gate that finds a dependency only tests use fails the commit that leaves one behind.
- **The durable writes are `fs::write_durable` and `fs::remove_durable`,** where the plan had what is in a module keep its name: `fs::write` beside `std::fs::write` in one file reads as the wrong one. TisVlay's is `fs::write_atomic`.
