# A Steam Controller's battery was tried against stand-ins only

A Steam Controller a setup holds has no battery in the kernel, its driver taking that away with its input devices while the raw node is open, so its level is the one in its own battery report ([the architecture](../architecture.md#battery)). A virtual Steam Controller says its setup's lowest battery in a report of the same layout.

**What is known.** Both ends were run against the test crate's fakes, bound by the kernel's own `hid-steam` on Linux 7.3.9: a held fake's report reaches the published pad, and the driver reads a virtual pad's report as the level and state given. The report's layout is the driver's and SDL's, read in source.

**What is not.** Nobody here has the pad. Not seen: how often a real one sends its battery report, and whether at all while nothing changes; what it says on its Puck and over Bluetooth; and what Steam makes of a virtual one's level. The voltage a virtual pad's report carries is made up from the level, and its temperature a room's.

**Risk.** Low. A real pad that sends no battery report while held shows the level from before the setup took it, until it is let go.

**Closes when.** A real Steam Controller has been held by a setup and its battery seen to follow, on its cable and its Puck. It goes with [the checks owed on hardware](hardware-checks-owed.md).
