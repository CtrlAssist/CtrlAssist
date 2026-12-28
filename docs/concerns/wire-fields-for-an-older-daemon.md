# Wire fields that allow for an older daemon

The project keeps no compatibility with what came before: a client and a daemon of different release lines refuse each other by the check of versions ([control plane](../architecture.md#control-plane)), so a field either side sends is there for the other to read. Three fields are written as though it might not be, each with a default for a daemon "too old to report it":

- **`Daemon::config`** (`crates/ctrlassist-protocol/src/payload.rs`): "Empty from a daemon that doesn't report it". The About pane reads an empty one as a daemon that doesn't pass its directory on (`crates/ctrlassist-gui-app/src/about.rs`).
- **`Setup::start`** (the same file): "The number is 0 from a daemon too old to report it".
- **`UpdateReport::start`** (`crates/ctrlassist-protocol/src/rpc.rs`): the same, and the tray has a branch for an answer of 0 (`crates/ctrlassist-tray/src/state.rs`).

The rpc's `ServiceInfo`, read with defaults so that a client can read any daemon's version, is the one place that has to: it is what the check of versions is made from. The many fields left out when empty (`skip_serializing_if`) are not at issue either; they mean absent, not older.

**Risk.** Low. Nothing misbehaves: the branches are dead while the versions are compatible, which the check holds them to. The cost is code that reads as a promise the project doesn't make, and a reader who extends it.

**Mitigation.** None.

**Closes when.** The three are plain, required fields, and the branches that read their defaults are gone.
