# An identity for each virtual pad of a demux preset

The `unicast` and `multicast` presets make up to eight virtual pads, all of the one `identity`. The full form gives each sink its own, so one pad can be an Xbox pad to one game and a DualSense to another; the preset form can't say it.

It would be a list in the profile, `identity = ["xbox", "dualsense"]`, one for each output, and in the form a field that grows with Outputs, a row for each virtual pad, in the window, the tray and the terminal. The window already shows a virtual pad a row; the tray and the terminal have no field of that kind.

**Why deferred.** It is a new kind of field in three clients, and nobody has asked for it: a profile written by hand does it today.

**Would bring it in.** A request, or the form gaining a field that repeats for another reason.
