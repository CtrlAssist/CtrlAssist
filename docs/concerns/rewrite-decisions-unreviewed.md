# Decisions of the rewrite that the maintainer has not reviewed

The rewrite was built through several points where it was to stop for the maintainer, and each choice made at one was noted for review afterward. Those below have no review recorded. Each is as the code stands, and is described where its link leads; what is said here is the choice and what else was on the table.

**Pads**

- **The controller database** is a snapshot of SDL_GameControllerDB's Linux entries, compiled in under its zlib license, with a file of the user's laid over it ([Pads](../architecture.md#pads)). Set aside: fetching it at run time, and shipping none. A line's SDL hints (`crc`, `hint`, `sdk`, `type`, `face`) are ignored.
- **A pad's key** on the wire is a hash of the id the pad is known by, which a client can work out for itself (`crates/ctrlassist-protocol/src/keys.rs`). The other way was an id minted for each pad and stored, which would survive a pad changing what it reports.
- **Two pads that report nothing to tell them apart** share one entry, connected while either is, and `identify` identifies the first.
- **A pad a setup uses can't be forgotten,** connected or not, and a second setup that wants it is refused with `pad-in-use`.
- **The generic identity's numbers** are the sample ones 0.4.0's virtual pad had ([Virtual pads](../architecture.md#virtual-pads)), which are the `evdev` crate's and not the project's. Numbers of its own were left as a question for a release, and 0.5.0 went out with these.
- **Sony's report descriptor ships** in the repository and the binaries, as the maintainer chose ([The PlayStation identity](../architecture.md#the-playstation-identity)), and `NOTICE` says so beside the trademark line. Whether the project may distribute it was left as the maintainer's judgment and none is recorded.

**Profiles and setups**

- **The profile format** ([Profiles](../architecture.md#profiles), and the guide's Configuration Files): a preset can't be mixed with the full form's tables; a pad is named by its address, its full id or `model:<vendor>:<product>` in hex, there being no table of model names; names are lowercase letters, digits and hyphens; a mux's rules are overridden for a kind of group and not for one group; and a key the schema doesn't know is an error, so a typo is caught and an older daemon refuses a newer profile outright.
- **Two sources that name one model** each take a different pad of it, and keep to that pad ([the control side](../architecture.md#the-control-side)). Set aside: refusing a profile whose model matches more than one pad.
- **A start that fails leaves nothing behind;** failed is for a setup that ran and stopped working. The other way was to list every failed start until it is cleared.
- **Without the hiding service a setup starts anyway,** its pads grabbed and said to be so ([Without the hiding service](../architecture.md#without-the-hiding-service)). The other way was to refuse a setup whose pads can't be hidden, so that none is half hidden without being asked for.
- **Steam's blacklist** ([Without the hiding service](../architecture.md#without-the-hiding-service)) is edited as text, the one line, with no parser for the file, and an entry the user already had is never taken out.
- **What makes a change to a running setup live** is that the profile as kept has the setup's virtual pads, as many and of the same identities in order; everything else, its pads among it, is taken as the setup runs.
- **`select`** takes a node by its name in the profile and a choice by name, by place, or none for the next.

**Clients**

- **`validate` is an rpc,** though the command could check a profile with the same code: one answer to whether the daemon would take it, at the cost of needing the daemon to check a file.
- **Shell completion** asks the daemon for pads, profiles and setups, gives up after 600 ms, and always asks the default socket, since it runs before `--socket` is read.
- **The tray says a pad can't rumble** for any such pad in a setup that starts, whether or not the profile sends rumble to it ([The tray](../architecture.md#the-tray)).

**Tests**

- **Fake pads keep vendor `1209`** with products registered to nobody. Moving them into the range pid.codes sets aside for testing was offered and not taken up. A daemon ignores them unless asked not to ([testing](../testing.md)), but Steam adopts each one while the suite runs.

**Reading.** The contributing guide was written for the maintainer to read through, and no read of it is recorded.

**Risk.** Low for most: each was the plainer of the choices on offer and has been lived with since. The profile format and a pad's key are the ones that cost more to change after a release than before, and the descriptor is a question of what may be distributed, not of code.

**Mitigation.** None is needed beyond the read.

**Closes when.** The maintainer has gone through the list, and each entry is kept, with nothing more to say of it here, or changed.
