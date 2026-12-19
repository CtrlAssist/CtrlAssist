# ctrlassist-core

CtrlAssist's routing model: pad states in, changes on virtual pads out, and where feedback goes on the way back. No device, async or serialization code, and no dependencies.

- `control`: controls, pad state, groups and layouts.
- `ids`: what a graph numbers its parts by, a source, a node, a sink and an audio node each with a type of its own, and a set of sources.
- `mux`, `demux`: the two nodes. A mux mode is a table of merge rules per group kind.
- `audio`: the audio nodes, which carry no sound: each says which of its pads a virtual pad's speaker or microphone end is joined to now.
- `graph`: validation, dependency order, and the step.
- `feedback`: the games' rumble effects, turned into one level per pad.

The model and the reasons for it are in [the architecture](../../docs/architecture.md#the-core-model). `examples/bench.rs` times a step.
