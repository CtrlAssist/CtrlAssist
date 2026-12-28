# The SDK's names carried to TisVlay

The SDK and the protocol crate here were renamed to [the naming rules](../conventions.md#names), and their rustdoc reworded, after both had been copied from TisVlay. The modules the two projects share now differ in their names, and this project's lead. The idea is to carry the names there, so the two SDKs read alike again in what they share.

What carries over, by name, read against TisVlay's checkout while the renaming was reviewed:

| File there | Was | Is |
|---|---|---|
| `lifetime.rs` | `Tracked`, `known()`, `follow`, `begin`, `hydrate` | `MirrorState`, `wait_known()`, `run`, `begin_lifetime`, `wait_hydrated` |
| `handshake.rs` | `Known`, `Settled`, `ensure` | `HandshakeState`, `CheckOutcome`, `ensure_checked` |
| `lib.rs`, public | `presence_known`, `StateEvent::ReleaseChecked`, `version()`, `notification_settings_status`, `reload_config` | `wait_presence_known`, `VersionChecked`, `fetch_version()`, `fetch_notification_settings`, `reload_settings` |
| `lib.rs`, private | `check_release` | `check_version` |
| protocol `lib.rs` | `compatible`, `Release`, `identifiers` | `is_compatible`, `Version`, `is_identifier_list` |
| protocol `caller.rs` | `await_matching`, `issue`, `status` | `wait_matching`, `query_once`, `matching_status` |
| protocol `serve.rs` | `Responder::take` | `take_query` |
| protocol `rpc.rs` | `NotificationSettings::merged_with` | `merge` |

What doesn't carry as it is:

- **The rule on zenoh's words can't be copied.** TisVlay has a session service (`SessionClient`, `Service::Session`) and payloads named for a TV's link, so *session* and *link* can't be reserved for zenoh there. The words reserved are chosen again there.
- **It has no connection layer,** so `DaemonSession`, `ConnectionState`, `PerSessionHandle`, `require_session` and `with_daemon` have no counterpart; and its watcher is built another way, so `WakeReason`, `FallbackPoll` and `from_receivers` have none either.
- **`Handshake::reset` there isn't `end_lifetime`,** sending no event, and `client_config_resilient` there is a peer that dials in the background, not `client_config_retrying`.
- **The same rules would change more there than here:** its rpcs that only read (`config_path`, `displays`, `get_tv_config` and others) would be `fetch_*`, its mirror reads lose `get_`, and its request bodies named as verbs become nouns.

So the two SDKs would stay comparable in the modules they share, and not line for line.

Two things the renaming here learned, for doing it there. A rename made by pattern across files damaged prose and strings twice, a word replaced inside a sentence or a log line; after that every change of text was an exact match, or a pattern kept to code outside comments and strings, and no later review found damage. And the reworded docs were checked against the code for nine rounds, most of what was found wrong being older than the rewording ([the concern](../concerns/comments-unchecked-against-the-daemon.md)): a doc that lists another crate's cases is the kind that goes wrong.

**Why deferred.** It is TisVlay's change to make, in its own repository, and nothing here waits on it.

**Would bring it in.** The next change copied between the two projects' SDKs, which would otherwise have to translate names both ways; or TisVlay's own move to one session per daemon lifetime, which would bring the connection layer with its names.
