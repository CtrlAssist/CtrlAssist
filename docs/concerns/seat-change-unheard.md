# A seat changing hands opens a pad with nothing to say so

The daemon hears what a user may open of a pad from udev: a rule that opens or closes a node is applied at an event, and the daemon asks again at each. logind gives a seat's devices to the user of the session in front of it without one. It sets the ACL on each node as the session becomes active and takes it off as another does, and udev reports nothing. So a pad closed to the daemon's user when the daemon last asked can be open with the daemon none the wiser, and the other way.

What it costs: a profile that starts by itself, waiting for a pad that was closed as it connected, isn't prompted by the seat coming to its user. It starts at the next thing that prompts it, a pad plugged in or a change udev reports of one, since whether a pad is closed is asked afresh as a profile would start. And the pad's published state, the window's "Closed to you" among it, can be stale until then, either way. The case that meets it is a daemon up before its user is at the seat: one started by lingering, as a user who streams has, with pads already plugged in when they log in at the desk; and a seat switched between two users.

**Risk.** Low to moderate. Nothing starts that shouldn't, and nothing is opened that the user may not. A profile that should have started with the login waits, which to its user looks like the profile not starting by itself. Before a pad's being closed was asked at all, the same profile started as the pad connected and was held for a pad it couldn't open, and nothing brought that pad back at the login either.

**Mitigation.** None. The daemon watches nothing of logind's; only the hiding service asks it, once for each request.

**Closes when.** The daemon hears its user's session come to the front of a seat or leave it, from logind's monitor as the hiding service reads logind or over the bus, and asks again of every connected pad then; with a check in the daemon's virtual machine, where a seat can be switched.
