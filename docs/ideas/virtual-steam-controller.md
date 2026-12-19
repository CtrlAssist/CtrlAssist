# What the virtual Steam Controller leaves undone

The Steam Controller identity is built: a virtual pad made through uhid, bound by the kernel's `hid-steam`, and taken by Steam as a real one is ([the architecture](../architecture.md#virtual-pads), and the guide's Steam Controller page). Two things it doesn't do:

- **Either player's touch.** The stick and grip touches follow whichever pad gives the motion. A profile's choice to take a touch from either pad instead would let a helper switch on, by resting a thumb, the gyro aiming of a player who can't keep theirs there.
- **Typing and pointing from the virtual pad.** A real Steam Controller types and points by itself while nothing uses it. The virtual one never does; Steam makes a desktop's keys and pointer from the virtual pad's trackpads itself. A virtual pad that did it with no Steam running would be lizard mode for two pads merged.

**Why deferred.** Neither was asked for, and the identity itself has yet to be played through with a real pad behind it.

**Would bring it in.** Someone who aims by gyro and can't rest a thumb on the stick, for the first; a desktop driven from the couch with no Steam, for the second.
