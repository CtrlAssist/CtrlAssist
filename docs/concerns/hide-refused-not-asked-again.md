# A hide refused after a re-bind is not asked again

A pad the hiding service refuses to hide is grabbed instead, and the daemon notes that it wants hiding (see [the control side](../architecture.md#the-control-side)). A refusal because the daemon's user isn't in front of a seat, as when the daemon started before its user was at the seat, passes: it is asked again as a seat changes hands, which the daemon hears from logind. Any other refusal is not asked again until the pad next returns or its setup restarts. Asking again at each piece of work the daemon does was a loop, a hide asked without end where the service couldn't be reached, and was taken out.

One refusal is not asked again even when the pad returns: one the service makes after it has re-bound the pad's driver, which the daemon knows by the descriptor it asked with being dead. Each return of such a pad is of the service's own making, so asking at each was a loop too, the pad leaving and coming back for every program. It is no refusal for a moment either, but one that repeats for as long as its cause stands, as where a later udev rule undoes the hiding. That pad stays grabbed until its setup restarts.

**Risk.** Low. A grabbed pad still works in its setup; a game that reads pads' event nodes sees a second pad that says nothing, and the tray and `ctrlassist setups` say the pad is grabbed.

**Mitigation.** Stopping and starting the profile asks again.

**Closes when.** The service makes every refusal it can before it re-binds a pad's driver, so that none leaves a pad that can't be asked again; or such a refusal is found never to happen.

A joystick node hidden late is [its own concern](joystick-node-hidden-late.md), and a touchpad shown without a re-bind [another](touchpad-shown-without-rebind.md).
