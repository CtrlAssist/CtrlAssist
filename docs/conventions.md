# Code conventions

<!-- Imported by .claude/CLAUDE.md, so every line here costs context in each Claude session. Keep it short. -->

These are the rules the lints can't fully express. The lint policy and its reasons are in [build.md § Lint policy](build.md#lint-policy).

- **Panics state their invariant.** `expect("… because …")`, never a bare `unwrap()` in shipped code. Tests may unwrap.
- **Nothing on the input thread can panic from outside input.** A profile, a pad's report, a controller-database line and a game's request are all checked before they reach it; building a graph rejects what a step couldn't handle.
- **Errors:** library crates expose typed errors callers can match on, `#[non_exhaustive]`. Binaries and their glue may use `anyhow`.
- **Logging:** through `tracing`, with structured fields rather than values formatted into the message, and never from the input thread. No `println!` or `eprintln!` anywhere (lint-enforced): they panic on a closed pipe, and a panic in the daemon drops every virtual pad. Command output is written with `writeln!` and the error handled.
- **Text the tray, the window or the interface model shows is a gettext message,** a whole sentence per case, with a value put in by `gettext("… {0}").replace("{0}", …)` and never `format!`; nothing compares or parses a label. The rules are in [i18n.md](i18n.md#what-to-translate-and-what-not).
- **Handles whose drop stops work** (a running setup, a hidden pad, a virtual pad) carry `#[must_use = "…"]` saying what dropping them does.
- **Allowances:** reasoned `#[expect(lint, reason = "…")]`. Use `#[allow]` with a reason only where the lint depends on features or tests.
- **`unsafe`:** only in files that carry a reasoned `#![expect(unsafe_code)]`, one operation per block, each with a `// SAFETY:` comment.
- **No new timeouts.** A duration that isn't the user's or the game's own is a design smell; look for the state or event that makes it unnecessary.
- **One word per thing,** from the Terms table in [architecture.md](architecture.md#terms).
- **Spelling and wrapping:** American English, which the typos gate enforces. Markdown isn't hard-wrapped: one paragraph per line.

## Names

For the SDK and the protocol crate, and for new code elsewhere; what the other crates have already keeps its names. Nothing checks these but review.

- **A struct or an enum is a noun for the thing it is,** not a participle or an adjective: `DaemonSession`, and for a state `ConnectionState::{Connecting, NoDaemon, Connected}`, whose variants may be participles. An rpc's marker is named as its key's last segment is, most often a verb: `setup::Start`, `daemon::Info`. A trait may be a verb or an adjective: `OpenSession`, `Unary`. `endpoint::Incoming` and `rpc::IdentifyBy` are kept as they are.
- **In the SDK and the protocol crate, zenoh's things keep zenoh's words,** and nothing else there takes them, though what wraps one may carry its word, as `DaemonSession`: session, liveliness token, subscriber, queryable, link, transport. The verbs `declare`, `put`, `delete` and `subscribe` may be an rpc's or a channel's own.
- **A constructor is `new`, or the verb for what making it does** (`connect`, `open`, `declare`, `start`, `parse`), or for an error a word for what it is (`WireError::refusal`, `WireError::internal`). `from_*` converts its argument or is built out of it; `with_*` is the alternative to `connect` that uses what the caller already has. Never a lone preposition (`on`, `of`, `to`). Conversions are `as_*`, `to_*`, `into_*`, by the [Rust API Guidelines](https://rust-lang.github.io/api-guidelines/naming.html).
- **A read of what is already held is a noun, without `get_`,** or `list_*` for a collection. **An rpc that only returns what the service has is `fetch_*`;** one that judges what it is given, as `validate_profile`, is a verb. Anything else that does something is a verb, though a free function that only builds or converts a value may be named for the value, as `keys::pad`.
- **A `bool` query reads as a predicate:** `is_`, `has_`, `all_`, or a verb such as `matches`.
- **An async method whose purpose is to wait for a state starts with `wait_`;** one that does work that takes time is a plain verb, and a stream's is `next`.
- **Rustdoc opens with one sentence saying what the item is or does,** in the present tense and in these names. Why, and what zenoh does underneath, come after.
