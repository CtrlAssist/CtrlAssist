# Draft: a remapper on the host for the client's gamepads

For hgaiser/moonshine, as an issue, right after [the first](isolation.md). Not posted.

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

When Moonshine makes a sandbox it connects to that socket, if something is listening. For each gamepad the client connects, it tells the remapper, passes it the gamepad's device nodes as open descriptors, and holds the gamepad back from the sandbox until the remapper says whether it has it. The remapper names the nodes of a controller it made, and Moonshine takes that device into the sandbox. With no remapper listening, with one that has gone, or with one that doesn't answer within half a second, the application gets the client's gamepads exactly as it does today.

Nothing about it is CtrlAssist's: the remapper is a small [Varlink](https://varlink.org) service, and any remapper could be one.

### The interface

The remapper is a Varlink service on that socket:

```varlink
interface io.github.ctrlassist.Remapper

# A client's controller, by its index in the session, and whether the remapper has it.
type Pad (index: int, claimed: bool)

# A session, and the tag its devices carry at the start of their phys. It lasts as long as
# the connection it was begun on, which the three calls below are made on.
method Begin(tag: string) -> ()
# A controller has come, with the address its input device reports. It is held back until
# Watch says whose it is.
method Pad(index: int, address: string) -> ()
# A device node of that controller, open: the fd'th descriptor passed beside the call is on it.
method Node(index: int, path: string, fd: int) -> ()
# That controller has gone.
method Gone(index: int) -> ()
# What changes for the session with that tag, a reply for each change: a controller the
# remapper has, or has no more, or a node of a controller it made for the session, which the sandbox gets every node of.
# [Supports 'more' flag]
method Watch(tag: string) -> (pad: ?Pad, output: ?string)

# No session was begun on the connection, or none has the tag.
error NoSession ()
```

Varlink is call and reply, and a connection whose replies stream takes no further call, so Moonshine makes two connections: one it calls `Begin`, `Pad`, `Node` and `Gone` on, the last three one way, and one for `Watch`. A descriptor is passed as systemd's services pass one, as ancillary data with the first byte of its call. `varlinkctl introspect` on the socket prints the interface.

A remapper can change its mind at any time: a reply that claims a gamepad the sandbox already has takes it out, and one that doesn't puts it back, so a remapping can start and stop in the middle of a game. The remapper gives its own controller the session's tag at the start of its `phys`, so the udev rule closes it to the desktop like the stream's own.

### Why this shape

- **Descriptors, not permissions.** With the first proposal a session's nodes are closed to the user's own programs. Handing the remapper open descriptors keeps them closed to everything else, and needs no rule, group or capability for the remapper.
- **Moonshine connects, the remapper listens.** The remapper is a per-user service that is there before and after any session; Moonshine's sandbox comes and goes. Moonshine tries the socket again each second while it has a sandbox and no connection, and at once when the socket appears.
- **By the remapper's word, not a tag.** The remapper's controller comes into the sandbox because the remapper, on a socket in the user's own runtime directory, named it. Nothing comes in for its `phys`.
- **Never worse than today.** Every failure ends with the application holding the client's own gamepads. The cost when a remapper is configured and silent is a bounded wait of half a second for a gamepad at connect; in my runs an answer takes a few milliseconds.

### The branch

[`remapper-2`](https://github.com/CtrlAssist/moonshine/tree/remapper-2), on `isolation` ([compare](https://github.com/CtrlAssist/moonshine/compare/isolation...remapper-2)): `src/sandbox/remapper.rs` (some 530 lines without its tests: the proxy for the interface, the task that holds the connections, the watch for the socket, and what the device task keeps of each gamepad), the device task holding back and releasing nodes, the option, and its section in TIPS.md. One new dependency, [zlink](https://crates.io/crates/zlink), on the tokio runtime Moonshine already has: ten crates more are built.

### How it was checked

- Moonshine's own `cargo fmt`, `clippy -D warnings` and tests.
- NixOS VM checks in CtrlAssist's repository ([`packaging/nix/moonshine`](https://github.com/CtrlAssist/CtrlAssist/tree/docs/moonshine-plan/packaging/nix/moonshine)), two users streaming at once: `handoff` and `handoff-plain` with `moonshine-sandbox-test`, and `server` with `moonshine-session-test` reading a real configuration file. They cover a session with no remapping, one started and stopped mid-session with an SDL that stays running, a remapper killed and restarted mid-session, one that connects and never answers, and motion, touchpad, rumble and lightbar passing through a remapped DualSense both ways.
- On my machine (NixOS, Moonlight on Android, a DualSense and a DualShock 4, Steam and a game): remapping started and stopped mid-stream, the remapper stopped and started mid-stream, rumble and lightbar from a game.
- Not checked: any distribution but NixOS; more than two controllers; a client other than Moonlight on Android.

### What I'd like your view on

- **Whether you want this in Moonshine at all.** It is an extension point for other people's programs, and yours to carry afterwards.
- **The option.** A path in the configuration is the least magic. Moonshine could instead look in a well-known place in the user's runtime directory with no configuration, which is friendlier and less explicit.
- **The half second,** and whether it should be an option.
- **The interface's name.** I called the other side a "remapper" and put the interface under CtrlAssist's name, `io.github.ctrlassist.Remapper`, for want of a better one. It is Moonshine's interface, which remappers serve, so a name of yours would suit it better; it is easy to change now and hard later.
- **Varlink, or plain lines of JSON.** I built it first as one JSON object a line with a descriptor beside it, on one connection, with nothing new for Moonshine to depend on ([that version](https://github.com/CtrlAssist/moonshine/tree/2d3df30)), and then moved to Varlink. What Varlink took: two connections where there was one, since both sides speak unprompted; a task on the runtime to hold them, the device task being a `poll` loop on a thread of its own; about a hundred lines more; and zlink, which is at 0.10 with a breaking release most months. What it gave: a described interface that `varlinkctl` can read and call, named errors, no `sendmsg` by hand in Moonshine, no matching of descriptors to lines in the remapper (which I got wrong twice), and no version handshake of my own. Answers are as quick either way. I'd go back to the lines if you would rather not carry the dependency.
- **Rumble and other output to a claimed gamepad** goes through the descriptors the remapper was handed, so Moonshine does nothing for it. I mention it because it is the part I expected to need more and didn't.

CtrlAssist's side of this is on [a branch](https://github.com/CtrlAssist/CtrlAssist/tree/docs/moonshine-plan), with the interface as its daemon serves it written up in its book.
