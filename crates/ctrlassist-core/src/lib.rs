//! The routing model: pads in, virtual pads out, feedback back.
//!
//! Nothing here touches a device. A [`Graph`] is built from a [`GraphSpec`]
//! and stepped with pad states; it reports what each virtual pad should
//! change, and says which pads a virtual pad's feedback goes to. A
//! [`Router`] turns the games' rumble effects into one level per pad.
//! Audio nodes say whose speakers a virtual pad's sound reaches and whose
//! microphones it hears, without carrying any of it.
//!
//! The model is level-based: a node computes its output state from its
//! input states and a little state of its own, and the graph emits the
//! difference from what the virtual pad last held. That makes resyncs,
//! dropouts and switches the same computation as an ordinary event.
//! A pad's motion sensors and both touchpads are carried beside its controls,
//! each taken whole from one input and never diffed: a virtual pad that
//! carries them is written its whole state.

mod audio;
mod control;
mod demux;
mod feedback;
mod graph;
mod ids;
mod mux;

pub use audio::{AudioEnd, AudioMode, AudioRoute, AudioSpec, AudioSwitch, MAX_AUDIO};
pub use control::{
    AXES, BUTTONS, Contact, Control, Group, Kind, Layout, Motion, PadState, Touchpad, gamepad,
};
pub use demux::{DemuxConfig, DemuxFeedback, DemuxMode, MAX_OUTPUTS};
pub use feedback::{EFFECTS, Effect, EffectKey, FeedbackError, Level, Router};
pub use graph::{
    Change, Graph, GraphError, GraphSpec, Input, MAX_INPUTS, MAX_NODES, MAX_SINKS, MAX_SOURCES,
    NamedSwitch, NodeSpec, SourceSpec,
};
pub use ids::{AudioId, NodeId, SinkId, SourceId, SourceSet};
pub use mux::{Gyro, Mode, MuxConfig, MuxFeedback, Rule, Switch};
