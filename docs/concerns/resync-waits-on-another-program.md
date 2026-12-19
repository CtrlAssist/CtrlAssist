# A resync after dropped events can wait on another program

When the kernel drops events from a pad, the input thread reads the pad's whole state from its event node to catch up, as the evdev crate does after `SYN_DROPPED` (`Pad::read` in `crates/ctrlassist-device/src/pad.rs`). Those requests take the node's lock in the kernel, which any other request on the same node holds while it runs. The one request known to run long is a rumble effect's upload or update on a pad another program made through uinput: it waits for that program's answer, up to 30 seconds ([the input thread](../architecture.md#the-input-thread)). The daemon keeps its own such requests off the input thread for that reason. Another program's are not its to keep off.

**What is known.** Read in the kernel's source and the crate's, when the workspace was reviewed; never seen. It takes all of: a pad made through uinput by a program that has stopped answering, a second program with that pad's node open and uploading an effect to it, and events dropped on that node at the same time.

**Risk.** Low in likelihood, high in cost: while it waited, every setup would stop, since one thread carries all input. A pad the hiding service has hidden is closed to other programs, which leaves a pad only grabbed, and a program that had it open before it was hidden.

**Mitigation.** None.

**Closes when.** The resync is taken off the input thread, as a pad's effect upload was, or a pad another program made is shown not to be read this way.
