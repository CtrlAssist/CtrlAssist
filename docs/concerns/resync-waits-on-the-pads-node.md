# A resync after dropped events can wait on whatever holds the pad's node

When the kernel drops events from a pad, the input thread reads the pad's whole state from its event node to catch up, as the evdev crate does after `SYN_DROPPED` (`Pad::read` in `crates/ctrlassist-device/src/pad.rs`). Those requests take the node's lock in the kernel, which any other request on the same node holds while it runs. The one request known to run long is an update of a rumble effect on a pad another program made through uinput: it waits for that program's answer, up to 30 seconds. The daemon makes such updates itself, on a thread of the pad's own so that the input thread never does ([the input thread](../architecture.md#the-input-thread)); the lock that thread holds meanwhile is the one a resync wants. Another program's slow request on a real pad's node would hold it the same way.

**What is known.** Read in the kernel's source and the crate's, when the workspace was reviewed; never seen. It takes a pad made through uinput by a program that has stopped answering, a game's rumble sent to that pad through a setup, and events dropped on its node while the update waits.

**Risk.** Low in likelihood, high in cost: while it waited, every setup would stop, since one thread carries all input. A pad another program makes is never hidden, only grabbed, so the hiding service changes nothing here.

**Mitigation.** None.

**Closes when.** The resync is taken off the input thread, as a pad's effect was, or a pad whose node is held is shown to be read without waiting on it.
