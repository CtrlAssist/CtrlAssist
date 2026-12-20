# A pad plugged in while hidden has nodes open for a moment

A pad that reconnects while its setup has it hidden is a new device, and udev runs the events of its other nodes (a touchpad's, the motion sensors', a mouse node) beside its joystick node's, not after it. The rule hides them by a change event the joystick node's own event sends, so until that change event has run those nodes are as a stock machine leaves them: open to the seat user where they would be. A program that opens one in that time keeps it. The joystick node and the raw node are hidden as they are made ([the rule and its markers](../architecture.md#the-rule-and-its-markers)).

**What is known.** The order of the events was seen in the hiding service's virtual machine check, where the nodes are hidden once the change event has run. How long the gap is on a real machine wasn't measured; it is the time udev takes to run one more event, a few milliseconds. No program was seen to open a node in it.

**Risk.** Low. The nodes left open are not the gamepad: a game that polls for new devices could take a touchpad or the motion sensors of the real pad, and read them beside the virtual pad's, until the pad is next plugged in.

**Mitigation.** None.

**Closes when.** A program that opens input nodes as they appear is run beside a pad plugged in while hidden and takes none, or the rule hides those nodes as they are made.
