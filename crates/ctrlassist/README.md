# ctrlassist

Client library for CtrlAssist, the Linux daemon that lets several game controllers act as one virtual controller, or one as several. It reaches a CtrlAssist daemon, checks that the daemon's version is one it can talk to, and watches the daemon's state.

This is the library. The `ctrlassist` command is the `ctrlassist-cli` crate's binary.

## Example

```rust,no_run
use ctrlassist::{DaemonClient, StateWatcher, StateWatcherConfig, default_socket_path};

#[tokio::main(flavor = "multi_thread")]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let daemon = DaemonClient::connect(&default_socket_path()?)?;
    // The client mirrors the daemon's published state in the background;
    // wait for that state to arrive (`StateEvent::Hydrated`) before
    // reading it, so an absent value means absent.
    let mut events = StateWatcher::new(&daemon, None, StateWatcherConfig::default());
    while !daemon.is_hydrated() {
        events.next().await;
    }
    if let Some(state) = daemon.daemon_state()? {
        tracing::info!(version = state.version, realtime = state.realtime, "the daemon");
    }
    Ok(())
}
```

## How it works

- **Connecting.** `DaemonClient::connect` returns at once and must be called on a tokio runtime. It succeeds whether or not the daemon is running. The client's connection watches for the daemon's socket and has a zenoh session, in client mode, whenever a daemon is there, with a new session for each daemon.
  - `is_available`, with the `DaemonAppeared` and `DaemonDisappeared` events, says that the daemon is running and the client is subscribed to its state. `is_token_present` is the daemon's liveliness token alone.
  - `is_hydrated`, with the `Hydrated` event, says that the daemon's published state has arrived or is no longer waited for (see [Durations](#durations)). From then on an empty read means there is nothing, and not that the state isn't known yet, unless the wait ended at its deadline, when something may still be on its way.
  - `is_presence_known`, with the `wait_presence_known` wait, says whether `is_available` reflects an actual finding. A new client reports the daemon as not available before it has found out either way. The presence is known once the daemon is found, nothing is listening on its socket, or whatever is listening there holds no daemon's token.
- **Mirror reads** send nothing. The client keeps a mirror, a local copy of the state the daemon publishes, and a read returns the last published state from it at once. When the daemon goes away the mirror is cleared, with an event for each thing that was showing, and it fills again from the daemon's caches when a daemon returns. Nothing in the mirror outlives the daemon. A pad's live state is mirrored apart, by `DaemonClient::mirror_pad`, whose `PadMirror` keeps the latest snapshot it was sent. A preset's fields aren't published: the client asks the daemon for them itself, once in each of the daemon's lifetimes and before the mirror counts as hydrated, and `DaemonClient::preset_form` reads what it was answered, or why it has none, with no rpc. A daemon that refuses is asked again.
- **Rpcs** are round trips to a service, the daemon or the tray.
  - **Errors.** Any rpc can fail with `Error::Unavailable`, `Error::Timeout`, `Error::Gone`, `Error::Stopping`, `Error::VersionMismatch`, `Error::Transport` or `Error::Protocol`, except that `DaemonClient::fetch_version` never fails with `Error::VersionMismatch`. `Error::Unavailable` comes at once where nothing is listening on the socket, and after two seconds where a session isn't admitted or nothing serves the rpc. Each of these but `Error::Transport` names the service that was called. A refusal by the service is `Error::Rpc`, which carries the service's `ErrorCode`; the code is `ErrorCode::Unknown` if it was added in a later release.
  - **Time limits.** Most rpcs give up with `Error::Timeout` after five seconds without an answer. An untimed rpc is a write that waits on work no fixed limit fits: starting, stopping or updating a setup, keeping or deleting a profile, forgetting a pad, or `DaemonClient::reload`. Once it is sent, it waits for its answer for as long as the daemon's liveliness token is present, up to six hours, a limit that exists so that zenoh's task for the query ends. It still fails with `Error::Timeout` sooner if the version check before it times out, or if the daemon drops it.
  - **A daemon that goes away.** Any rpc fails with `Error::Gone` at once if the session's link to the daemon is lost before the answer arrives, as when the daemon is killed. zenoh reports a lost link before it ends the calls pending on it, which is how the client tells this case from a call the daemon dropped. An untimed rpc also fails with `Error::Gone` when the daemon's token goes, or if the token is absent once the version check has been answered. With no daemon there at all, any rpc fails with `Error::Unavailable`.
  - **A daemon that is stopping.** The daemon answers each rpc it holds exactly once. When it stops, it answers the rpcs it still holds or has queued with `Error::Stopping`, and only then withdraws its token.
  - **Calls that are never answered.** There are two cases for a daemon, and the call ends in both. A call that reaches a stopping daemon after the daemon has answered its queue, and before its token goes, finds nothing to answer it and has no effect. A call held by a daemon whose reactor panics is dropped. In both, a write usually fails with `Error::Timeout`; a read is sent once more, and fails with `Error::Unavailable` if nothing serves it by then. Either fails with `Error::Gone` if the client learns first that the link was lost or, for an untimed rpc, that the token went. A call held by a tray that exits is dropped the same way.
- **The tray is a second service.** It serves its notification switches through the daemon. `TrayClient` does for the tray what `DaemonClient` does for the daemon: it reports whether the tray is available, mirrors the switches, and has rpcs to change them. `TrayClient::with_daemon` shares a daemon client's connection, and a `StateWatcher` given both clients merges their events. A tray is only ever seen while a daemon runs. `TrayClient` has its own `is_presence_known` and `wait_presence_known`.
- **Announcements** tell a daemon's clients which others are connected.
  - A client that stays connected calls `DaemonClient::announce` with its kind, and is listed for as long as it keeps the returned `Announcement`.
  - A client that serves something itself, as the tray does, calls `Announcement::declare` instead, on the session that `DaemonClient::session` returns, once what it serves is declared. That announcement lasts only as long as its session, so the client declares it again on the session it has with the next daemon.
  - `DaemonClient::list_clients` returns the announced clients, each with its kind, its instance and its version. The list is complete from the moment a daemon is there, and the `ClientsChanged` event says when to read it again.
- **Lanes** (`lanes::Lanes`) order the requests of a client that makes several at once. A request waits for the earlier requests on its own lane, such as those for the same profile, and for nothing else. A stop is the exception: `Lanes::preempt` starts it beside the request under way, because a start may not answer until it is stopped. The settings window, the tray and the terminal interface use lanes.
- **Picks** (`picks::PendingPicks`) hold the changes a client has made to a profile until the daemon publishes them. The last pick is shown in place of what the daemon keeps, so a view read before the daemon published the pick doesn't undo it, and the next pick is built on it. The picks for a profile are held until the daemon keeps the same text, refuses a pick, no longer has the profile, or keeps a change made elsewhere. The tray and the terminal interface use them.

## Requirements

- **A tokio multi-thread runtime.** The client spawns its tasks on the runtime it is created on, so create it from inside one. The runtime must use the multi-thread scheduler, because zenoh, which carries the protocol, rejects the current-thread one.
- **Linux.** The daemon listens on a Unix socket in the user's runtime directory.

## Compatibility

A client talks only to a daemon of its own release line, which is one with the same `major.minor`. Patch releases work with each other, and a pre-release such as `0.5.0-rc.1` works only with exactly itself.

The client checks the daemon's version in each lifetime of the daemon. It starts when the daemon appears, retries until it gets an answer, and keeps only an answer received while the daemon's liveliness token is present. `service_info` returns the answer as a mirror read, and `StateEvent::VersionChecked` announces it. The tray's version is checked in the same way.

If the versions don't match, `StateEvent::VersionMismatch` is sent, and until the service restarts on a matching version:

- its rpcs fail with `Error::VersionMismatch`, except `DaemonClient::fetch_version`;
- the daemon client's mirror reads that return a `Result` fail with the same error;
- the tray client's `notification_settings` returns `None`.

## Durations

The client waits on five durations of its own. The first four are inherited from TisVlay's SDK, which this one was copied from:

| Duration | What it bounds |
|---|---|
| 5 s | How long a daemon lifetime may hydrate before the mirror counts as hydrated with whatever arrived. zenoh doesn't say when replayed history is complete. |
| 100 ms to 5 s | The backoff between attempts to subscribe to the daemon's keys. |
| 1 s to 30 s | The backoff between version checks that got no answer, while the daemon stays up. |
| 300 s | The watcher's fallback poll, a safety net for a missed change; zero turns it off. |
| 2 s | How long a call waits for the connection to find out whether a daemon is there, while something at the socket is slow to admit the session. It is the protocol's own wait for a service to be found. |
