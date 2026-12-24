# Conventional names in the SDK

## State

- **Status:** proposed. Nothing is renamed yet.
- **Branch:** `docs/sdk-naming`, stacked on `feat/client-presence` ([#147](https://github.com/CtrlAssist/CtrlAssist/pull/147)), whose names it lists. The renames land after #147 merges, as one pull request of their own.
- **Next action:** the maintainer's revision of the convention, the rename tables and the open questions below.

## Goal

Rename what the SDK's connection layer calls things, so that someone who knows Rust and zenoh can read it without learning a vocabulary first, and write down the rule so new code follows it. No behavior changes.

## Why

The layer that keeps a client connected to the daemon was added in #147. TisVlay's SDK, which this one mirrors, has no such layer, so there was nothing to copy and its names were coined as the code was written: participles for types (`Linked`, `Subscribed`, `Ending`), bare adjectives and adverbs (`Each`, `Current`, `soon`, `now`), and constructors that are single prepositions (`Link::on`, `Subscribed::to`, `Appearing::of`, `TrayClient::beside`). Three review rounds each asked for some of them to be explained or changed.

One of them also collides with zenoh. A zenoh *link* is one socket connection inside a transport, and since #147 the SDK listens to zenoh's link events in the same file where `Link` means something else: the object that opens a new session for each daemon lifetime.

The public API inherited from TisVlay (`connect`, `with_session`, `is_available`, `list_pads`, `start_setup`) is already conventional. This plan is about what was added on top of it.

## The convention

These are the rules proposed for `docs/conventions.md`, written so TisVlay can take the same text.

- **A type is named for the thing it is, as a noun.** `DaemonSession`, not `Linked`. A state enum is named for what it is the state of, and its variants for the states: `ConnectionState::{Connecting, NoDaemon, Connected}`.
- **Where a type or function wraps something of zenoh's, it uses zenoh's word.** Session, liveliness token, subscriber, queryable, declare and undeclare, put and delete, link and transport. A word zenoh uses is not reused for something else.
- **Constructors and conversions follow the [Rust API Guidelines](https://rust-lang.github.io/api-guidelines/naming.html).** `new` for the plain constructor, `connect` or `open` for one that reaches something, `from_*` and `with_*` for the rest; `as_*`, `to_*` and `into_*` for conversions. A constructor is never a lone preposition.
- **A method that returns a `bool` starts with `is_` or `has_`. An async method that waits for a condition starts with `wait_`.** `wait_until_gone`, not `until_gone` or `gone`.
- **A function is named for what it does, with a verb.** `open_next_session`, not `next`.
- **Rustdoc opens with one sentence that says what the item is or does, in the present tense, using the names above.** Why it is so, and what zenoh does underneath, follow in later paragraphs.

What the convention leaves alone:

- The Terms table still decides which word names a thing across code, docs and messages. This plan changes one of its rows.
- Names that are already nouns or verbs of the usual form are kept even where another would also do.

## Renames

### The connection (`crates/ctrlassist/src/link.rs` and `link/`)

| Now | Proposed | Note |
|---|---|---|
| module `link`, files `link.rs`, `link/opening.rs`, `link/appearing.rs` | module `connection`, files `connection.rs`, `connection/open.rs`, `connection/socket.rs` | |
| `Link` | `Connection` | Frees "link" for zenoh's meaning. See the open question on the word. |
| `Link::following(socket)` | `Connection::connect(socket)` | |
| `Link::on(session)` | `Connection::from_session(session)` | Matches the public `with_session`. |
| `Link::sessions()` | `Connection::subscribe()` | Returns a `watch::Receiver`, as `watch::Sender::subscribe` does. |
| `Link::now()` | `Connection::session()` | |
| `Link::soon()` | `Connection::wait_session()` | |
| `Link::on_each(declare)` | `Connection::declare_per_session(declare)` | |
| `Each` | `PerSession` | |
| `Current::{Looking, Nobody, Linked}` | `ConnectionState::{Connecting, NoDaemon, Connected}` | |
| `Current::linked()` | `ConnectionState::session()` | |
| `Linked` | `DaemonSession` | The zenoh session, its rpc caller and its liveliness tokens. |
| `Linked::has(service)` | `DaemonSession::has_token(service)` | |
| `Linked::until_gone(service)` | `DaemonSession::wait_until_gone(service)` | |
| `Linked::until_link_lost()` | `DaemonSession::wait_link_lost()` | |
| `Tokens::{Asking, Whole, Over}` | `LivelinessTokens::{Pending, Complete, Closed}` | |
| `Tokens::of(service)` | `LivelinessTokens::of_service(service)` | |
| `Tokens::hear(edge)`, `answered(set)`, `end()` | `apply(change)`, `complete(set)`, `close()` | |
| `Edge::{Came, Went}` | `TokenChange { kind: SampleKind, key }` | zenoh's own `Put` and `Delete`. |
| free `changed(tokens)`, `over(tokens)` | `wait_changed(tokens)`, `wait_closed(tokens)` | |
| `is_token_of(service, key)` | kept | |
| `Subscribed`, `Subscribed::to(session)` | `TokenSubscription`, `TokenSubscription::declare(session)` | |
| `Subscribed::linked(session)` | `TokenSubscription::into_session(session)` | |
| `Ending` | `CloseOnDrop` | |
| `until_let_go(tokens, appearing)` | `wait_until_released(tokens, socket)` | |
| `follow(opener, appearing, current)` | `run(opener, socket, state)` | The connection's task. |

### Opening a session (`link/opening.rs`)

| Now | Proposed |
|---|---|
| `Opener` | `OpenSession` (trait) |
| `Opener::at_once()` | `OpenSession::try_open()` |
| `Opener::trying()` | `OpenSession::open_retrying()` |
| `Tried::{Opened, Nobody, Unanswered}` | `OpenOutcome::{Opened, NoListener, Unresponsive}` |
| `SessionOpener`, `SessionOpener::on(socket)` | `ZenohOpener`, `ZenohOpener::new(socket)` |
| `on_own_thread(work)` | `run_on_thread(work)` |
| `next_session(...)` | `open_next_session(...)` |
| `File::{NotMade, Made, Unheard}` | `SocketFile::{Absent, Created, Unwatched}` |
| `bootstrap::client_config_trying` | `bootstrap::client_config_retrying` |

### Watching for the socket (`link/appearing.rs`, `ctrlassist-protocol/src/socket_watch.rs`)

| Now | Proposed |
|---|---|
| `Appears` (trait), `appeared()` | `WatchSocket` (trait), `wait_created()` |
| `Appearing`, `Appearing::of(socket)` | `SocketWatcher`, `SocketWatcher::new(socket)` |
| protocol `Watched` | `SocketWatch` |
| protocol `Watched::is_placed()` | `SocketWatch::is_active()` |
| protocol `Heard` | `WatchEvents` |
| daemon's `SocketWatch` (the thread around the protocol's watch) | `HiderSocketWatch` |

### Presence, mirrors and tasks

| Now | Proposed | Note |
|---|---|---|
| `Announcement` | kept | A noun, and public. |
| `Announcement::on(session, kind)` | `Announcement::declare(session, kind)` | Public; the tray calls it. |
| `Announcement::on_each(link, kind)` | `Announcement::declare_per_session(connection, kind)` | |
| `Said::{On, OnEach}` | `Declared::{Once, PerSession}` | |
| `Clients::listed()` | `Clients::list()` | |
| `Task::end()`, `Task::stopped()` | `Task::abort()`, `Task::wait_stopped()` | `abort` is tokio's word for it. |

### The public API

These are breaking changes to the SDK, which is unreleased in this form until #147 ships.

| Now | Proposed | Note |
|---|---|---|
| `TrayClient::beside(&daemon)` | `TrayClient::with_daemon(&daemon)` | New in #147. |
| `DaemonClient::token_present()` | `DaemonClient::is_token_present()` | New in #147. |
| `presence_known()` on both clients | `wait_presence_known()` | Inherited from TisVlay; see the open question. |

## The Terms table

The *link* row becomes:

| Term | Meaning |
|---|---|
| connection | What a client reaches the daemon by, for as long as the client lives: it waits for a daemon and has a session whenever one is there. |

*session* keeps its row, with "A client's link" reworded. Where the docs say "link" for the client's connection (`docs/architecture.md`, the SDK's README, the user guide's troubleshooting page), they say "connection"; where they mean zenoh's link, as in "A router and its clients", they keep it.

## Rustdoc

The SDK's docs are reworded item by item to the convention's last rule. For example, on what is now `Link::soon`:

Before:

> The session there is, and none where nobody is listening. While that isn't found out yet it is waited for, for as long as a call gives a service to be found in: a session being opened to a daemon that is slow to let it in is zenoh's to give up on.

After:

> Returns the current session, waiting up to `MATCHING_DEADLINE` while the connection is still `Connecting`. Returns `None` if no daemon is listening, or if the wait ends first.
>
> The wait covers a daemon that accepts the socket connection but is slow to admit the zenoh session.

This covers the modules in the tables above and the public items in `lib.rs`. Docs elsewhere in the project are not in this plan.

## Not in it

- **Any change in behavior.** Each commit is a rename or a rewording, and the tests change only in the names they use.
- **The modules inherited from TisVlay** (`lifetime.rs`, `handshake.rs`, `mirror.rs`, `lanes.rs`, `picks.rs`). Their internal names (`Known`, `Settled`, `Tracked`, `Pumps`, `Picks`) have the same habit, but they match TisVlay's today; renaming them here first would move the two projects apart. They are for the backport to decide.
- **The prose of plans, concerns, the architecture and commit messages** beyond the word "link".

## Steps

Each step is one commit that passes `prek run -a`.

1. Add the convention to `docs/conventions.md`.
2. Rename the Terms row and reword the docs that use it.
3. Rename the module and its files, with no other change, so the moves show as moves.
4. Rename the connection's types and methods (the first table).
5. Rename opening a session and watching for the socket (the second and third tables), the protocol's and the daemon's among them.
6. Rename presence, tasks and the public API (the fourth and fifth tables), with the callers in the tray, the window, the TUI and the CLI.
7. Reword the rustdoc.
8. Regenerate what is generated (`just docs-gen`, `just i18n-extract` if a shown string moved) and retire this plan into `docs/conventions.md`.

Verified by the gates and the full test suite on CI. Since nothing behaves differently, a failing test means a rename was wrong.

## Backport to TisVlay

TisVlay would take the convention's text into its own `docs/conventions.md`, then the connection layer itself if it moves its clients to one client-mode session as #147 did here. The inherited modules left out above would be renamed there and here in the same pass, so the two SDKs stay line-for-line comparable.

## Open questions

- **The word for `Link`.** `Connection` is proposed. `DaemonConnection` is more specific but long in signatures; `Reconnector` describes the mechanism and not the thing.
- **`presence_known()` to `wait_presence_known()`.** It is public in both projects. Renaming it here alone diverges from TisVlay until the backport; leaving it is one inherited exception to the `wait_` rule.
- **`Edge` as zenoh's `SampleKind` with a key.** It ties an internal type to zenoh's enum, which is the point of the rule, but `Came` and `Went` read more easily in the token logic.
- **Whether the inherited modules wait for the backport,** as proposed, or are renamed here now.

## Deviations

None yet.
