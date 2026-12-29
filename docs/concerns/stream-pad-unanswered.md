# A streaming host waits on the daemon's answer for as long as the daemon is silent

A streaming host that asks the daemon about a client's pad keeps the pad from the game until it is answered ([the stream protocol](../book/src/reference/stream-protocol.md)). The daemon answers once its book knows the pad, and for a pad it knows and sets aside, as one of its own making, it answers that the stream keeps it: it looks at what the pad is by the nodes handed over, among the pads connected then. A pad it finds among none of them it says nothing of: udev may not have finished with the pad, or the daemon takes it for no pad, and it can't tell which.

What is left is that, and a daemon hung or wrong. Nothing in the daemon ends the host's wait, and nothing can: the wait is the host's.

**Risk.** Low. It takes a fault in the daemon while a stream runs. That controller then does nothing in the stream until the stream is started again or the daemon stops, which gives every pad back.

**Mitigation.** The daemon's answer for a pad it will never have, above. The host's own log says a pad was held back for the remapper and that none has answered.

**Closes when.** Moonshine has the changes offered to it, which bound its wait: it gives a pad to the game when no answer has come in half a second, and says so. That is built and checked in the fork ([the plan](../plans/moonshine.md)), and is not Moonshine's yet.
