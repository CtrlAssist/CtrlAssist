# Conventional names in the SDK and the protocol

## State

- **Status:** built, and under review. The renames are done and the rustdoc of both crates is reworded. Nine rounds of reviewers, three in each of the first six, have read the change on 2026-12-24, at the maintainer's word; what each found and what was done of it is under Reviewed. The maintainer asked for rounds until one finds nothing serious, and that a job isn't left half done.
- **Branch:** `refactor/sdk-naming`, from `main` as of [#147](https://github.com/CtrlAssist/CtrlAssist/pull/147)'s merge on 2026-12-24. Open as [#148](https://github.com/CtrlAssist/CtrlAssist/pull/148), marked ready.
- **Passed here:** every gate but the tests; and of the tests the SDK's unit, client, presence and profile tests, the protocol's, the tray's, the window's, the terminal interface's unit tests, the command's of `status`, and every crate's doctests. Not run here: the tests that make pads, which CI runs.
- **Next action:** the branch laid down anew from `main` as a few commits that each build, and this plan retired in the last of them.
- **Decided on 2026-12-24,** by the maintainer: `Connection` for `Link`; the whole SDK crate and the protocol crate, the modules inherited from TisVlay among them, everything being unstable before 1.0; zenoh's `SampleKind` for a token's change; *version* for the number a build carries and *release* for a published one, with a Terms row each; Rust names only on the wire but for that word; one pull request after #147. What #147 itself added that said release (`Client.release`, the token's last segment, each client under `status`'s `clients`) says version there already, and so does `status`'s own line, its JSON's `version` and the two messages for a daemon on another version.

## Goal

Rename what the SDK and the protocol crate call things, so that someone who knows Rust and zenoh can read them without learning a vocabulary first, and write down the rule so new code follows it. No behavior changes.

## Why

The layer that keeps a client connected to the daemon was added in #147. TisVlay's SDK, which this one mirrors, has no such layer, so there was nothing to copy and its names were coined as the code was written: participles for types (`Linked`, `Subscribed`, `Ending`), bare adjectives and adverbs (`Each`, `Current`, `soon`, `now`), and constructors that are single prepositions (`Link::on`, `Subscribed::to`, `Appearing::of`, `TrayClient::beside`). Three review rounds each asked for some of them to be explained or changed.

One of them also collides with zenoh. A zenoh *link* is one socket connection inside a transport, and since #147 the SDK listens to zenoh's link events in the same file where `Link` means something else: the object that opens a new session for each daemon lifetime.

Most of the public API inherited from TisVlay (`connect`, `with_session`, `is_available`, `list_pads`, `start_setup`) is already conventional, and so are the names on the wire. The same habit shows in smaller measure in the inherited modules' internals and in the protocol crate, and the project uses two words, version and release, for one number. Nothing is stable before 1.0, so all of it is in this plan.

## The convention

The rules are in [`docs/conventions.md`](../conventions.md#names), as nine rounds of review left them. They are meant for TisVlay to take, with the words zenoh's are reserved for chosen again there, where *session* and *link* already name other things.

## Renames

### The connection (`crates/ctrlassist/src/link.rs` and `link/`)

| Was | Is | Note |
|---|---|---|
| module `link`, files `link.rs`, `link/opening.rs`, `link/appearing.rs` | module `connection`, files `connection.rs`, `connection/open.rs`, `connection/socket.rs` | |
| `Link` | `Connection` | Frees "link" for zenoh's meaning. |
| `Link::following(socket)` | `Connection::connect(socket)` | |
| `Link::on(session)` | `Connection::with_session(session)` | As the public `with_session`. |
| `Link::sessions()` | `Connection::subscribe()` | Returns a `watch::Receiver`, as `watch::Sender::subscribe` does. |
| `Link::now()` | `Connection::session()` | |
| `Link::soon()` | `Connection::wait_session()` | |
| `Link::on_each(declare)` | `Connection::declare_per_session(declare)` | |
| `Each` | `PerSessionHandle` | |
| `Current::{Looking, Nobody, Linked}` | `ConnectionState::{Connecting, NoDaemon, Connected}` | |
| `Current::linked()` | `ConnectionState::session()` | |
| `Linked` | `DaemonSession` | The zenoh session, its rpc caller and its liveliness tokens. |
| `Linked::has(service)` | `DaemonSession::has_token(service)` | |
| `Linked::until_gone(service)` | `DaemonSession::wait_gone(service)` | |
| `Linked::until_link_lost()` | `DaemonSession::wait_link_lost()` | |
| `Tokens::{Asking, Whole, Over}` | `LivelinessTokens::{Pending, Complete, Closed}` | |
| `Tokens::of(service)` | `LivelinessTokens::of_service(service)` | |
| `Tokens::hear(edge)`, `answered(set)`, `end()` | `apply(change)`, `complete(set)`, `close()` | |
| `Edge::{Came, Went}` | `TokenChange { kind: SampleKind, key }` | zenoh's own `Put` and `Delete`, as decided. |
| free `changed(tokens)`, `over(tokens)` | `wait_changed(tokens)`, `wait_closed(tokens)` | |
| `is_token_of(service, key)` | kept | |
| `Subscribed`, `Subscribed::to(session)` | `TokenSubscription`, `TokenSubscription::declare(session)` | |
| `Subscribed::linked(session)` | `TokenSubscription::daemon_session(session)` | |
| `Ending` | `CloseGuard` | |
| `until_let_go(tokens, appearing)` | `wait_released(tokens, socket)` | |
| `follow(opener, appearing, current)` | `run(opener, socket, state)` | The connection's task. |

### Opening a session (`link/opening.rs`)

| Was | Is |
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

| Was | Is |
|---|---|
| `Appears` (trait), `appeared()` | `WatchSocket` (trait), `wait_created()` |
| `Appearing`, `Appearing::of(socket)` | `SocketWatcher`, `SocketWatcher::new(socket)` |
| protocol `Watched` | `SocketWatch` |
| protocol `Watched::is_placed()` | `SocketWatch::is_active()` |
| protocol `Heard` | `WatchEvents` |
| daemon's `SocketWatch` (the thread around the protocol's watch) | `HiderSocketWatch` |

### Presence, mirrors and tasks

| Was | Is | Note |
|---|---|---|
| `Announcement` | kept | A noun, and public. |
| `Announcement::on(session, kind)` | `Announcement::declare(session, kind)` | Public; the tray calls it. |
| `Announcement::on_each(link, kind)` | `Announcement::declare_per_session(connection, kind)` | |
| `Said::{On, OnEach}` | `Declaration::{Once, PerSession}` | |
| `Clients::listed()` | `Clients::list()` | |
| `Task::end()`, `Task::stopped()` | `Task::abort()`, `Task::wait_stopped()` | `abort` is tokio's word for it. |

### The SDK's public API

| Was | Is | Note |
|---|---|---|
| `TrayClient::beside(&daemon)` | `TrayClient::with_daemon(&daemon)` | New in #147. |
| `DaemonClient::token_present()` | `DaemonClient::is_token_present()` | New in #147. |
| `presence_known()` on both clients | `wait_presence_known()` | In TisVlay too. |
| `DaemonClient::check_release()` | `DaemonClient::check_version()` | In TisVlay too. |
| `StateEvent::ReleaseChecked` | `StateEvent::VersionChecked` | In TisVlay too. |
| `PadMirror::newest()` | `PadMirror::latest()` | |
| `PadMirror::changed()` | `PadMirror::wait_changed()` | |
| `Lanes::take(lane, item)` | `Lanes::enqueue(lane, item)` | A queue of work per lane, which the tray, the window and the TUI use. |
| `Lanes::cut(lane, item, ends)` | `Lanes::preempt(lane, item, ends)` | |
| `Lanes::done(lane, carried)` | `Lanes::finish(lane, carried)` | |
| `Picks` | `PendingPicks` | The picks a client made that the daemon hasn't published yet. |
| `Picks::pick` / `answered` / `release` / `show` | `record` / `mark_answered` / `discard` / `apply_to` | |

### The SDK's inherited modules

| Was | Is | Where |
|---|---|---|
| `Woke` | `WakeReason` | `lib.rs` |
| `Poll`, `due(poll)`, `Poll::polled()` | `FallbackPoll`, `wait_due(poll)`, `StateWatcher::reschedule()` | `lib.rs` |
| `DaemonClient::over(link)` | `DaemonClient::from_connection(connection)` | `lib.rs` |
| free `linked(link, service)` | `require_session(connection, service)` | `lib.rs` |
| free `checked(...)` | `require_checked_session(...)` | `lib.rs` |
| `Known` | `HandshakeState` | `handshake.rs` |
| `Settled` | `CheckOutcome` | `handshake.rs` |
| `Handshake::ensure(...)` | `Handshake::ensure_checked(...)` | `handshake.rs` |
| `Handshake::settled_on(session)` | `Handshake::outcome_for(session)` | `handshake.rs` |
| `Tracked` | `MirrorState` | `lifetime.rs` |
| `Pumps` | `PumpTasks` | `lifetime.rs` |
| `LifetimeMirror::known()` | `LifetimeMirror::wait_known()` | `lifetime.rs` |
| `follow(sessions)`, `follow_on(linked, sessions)` | `run(states)`, `run_on_session(session, states)` | `lifetime.rs` |
| `begin(linked)`, `end(lifetime)`, `check(...)` | `begin_lifetime(session)`, `end_lifetime(lifetime)`, `check_version(...)` | `lifetime.rs` |
| `Held` | `ProfilePicks` | `picks.rs` |

`Lifetime`, `LifetimeMirror`, `Handshake`, `Mirror`, `DaemonMirror`, `TrayMirror`, `StateWatcher` and `Lanes` are nouns for what they are, and stay.

### The protocol crate

| Was | Is | Where |
|---|---|---|
| `Release` (a parsed version) | `Version` | `lib.rs` |
| `compatible(ours, theirs)` | `is_compatible(ours, theirs)` | `lib.rs` |
| `client_config_trying` | `client_config_retrying` | `bootstrap.rs` |
| `Caller::await_matching` | `Caller::wait_matching` | `caller.rs` |
| `issue(querier, body)` | `query_once(querier, body)` | `caller.rs` |
| `status(querier)` | `matching_status(querier)` | `caller.rs` |
| `Responder::take()` | `Responder::take_query()` | `serve.rs` |
| `Mirror::of(state, ...)` | `PadSnapshot::from_state(state, ...)` | `payload.rs` |
| `Mirror::holds(button)`, `Mirror::touches(touch)` | `PadSnapshot::is_held(button)`, `PadSnapshot::is_touched(touch)` | `payload.rs` |
| `Client::of_key(key)` | `Client::from_key(key)` | `payload.rs` |
| `Setup::seen_twice(pads)` | `Setup::sources_seen_twice(pads)` | `payload.rs` |
| `Profile::unchosen(text)` | `Profile::unchosen_pads(text)` | `profile.rs` |
| `Profile::expanded()`, `disguised(identity)` | `Profile::into_expanded()`, `into_disguised(identity)` | `profile.rs`; each takes `self` and returns it changed. |
| `Field::offers(preset, value)`, `offered_in(preset)` | `Field::accepts(preset, value)`, `is_offered_in(preset)` | `form.rs` |
| `described()`, `of_two(...)` | `all_fields()`, `choice_for_two_pads(...)` | `form.rs` |
| `Watched`, `Heard`, `is_placed()` | `SocketWatch`, `WatchEvents`, `is_active()` | `socket_watch.rs`, as in the table above. |

Kept as they are: the `keys` module's builders (`keys::pad(id)`, `keys::setup_rpc(verb)`, `parse_*`), which read as the key they build; `Caller`, `Responder` with its `ok` and `err`, which read as the `Result` they send, `RpcError`, `WireError`, `ErrorCode`; the rpc markers, which are named for their rpcs, and the payload and request types that are nouns already; `Updated`, `Reloaded`, `Hide` and the payload `Mirror` weren't, and are under Reviewed. The two private serde helpers in `profile.rs`, `On` and `Forms`, are `SwitchTable` and `SwitchSpecVisitor`.

### Version and release

*Version* is the number a build carries; *release* is a version that was published, the publishing of one, and a release line. The Terms table has both rows since #147.

| Was | Is | Note |
|---|---|---|
| `check_release`, `ReleaseChecked`, `Release` | `check_version`, `VersionChecked`, `Version` | In the tables above. |
| Rustdoc, messages and the user guide where "release" means the number | "version" | "A later release added this code" and "cutting a release" stay. |

Already version, and unchanged: `status`'s line and its JSON, the crate's `VERSION`, `ServiceInfo.version`, the daemon state's `version` and `hider_version`, `Error::VersionMismatch`. `DaemonClient::version()` kept the word and is `fetch_version()`. Nothing else on the wire changes: the keys, the rpc verbs and the payload fields follow one pattern already.

## The Terms table

The *link* row became *connection*, which says whose is meant and that it isn't zenoh's link; *mirror* says a client's copy of what a service publishes, and what the daemon publishes of a pad for it; *snapshot* is new, a pad's live state at one moment or all a client has mirrored at one; and *version* and *release* have had a row each since #147. The rows are in [the architecture](../architecture.md#terms).

*session* keeps its row, with "A client's link" reworded. Where the docs say "link" for the client's connection (`docs/architecture.md`, the SDK's README, the user guide's troubleshooting page), they say "connection"; where they mean zenoh's link, as in "A router and its clients", they keep it.

## Rustdoc

The docs of both crates are reworded item by item to the convention's last rule. For example, on what was `Link::soon` and is `Connection::wait_session`:

Before:

> The session there is, and none where nobody is listening. While that isn't found out yet it is waited for, for as long as a call gives a service to be found in: a session being opened to a daemon that is slow to let it in is zenoh's to give up on.

After:

> Returns the current session, waiting up to `MATCHING_DEADLINE` while the connection is still `Connecting`. Returns `None` if no daemon is listening, or if the wait ends first.
>
> The wait covers a daemon that accepts the socket connection but is slow to admit the zenoh session.

This covers every module of the SDK crate and the protocol crate. Docs elsewhere in the project change only where a renamed word appears in them.

## Not in it

- **Any change in behavior.** Each commit is a rename, a rewording or the correction of a comment, and the tests change only in their names, their comments, the messages of their assertions and two strings of test data. What a person reads did change: strings that said release for a version's number, the two crates' log lines, the text of the two crates' errors (`Error::Stopping` and `Error::Transport`, `RpcError`, `ConfigError::Rejected`), and the name of the thread a session is opened on, `ctrlassist-open` for `ctrlassist-link`.
- **The other crates' own names:** the daemon, the device crate, the tray, the window, the TUI and the CLI change where they call something renamed here, and where they said release for a version's number: the hiding service's `pack_version`, the daemon's `service_version`, the window's `version_tip`.
- **The wire.** Its keys, rpc verbs and payload fields follow one pattern already, and the one field that said release was #147's own, which says version there.
- **The prose of plans, concerns, the architecture and commit messages** beyond the words "link" and "release", the Terms' rows, and what the architecture says of a refusal that was found untrue.

## Steps

Each step was to be one commit that passes `prek run -a`; Deviations has where it wasn't.

1. Add the convention to `docs/conventions.md`.
2. Rename the Terms row *link* to *connection* and reword the docs that use it.
3. Rename the `link` module and its files, with no other change, so the moves show as moves.
4. Rename the connection's types and methods.
5. Rename opening a session and watching for the socket, the protocol's and the daemon's among them.
6. Rename presence and tasks.
7. Rename the SDK's inherited modules' internals.
8. Rename the SDK's public API, with the callers in the tray, the window, the TUI and the CLI.
9. Rename the protocol crate's, with the callers in the daemon and the clients.
10. Say version for the number: the identifiers left, the rustdoc and the user guide.
11. Reword the rustdoc of both crates.
12. Regenerate what is generated (`just docs-gen`, and `just i18n-extract` if a shown string moved), which was done as each string changed, and retire this plan into `docs/conventions.md`, which is left for the last commit.

Verified by the gates and the full test suite on CI. Since nothing behaves differently, a failing test means a rename was wrong.

## Backport to TisVlay

Read against TisVlay's checkout by the second review. What carries over, by name:

| File there | Was | Is |
|---|---|---|
| `lifetime.rs` | `Tracked`, `known()`, `follow`, `begin`, `hydrate` | `MirrorState`, `wait_known()`, `run`, `begin_lifetime`, `wait_hydrated` |
| `handshake.rs` | `Known`, `Settled`, `ensure` | `HandshakeState`, `CheckOutcome`, `ensure_checked` |
| `lib.rs`, public | `presence_known`, `StateEvent::ReleaseChecked`, `version()`, `notification_settings_status` | `wait_presence_known`, `VersionChecked`, `fetch_version()`, `fetch_notification_settings` |
| `lib.rs`, private | `check_release` | `check_version` |
| protocol `lib.rs` | `compatible`, `Release`, `identifiers` | `is_compatible`, `Version`, `is_identifier_list` |
| protocol `caller.rs` | `await_matching`, `issue`, `status` | `wait_matching`, `query_once`, `matching_status` |
| protocol `serve.rs` | `Responder::take` | `take_query` |

What doesn't carry as it is:

- **The rule on zenoh's words can't be copied.** TisVlay has a session service (`SessionClient`, `Service::Session`) and payloads named for a TV's link, so *session* and *link* can't be reserved for zenoh there.
- **It has no connection layer,** so `DaemonSession`, `ConnectionState`, `PerSessionHandle`, `require_session` and `with_daemon` have no counterpart; and its watcher is built another way, so `WakeReason`, `FallbackPoll` and `from_receivers` have none either.
- **`Handshake::reset` there isn't `end_lifetime`,** sending no event, and `client_config_resilient` there is a peer that dials in the background, not `client_config_retrying`.
- **The same rules would change more there than here:** its rpcs that only read (`config_path`, `displays`, `get_tv_config` and others) would be `fetch_*`, its mirror reads lose `get_`, and its request bodies named as verbs become nouns.

So the two SDKs stay comparable in the modules they share, and not line for line.

## Open questions

None. "Release line" stays as a phrase, and the Terms have it.

## Reviewed

Three reviewers on 2026-12-24, on the renames, on the reworded rustdoc against what it replaced, and on the rules and this plan against what was built. None found a change of behavior, of the wire or of a key. What was wrong:

- **The pattern that put version for release reached text that wasn't about a version's number:** `release-plz` read `version-plz`, a bundle was attached to each version, and a key's and a button's release were its version. Put back.
- **Four statements the rewording made weren't true:** that a connection's task returns when nothing can wait for a daemon, where it then waits for good; that pads are grabbed where the hiding service isn't running, where the daemon also can't reach it or is refused; that an open that keeps trying gives up only where it can't start; and that a dropped lifetime may register one more pump, where it may be several. Corrected, with five lesser ones.
- **A log line had lost its verb** to a pattern, and the connection's thread a name that fits in the kernel's fifteen bytes.
- **Old words under the new names:** the connection called a link in a dozen comments outside the SDK, release said for a version's number in the window's own comments, the guide and the tests' names, and variables, fields and test helpers still named for the types as they were.
- **The rules disagreed with names the code keeps on purpose:** a function a verb, where a getter is a noun; every `bool` method `is_` or `has_`, where `matches` reads; a type a noun, where a trait may be a verb; zenoh's words reserved everywhere, where the daemon's audio has links of its own. Rewritten to say what is meant.
- **About twenty comments said other than the code does,** found by those who reworded them and not caused by this change: corrected, each checked against the code.

Renamed after it, at the maintainer's word, being names that broke the rules and weren't in the tables:

| Was | Is | Where |
|---|---|---|
| `rpc::Updated`, `rpc::Reloaded` | `UpdateReport`, `ReloadReport` | protocol, re-exported by the SDK |
| `rpc::ReloadReport` (the tray's) | `SettingsReloadReport` | protocol, re-exported by the SDK |
| `profile::Hide` | `HideMode` | protocol |
| `payload::Mirror` | `PadSnapshot` | protocol, re-exported by the SDK; the key `ctrlassist/mirror/<id>` and the Terms' *mirror* stay |
| `MirrorButton`, `MirrorTouch`, `MirrorContact`, `MirrorMotion` | `SnapshotButton`, `SnapshotTouch`, `SnapshotContact`, `SnapshotMotion` | protocol, with it |
| `Battery::icon_charging`, `IdentifyBy::any`, `PadRef::names` | `has_charging_icon`, `has_any`, `is_same_id` | protocol |
| `Field::has_choice` | `accepts` | protocol: true of a value that is none of a field's choices, which `has_choice` didn't say |
| `DaemonClient::version`, `preset_form` | `fetch_version`, `fetch_preset_form` | SDK: an rpc, where a noun reads the mirror |
| `TrayClient::notification_settings_status` | `fetch_notification_settings` | SDK, likewise |
| `StateWatcher::merging` | `from_receivers` | SDK, private |
| `Handshake::appeared`, `disappeared` | `begin_lifetime`, `end_lifetime` | SDK, private |
| `LifetimeMirror::hydrate` | `wait_hydrated` | SDK, private |
| `profile::thresholds`, `identifiers` in `lib.rs`, `SocketWatch::below_is_there` | `check_thresholds`, `is_identifier_list`, `is_next_dir_present` | protocol, private |

`PadRef::matches` and `Field::applies_to` stay, as the rule for a `bool` query allows.

### A second round

Three reviewers again, on 2026-12-24: on the newest renames, on the rustdoc read against the code it documents, and on the rules, this plan and the API as a whole. None found a change of behavior, of the wire or of a key. What was wrong:

- **The first round's repairs had damaged text in their turn,** being made by pattern as the renames were: release as a verb read version three times in the architecture's account of the hiding service; two log lines said a directory "can't be watch", a variable's rename having reached into them; a test's pads were named "PadSnapshot Primary"; and two comments on zenoh's own link called it a connection. Each put back, and from here text is changed only by the exact line.
- **Eight comments said what the code doesn't do,** older than this change and found by reading the rustdoc against the daemon: what a validation's `None` means, that a setup whose start fails is listed as failed, which refusals `forget_pad` and `identify_pad_by` make, what a reload's list of setups is, that a refusal applies nothing, that a missing settings file is refused, and that every error names its service. Corrected, four of them checked again against the code first.
- **The rules still disagreed with names kept:** `from_*` and `with_*` as they were told apart, a closed list of constructors where the code declares, starts and parses, `list_*` beside a getter that is a noun, and `fetch_*` written nowhere but here. Rewritten as the reviewer proposed, with `fetch_*` in them.
- **This plan's tables said Proposed of names that were later changed again,** and its own copy of the rules was the first draft. The tables say what is, and the rules are pointed to.

All of what that round left was then done, at the maintainer's word that a job isn't left half done: the gaps in the rustdoc filled, each against the code; the names, `list_clients`, `select_choice`, `PerSessionHandle`, `CloseGuard` and `Declaration`; one word for one thing in every file; and the tests' own comments. `endpoint::Incoming` and `rpc::IdentifyBy` stay, by the maintainer's decision, and the rules name them.

### A third round

Three reviewers once more, on 2026-12-24. The first was to prove or disprove that the text was clean, and found no damage, no change of behavior, of the wire or of a key, and no old name left. The second read the newest claims against the code and found them true but for two. The third was asked whether the change tells one story, and said it does in what a caller reads and not yet in what someone debugging reads. What was wrong:

- **Mirror and snapshot weren't told apart where the Terms could say so.** A mirror is a client's copy of what a service publishes, a snapshot one value of a pad's, and the row for a connection says whose is meant. Values of a snapshot still named `mirror` are named for what they are.
- **The old way of speaking was left where a caller doesn't look:** the SDK's README, the comments inside functions, the log lines, the locals of the open and the tests' fakes. Each reworded or renamed, the log lines by the maintainer's word, being text a person reads.
- **Tests named for states that are gone,** `…tokens_are_over…` and `…zenoh_s_trying` among them, and a module and four tests named for a mirror that is a snapshot. Renamed; the rest of the tests' names stay sentences, as they are in every crate.
- **`reload_config` beside the settings it reloads.** It is `reload_settings`.
- **The rules were short by four clauses:** what wraps a zenoh thing may carry its word, an error's constructor, a stream's `next`, and an rpc that judges what it is given. Added, with that the other crates keep their names and that nothing checks the rules but review.
- **Two comments weren't true:** what `setup-failed` covers, and that `identify_pad` can't be refused for nothing to identify by. And several of the tests' comments claimed more than their tests check.

### A fourth round

Three reviewers, on 2026-12-24. The first again found no damage and no change of behavior, of the wire or of a key. The second read what had just been written and found it wrong in places. The third found that part of what the third round listed had been recorded here as done and wasn't. What was wrong:

- **Six files of the SDK's and the protocol's tests had never had their comments reworded,** 515 lines of them, the list given to whoever reworded the tests' comments having been too short. Done, and every test file of the two crates checked for it.
- **The README as just rewritten said two things that aren't so:** that an untimed call times out only after six hours, where the version check before it can in five seconds and a dropped call ends at once; and that such a call fails as gone where the token is absent, where with no daemon it is unavailable. Corrected, with when a call is unavailable, which it had never said.
- **Three of the reworded log lines promised what doesn't always follow.**
- **A snapshot was still a `mirror` in the tests of four crates,** and locals, fields and the messages of assertions still spoke of states that are gone. Each renamed at its line.
- **The Terms' snapshot was narrower than the word's use:** it is one value read from a mirror, a pad's or all a client has.

Renamed in the third, fourth and sixth rounds, beyond the tables above:

| Was | Is | Where |
|---|---|---|
| `DaemonClient::clients`, `select` | `list_clients`, `select_choice` | SDK |
| `TrayClient::reload_config` | `reload_settings` | SDK |
| `Handshake`'s `known`, `settled`, `outcome()`, `settled()` | `state`, `outcome`, `result_of()`, `current_outcome()` | SDK, private |
| `lifetime::service_info`, `DaemonClient::info` | `fetch_service_info` | SDK, private |
| `pack_release`, `unpack_release`, `service_release` | `pack_version`, `unpack_version`, `service_version` | the hiding service and the daemon |
| `HandshakeState`'s `on`; `WatchEvents`' `made` | `session`; `created` | SDK and protocol, private |
| `NotificationSettings::merged_with` | `merge` | protocol |

### A fifth round

Three reviewers, on 2026-12-24. The first compared the code of both crates with `main`'s token by token, comments and names apart, and found no damage and no change of behavior. The second found the code finished, and statements in this plan and the pull request's description that had gone stale; corrected. The third checked what the docs say against the code, and found:

- **`Error::Stopping` said nothing asked was done,** where a setup that was being stopped is stopped as the daemon stops. Its text now says the request wasn't finished, and the rustdoc says which writes are undone.
- **The README said every dropped call times out.** A read is sent once more, and is unavailable if nothing serves it by then. It also read as if the SDK declared `Announcement::declare`'s token again on the next session, which is the caller's to do, and said a call is unavailable only after two seconds, where with nothing listening it is at once.
- **Two log lines promised that zenoh's retry would find a daemon,** which it doesn't once that retry has failed. Two more logged an `Error::Transport` without its cause, and now log the chain.
- **A test's comment, used twice, said opening a pad stops its motors.** Closing does, the kernel stopping an effect before it erases it. Seventeen more comments in the tests claimed more than their tests check, as they had before the rewording; each now says what is checked.
- **`nothing-to-identify-by` has a third case** the docs left out: a pad a setup has without hiding it. `Error::Gone` and `StateEvent::Hydrated` each lacked a caveat the README has.
- **The errors' own texts were imperatives or fragments** (`"name the daemon's socket"`, `"rpc …: no reply"`, `"zenoh config k = v"`). Each is a sentence's worth now.
- **The first rule contradicted the rpc markers,** which are structs named for their verbs. The rule says so now, and that a state's variants may be participles.
- **The Terms' snapshot left out what the daemon publishes and the controller database's.** Reworded.

Left as it was: the wording of `ProfileError`'s messages, which a person reads when a profile is refused and which this change didn't touch.

### A sixth round

Three reviewers, on 2026-12-24. The first again found no damage and no change of behavior, against `origin/main`, and that the thread a session is opened on had been renamed, which is now said under Not in it. The second found the code finished, three statements gone stale (a concern doc quoting rustdoc reworded here, this plan's *snapshot*, the pull request's count of rounds), and names the rules didn't cover: `NotificationSettings::merged_with` is `merge`, the tests' `Dying::on` is `StandInDaemon::start`, and the rules now say that an rpc's marker is named as its key's last segment is and an error's constructor by a word for what it is. The third checked the docs against the code again, and found:

- **The fifth round's own correction of `nothing-to-identify-by` was wrong:** the code is also the answer with the buzz asked for, for a pad with no rumble whose raw node can't be opened. Said so in the three places.
- **The README had a read that reaches a stopping daemon time out,** where it is sent once more and is unavailable.
- **A reload's docs said a setup that can't take its change stays as it was,** where a refused restart leaves it stopped and a failed change leaves it failed, as `update_setup`'s own doc says.
- **A concern said the diagnostics bundle lists clients,** which it doesn't.
- **A test's comment gave a pad's lack of a sound card as why its tone is refused,** where the test's daemon has no audio.
- Twelve more that were incomplete: a pad's id called its name in `keys`, `pad-refused` for a virtual pad whose setup is taking up a change, `Audio::Active` with `rumble` set, `SwitchSpec::On` for an audio node, what the tray's `refused` switch covers, three test comments that claimed more than is checked, and the tray's plug being for a version it can't talk to and not any other.

### A seventh round

One reviewer, on 2026-12-24, at the maintainer's word: the one who checks the docs against the code, the other two having found nothing for three rounds. It read in full the files the earlier rounds hadn't, and found one statement false, the sixth round's own addition: `pad-refused` was said of a virtual pad whose setup is starting or stopping, where only one taking up a change is refused so. Corrected, with nine that were incomplete: `pad-disconnected` for a pad whose setup is starting or changing, two more cases of `nothing-to-identify-by`, a managed profile started by a reload or a put, what a reload reports as removed, the client list after a failed query, what else makes a pad's or a setup's event, a unit test's comment, "the daemon" where the tray is served by the same code, and when the daemon holds its bus name. A comment in the daemon's reactor, which said held rpcs are dropped where they are answered, was corrected at the maintainer's word.

### An eighth round

The same one reviewer, on 2026-12-24, reading what no round had: the protocol's `payload.rs`, `form.rs` and `endpoint.rs`, the middle of `profile.rs`, and the tests that make pads. Five statements were false, four of them older than this change: a Steam Controller said to be held and never hidden, a pad's battery said to be only the kernel's, `select_choice` without the case of no other choice to move to, and a test's constants said to be in the recipes' order. The fifth was the seventh round's own clause on a tone without audio. Thirteen more were incomplete. The refusals of `identify` are now said by what they mean, with examples, and no longer by a list of the daemon's cases, which three rounds running had got wrong.

### A ninth round

One reviewer, on 2026-12-24, and the last at the maintainer's word: it read only what the eighth round's corrections say, clause by clause. Three were still false in a case that can happen (the hiding service's version after a refusal, the client list after a daemon goes, the architecture's sentence on `nothing-to-identify-by`), and six left a case out. Each was replaced with text whose every clause the reviewer had checked. What no round read is [a concern](../concerns/comments-unchecked-against-the-daemon.md).

## Deviations

- **`Subscribed::linked` is `TokenSubscription::daemon_session`,** not `into_session`: it borrows the subscription, and `into_` is for what consumes.
- **`DaemonSession`'s zenoh session is its field `zenoh`,** which the plan didn't name: with the type called a session, `session.session` read badly.
- **`LivelinessTokens::has` is `has_token`,** as `DaemonSession`'s is, though the table listed only the latter.
- **`Field::offers` is `accepts`,** not `is_offered`: it is the choice, not the field, that is offered, and the field is true of a value that is none of its choices. It was `has_choice` for a round, which said less. `Choice::offered_in` is `is_offered_in` as planned.
- **`Lanes::is_cut` is `is_preempted`,** to go with `preempt`, and `PendingPicks::all_answered` keeps its name, there being no `is_` form of it that reads.
- **The private helpers in `profile.rs` are `SwitchTable` and `SwitchSpecVisitor`,** named once read: the table form of a switch, and serde's visitor for both forms.
- **The window's and the terminal interface's shown strings say version too,** "Same version as this window" and "The daemon is version …" among them, with the window's translation template extracted again. The plan named the SDK's and the protocol crate's messages; a user reads these beside `status`, which says version.
- **The steps that renamed the public API and the protocol crate didn't pass the `doc` gate when committed,** three doc links pointing at the old names of the lanes' and the picks' methods: the targeted tests were run after each step and the full gates only later. The commit that says version fixed them.
- **The renames by pattern reached into prose,** where a sentence began with a word that was also a type's old name ("Each session", "Picks that undo"), and were put back by hand; and comments that called the connection a link were reworded in the same pass, which the plan had under the rustdoc step.
- **The rustdoc of both crates was reworded in this change,** by four writers in parallel at the maintainer's word, each given the connection layer's as the model; that no line of code changed with it was checked by comparing each file with its comments taken out.
- **One commit doesn't build:** "docs: one more of a client's connection" took the three file moves with it, staged for the commit after, which then holds only the `mod` and `use` lines. Fixes are new commits here, so it stands, and a bisect has to step over it.
- **`reschedule` is `StateWatcher`'s,** where the table first had it `FallbackPoll`'s; and renamed with their surroundings though no table names them: `Connection`'s field `state`, `ZenohOpener`'s `once` and `retrying`, the private `declare_token`, `SocketWatch::record_event`, `Lanes`' field `preempted`, and the variables and test helpers that were named for the old types.
- **A rename of public protocol names went in without the `!`** its siblings carry: `client_config_retrying`, `SocketWatch` and `is_active`, in "opening a session and watching for the socket".
- **The command's help for `status` says version too,** with the window's and the terminal interface's strings.
