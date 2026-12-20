# The hiding service's tests fail in a checkout with a long path

The hiding service's integration tests (`crates/ctrlassist-hider/tests/it/main.rs`) each bind a stand-in service's socket under cargo's `target/tmp`, at `hider-<process>-<number>.sock`. A Unix socket's path can be 107 bytes at most, so in a checkout whose `target/tmp` is longer than about 80 bytes, as a worktree nested a few directories down can be, every one of them panics as it makes the address, on an `unwrap` that says only "File name too long".

**What is known.** It was met once, in a deep worktree, during the review before 0.5.0. Nothing has changed it since. CI's checkout and the maintainer's are short enough.

**Risk.** Low. No shipped code is touched: the service's own socket is systemd's, at a fixed path. A contributor is the one who meets it, and the failure doesn't say which name.

**Mitigation.** A shorter checkout path, or `CARGO_TARGET_DIR` set to a short one.

**Closes when.** The tests bind under a short directory of their own, in the runtime directory say, or say what is wrong where the path is too long.
