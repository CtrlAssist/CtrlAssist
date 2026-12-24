# Code conventions

<!-- Imported by .claude/CLAUDE.md, so every line here costs context in each Claude session. Keep it short. -->

These are the rules the lints can't fully express. The lint policy and its reasons are in [build.md § Lint policy](build.md#lint-policy).

- **Panics state their invariant.** `expect("… because …")`, never a bare `unwrap()` in shipped code. Tests may unwrap.
- **Nothing on the input thread can panic from outside input.** A profile, a pad's report, a controller-database line and a game's request are all checked before they reach it; building a graph rejects what a step couldn't handle.
- **Errors:** library crates expose typed errors callers can match on, `#[non_exhaustive]`. Binaries and their glue may use `anyhow`.
- **Logging:** through `tracing`, with structured fields rather than values formatted into the message, and never from the input thread. No `println!` or `eprintln!` anywhere (lint-enforced): they panic on a closed pipe, and a panic in the daemon drops every virtual pad. Command output is written with `writeln!` and the error handled.
- **Text the tray or the window shows is a gettext message,** a whole sentence per case, with a value put in by `gettext("… {0}").replace("{0}", …)` and never `format!`; nothing compares or parses a label. The rules are in [i18n.md](i18n.md#what-to-translate-and-what-not).
- **Handles whose drop stops work** (a running setup, a hidden pad, a virtual pad) carry `#[must_use = "…"]` saying what dropping them does.
- **Allowances:** reasoned `#[expect(lint, reason = "…")]`. Use `#[allow]` with a reason only where the lint depends on features or tests.
- **`unsafe`:** only in files that carry a reasoned `#![expect(unsafe_code)]`, one operation per block, each with a `// SAFETY:` comment.
- **No new timeouts.** A duration that isn't the user's or the game's own is a design smell; look for the state or event that makes it unnecessary.
- **One word per thing,** from the Terms table in [architecture.md](architecture.md#terms).
- **Spelling and wrapping:** American English, which the typos gate enforces. Markdown isn't hard-wrapped: one paragraph per line.

## Names

For the SDK and the protocol crate, and for new code elsewhere.

- **A type is a noun for the thing it is:** `DaemonSession`, not `Linked`. A state enum is named for what it is the state of, its variants for the states: `ConnectionState::{Connecting, NoDaemon, Connected}`.
- **zenoh's things keep zenoh's words:** session, liveliness token, subscriber, queryable, declare, put and delete, link, transport. A word zenoh uses isn't reused for something else.
- **Constructors and conversions follow the [Rust API Guidelines](https://rust-lang.github.io/api-guidelines/naming.html):** `new`, `connect` or `open`, `from_*`, `with_*`; `as_*`, `to_*`, `into_*`. Never a lone preposition (`on`, `of`, `to`).
- **A `bool` method starts with `is_` or `has_`; an async method that waits for a condition, with `wait_`.**
- **A function is a verb for what it does:** `open_next_session`, not `next`.
- **Rustdoc opens with one sentence saying what the item is or does,** in the present tense and in these names. Why, and what zenoh does underneath, come after.
