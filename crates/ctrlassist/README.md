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

- **Connecting.** `DaemonClient::connect` returns at once, on a runtime. It neither waits for nor requires the daemon: the client's connection watches for the daemon's socket and has a zenoh session in client mode whenever a daemon is there, a new one for each daemon. Availability follows the daemon's liveliness (`is_available`, and the `DaemonAppeared` and `DaemonDisappeared` events), and `is_hydrated` (the `Hydrated` event) says when the daemon's published state has arrived, so an empty read means empty rather than not yet known. A new client reads as not available before it has found out either way; `is_presence_known` (and the `wait_presence_known` wait) says when that reading has an answer behind it: the daemon found, nothing listening on its socket, or what listens there holding no daemon's token.
- **Mirror reads** send nothing. The client keeps a mirror of the state the daemon publishes, so a read answers at once from the last published state. The mirror empties while the daemon is down, with an event for what it drops, and fills again from the daemon's caches when it returns, so nothing it shows outlives the daemon.
- **Rpcs** are round trips. Any rpc can fail with `Error::Unavailable`, `Error::Timeout`, `Error::Gone`, `Error::Stopping`, `Error::VersionMismatch`, `Error::Transport` or `Error::Protocol`, each but `Error::Transport` naming the service the call went to. A refusal is `Error::Rpc`, carrying the service's `ErrorCode`, which is `ErrorCode::Unknown` for a code a later release added. A write that waits on work no fixed limit fits (starting, stopping and updating a setup, keeping or dropping a profile, forgetting a pad, a reload) waits for its answer for as long as the daemon's liveliness token is there, and fails with `Error::Gone` once the token goes, or at once when it isn't there. Any rpc fails with `Error::Gone`, and at once, where the session's link to the daemon is lost before its answer comes, as when the daemon is killed: zenoh says a link is lost before it ends what was asked on it. The daemon answers each rpc it holds once, and as it stops answers what it still holds, and what it has queued, that it is stopping, which is `Error::Stopping`, before it withdraws its token. Two go unanswered, each ending its call: one that reaches a stopping daemon after it has answered its queue and before its token goes finds nothing to answer it, and fails with `Error::Timeout`, or `Error::Gone` if the token's going reaches the client first, having done nothing; and a daemon whose reactor panics drops what it holds. Such a write gives up with `Error::Timeout` only after six hours, a limit there so that zenoh's task for the query ends. Every other rpc gives up after five seconds without an answer.
- **The tray is a second service.** It serves its notification switches through the daemon, and `TrayClient` is to it what `DaemonClient` is to the daemon: availability, a mirror of the switches, and rpcs to set them. `TrayClient::with_daemon` shares a daemon client's connection, and a `StateWatcher` given both merges their events. A tray is only ever seen while a daemon runs, and its client says the same way when its presence is known.
- **Who else is connected.** A client that stays connected says so with `DaemonClient::announce`, naming its kind, for as long as it keeps the `Announcement` it is given; one that serves something itself, as the tray does, says so with `Announcement::declare` on the session `DaemonClient::session` hands it, once what it serves is declared. `DaemonClient::list_clients` lists those that do, each with its kind, the instance it is and its version: all of them from the moment a daemon is there, and the `ClientsChanged` event says when to read it again.
- **Lanes** (`lanes::Lanes`) order what a client with several things under way asks: what is asked on one lane, as of one profile, waits for what was asked there before, and for nothing else. A stop cuts through, started beside what is under way, since a start may not answer until it is stopped; the settings window, the tray and the terminal interface ask on them.
- **Picks** (`picks::PendingPicks`) hold what a client has asked a profile to be until the daemon publishes it: the last pick is shown over what the daemon keeps, so a view read before the daemon published a pick doesn't undo it and the next pick is built on it. A hold ends when the daemon keeps the same, refuses the pick, no longer has the profile, or keeps a change made elsewhere. The tray and the terminal interface hold their picks by it.

## Requirements

- **A tokio multi-thread runtime.** The client spawns tasks on the ambient runtime, which must be the multi-thread scheduler (zenoh, which carries the protocol, rejects the current-thread one). Construct it from inside that runtime.
- **Linux.** The daemon listens on a Unix socket in the user's runtime directory.

## Compatibility

A client talks only to a daemon of its own release line, the same `major.minor`: patch releases interoperate, and a pre-release such as `0.5.0-rc.1` works only with exactly itself. The client checks the daemon's version in each lifetime of the daemon, starting when the daemon appears and retrying until it gets an answer, and keeps only an answer got while the daemon's liveliness token is present. The answer is a mirror read, `service_info`, announced by `StateEvent::VersionChecked`. On a mismatch, rpcs fail with `Error::VersionMismatch`, the daemon client's mirror reads return the same error, the tray client's `notification_settings` returns `None`, and `StateEvent::VersionMismatch` fires, until the service restarts on a matching version.

## Durations

The client waits on five durations of its own. The first four are inherited from TisVlay's SDK, whose mirror this is:

| Duration | What it bounds |
|---|---|
| 5 s | How long a daemon lifetime may hydrate before the mirror counts as hydrated with whatever arrived. zenoh doesn't say when replayed history is complete. |
| 100 ms to 5 s | The backoff between attempts to subscribe to the daemon's keys. |
| 1 s to 30 s | The backoff between version checks that got no answer, while the daemon stays up. |
| 300 s | The watcher's fallback poll, a safety net for a missed change; zero turns it off. |
| 2 s | How long a call waits for the connection to find out whether anybody is at the socket, while a session is being opened to somebody who is slow to let it in. It is the protocol's own wait for a service to be found. |
