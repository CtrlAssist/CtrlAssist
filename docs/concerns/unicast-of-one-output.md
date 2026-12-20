# A unicast of one output keeps the Mode button from the game

The `unicast` preset takes from 1 to 8 `outputs`, and with one it still has its switch: the Mode button hands the pad to the next virtual pad, which is the same one, and the game never sees the button.

**What is known.** Run in the routing core, with no pads: a unicast demux of one output, the Mode button and a face button held, puts out the face button and not Mode.

**Risk.** Low. One pad as one virtual pad is what the `disguise` preset is for, which has no switch; the form still lets Outputs be set to 1 for a unicast, where the button is lost with nothing said.

**Closes when** a unicast of one output has no switch, or the profile's check and the form refuse fewer than two outputs for it.
