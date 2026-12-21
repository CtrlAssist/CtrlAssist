# Throwaway programs from the intercom's spike

Kept on the plan's branch until a commit removes them before it merges, never for main: the programs that produced the findings in `docs/plans/intercom.md`, as they were run, so a finding can be run again. Each is a crate of its own with an empty `[workspace]`, outside the project's workspace, lints and gates.

- `level-probe`: `pipewire-native` making a mono null sink between a DualSense's capture and its own front pair, of the media class given, and setting its `channelVolumes` from numbers typed, each cubed. It subscribes to the node's `Props` and the card's `EnumRoute` and says when it is told of either. A quantum as a second argument asks for it by `node.latency`; `auto` has the adapter configure its own ports. Run on 2026-12-21 as `tail -f ctl.txt | level-probe Audio/Sink`, with levels appended to the file.
