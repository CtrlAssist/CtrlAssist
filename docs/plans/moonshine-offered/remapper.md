# Draft: a remapper on the host for the client's gamepads

For hgaiser/moonshine, as an issue, once [the first](isolation.md) has an answer. Not posted.

---

**Title:** Let a remapper on the host read the client's gamepads and put its own in the sandbox

Since 0.20 the application runs in a sandbox that gets only the stream's gamepads. That shut out programs on the host that sit between a controller and a game: they can't read the client's gamepads (closed to the desktop's user, rightly), and the controller they make never reaches the game. I maintain one, [CtrlAssist](https://github.com/CtrlAssist/CtrlAssist), which merges two controllers into one so that a second person can help someone play, and people use it over Moonlight. I'd like to propose a small, general way for Moonshine to work with such a program, and I have it working on a fork.

This builds on the changes in #NNN (the `isolation` branch), and assumes them.

### The idea

A new option names a socket:

```toml
[sandbox]
remapper = "/run/user/1000/ctrlassist/moonshine.sock"
```

When Moonshine makes a sandbox it connects to that socket, if something is listening. For each gamepad the client connects, it tells the remapper, passes it the gamepad's device nodes as open descriptors, and holds the gamepad back from the sandbox until the remapper answers `claim` or `keep`. The remapper names the nodes of a controller it made, and Moonshine takes that device into the sandbox. With no remapper listening, with one that has gone, or with one that doesn't answer within half a second, the application gets the client's gamepads exactly as it does today.

Nothing about it is CtrlAssist's: the protocol is a few JSON lines, and any remapper could speak it.

### The protocol

One JSON object a line, each with a `type`. A reader skips a type or a field it doesn't know.

| From | Message | Says |
|---|---|---|
| Moonshine | `{"type":"hello","version":1,"tag":"moonshine/1000/moonshine/"}` | A session, and the tag its devices carry. |
| Moonshine | `{"type":"node","index":0,"path":"/dev/input/event7"}` | A device node of the client's controller `index`, with an open descriptor on it passed beside the line (`SCM_RIGHTS`). |
| Moonshine | `{"type":"pad","index":0,"address":"00:11:03:e8:00:00"}` | A controller has come, and is held back until answered. |
| Moonshine | `{"type":"gone","index":0}` | That controller has gone. |
| remapper | `{"type":"claim","index":0}` | It has the controller: keep it out of the sandbox. |
| remapper | `{"type":"keep","index":0}` | It does not: the sandbox gets it. |
| remapper | `{"type":"output","path":"/dev/input/event9"}` | A node of a controller it made for the session: the sandbox gets every node of that device. |
| remapper | `{"type":"unsupported","version":1}` | It speaks that version, and not the one in the `hello`. |

A remapper can change its mind at any time: a `claim` for a gamepad the sandbox already has takes it out, and a `keep` puts it back, so a remapping can start and stop in the middle of a game. The remapper gives its own controller the session's tag at the start of its `phys`, so the udev rule closes it to the desktop like the stream's own.

### Why this shape

- **Descriptors, not permissions.** With the first proposal a session's nodes are closed to the user's own programs. Handing the remapper open descriptors keeps them closed to everything else, and needs no rule, group or capability for the remapper.
- **Moonshine connects, the remapper listens.** The remapper is a per-user service that is there before and after any session; Moonshine's sandbox comes and goes. Moonshine tries the socket again each second while it has a sandbox and no connection, and at once when the socket appears.
- **By the remapper's word, not a tag.** The remapper's controller comes into the sandbox because the remapper, on a socket in the user's own runtime directory, named it. Nothing comes in for its `phys`.
- **Never worse than today.** Every failure ends with the application holding the client's own gamepads. The cost when a remapper is configured and silent is a bounded wait of half a second for a gamepad at connect; in my runs an answer takes a few milliseconds.

### The branch

[`remapper-2`](https://github.com/CtrlAssist/moonshine/tree/remapper-2), one commit on `isolation` ([compare](https://github.com/CtrlAssist/moonshine/compare/isolation...remapper-2)): `src/sandbox/remapper.rs` (some 400 lines: the connection, the watch for the socket, the messages), the device task holding back and releasing nodes, the option, and its section in TIPS.md. No new dependency.

### How it was checked

- Moonshine's own `cargo fmt`, `clippy -D warnings` and tests.
- NixOS VM checks in CtrlAssist's repository ([`packaging/nix/moonshine`](https://github.com/CtrlAssist/CtrlAssist/tree/docs/moonshine-plan/packaging/nix/moonshine)), two users streaming at once: `handoff` and `handoff-plain` with `moonshine-sandbox-test`, and `server` with `moonshine-session-test` reading a real configuration file. They cover a session with no remapping, one started and stopped mid-session with an SDL that stays running, a remapper killed and restarted mid-session, one that connects and never answers, and motion, touchpad, rumble and lightbar passing through a remapped DualSense both ways.
- On my machine (NixOS, Moonlight on Android, a DualSense and a DualShock 4, Steam and a game): remapping started and stopped mid-stream, the remapper stopped and started mid-stream, rumble and lightbar from a game.
- Not checked: any distribution but NixOS; more than two controllers; a client other than Moonlight on Android.

### What I'd like your view on

- **Whether you want this in Moonshine at all.** It is an extension point for other people's programs, and yours to carry afterwards.
- **The option.** A path in the configuration is the least magic. Moonshine could instead look in a well-known place in the user's runtime directory with no configuration, which is friendlier and less explicit.
- **The half second,** and whether it should be an option.
- **The protocol's name and versioning.** I called the other side a "remapper" and put a `version` in the `hello`; both are easy to change now and hard later.
- **JSON lines, or Varlink.** The wire format is deliberately small: one JSON object a line and a descriptor beside it, with nothing new for Moonshine to depend on. [Varlink](https://varlink.org) would be the standard alternative, as systemd passes descriptors over it in its own services, and it would give a remapper's author a described interface, named errors and `varlinkctl` to try it with. It costs more than it looks here, though. Varlink is call and reply, and both sides of this speak unprompted (Moonshine says a controller has come; the remapper claims it, keeps it or changes its mind whenever it likes), so it would become two connections: a streamed subscription for the controllers and another for the remapper's calls. And the Rust implementation I'd reach for, [zlink](https://crates.io/crates/zlink), has no blocking API, where the device task is a `poll` loop on a thread of its own with no async runtime; it is also at 0.10 with a breaking release most months. I kept to JSON lines for those reasons and would move to Varlink if you prefer it.
- **Rumble and other output to a claimed gamepad** goes through the descriptors the remapper was handed, so Moonshine does nothing for it. I mention it because it is the part I expected to need more and didn't.

CtrlAssist's side of this is on [a branch](https://github.com/CtrlAssist/CtrlAssist/tree/docs/moonshine-plan), with the protocol as its daemon reads it written up in its book.
