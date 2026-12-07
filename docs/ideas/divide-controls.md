# One pad's controls shared out among several virtual pads

A demux sends the whole of its input to one output or to all. It can't send some controls to one virtual pad and the rest to another: a flight stick's stick as one pad and its throttle and hat as a second, for a game that takes two (legacy issue #53), or a pad's two halves as two players' pads.

It would be a demux mode whose rule is per group, as a mux's is: each group of the layout named an output, the rest resting there. The profile's full form would say it as a table on the node, the daemon's form as a choice of a few ready splits, and feedback would go back from whichever outputs a game rumbles.

**Why deferred.** It is a new kind of rule in the routing model, and no pad that wants it is on hand: the case asked for is a flight stick, which isn't modeled yet ([`non-gamepad-pads.md`](non-gamepad-pads.md)).

**Would bring it in.** A pad to try it with, or a second request.
