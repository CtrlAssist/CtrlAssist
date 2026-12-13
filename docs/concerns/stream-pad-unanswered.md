# A streaming host waits on the daemon's answer for as long as the daemon is silent

A streaming host that asks the daemon about a client's pad keeps the pad from the game until it is answered ([the stream protocol](../book/src/reference/stream-protocol.md)). The daemon answers once its book knows the pad, and for a pad the book will never have, one it sets aside or takes for no pad, it answers that the stream keeps it: it looks at what the pad is by the nodes handed over, among the pads connected then. So a daemon that works answers for every pad it is handed a node of.

What is left is a daemon that doesn't: one hung, or wrong, or asked about a pad it was handed no node of. Nothing in the daemon ends the host's wait, and nothing can: the wait is the host's.

**Risk.** Low. It takes a fault in the daemon while a stream runs. That controller then does nothing in the stream until the stream is started again or the daemon stops, which gives every pad back.

**Mitigation.** The daemon's answer for a pad it will never have, above. The host's own log says a pad was held back for the remapper and that none has answered.

**Closes when.** The host bounds its own wait: Moonshine, with the changes offered to it, gives a pad to the game when no answer has come in a short while, and says so. That is in the plan for the fork ([the plan](../plans/moonshine.md)).
