# The live view of a pad no profile is running with

The window's LIVE group draws a pad as it is held, for a pad a running profile has: the daemon's input thread reads those pads and no others, and leaves what each holds for the mirror. A pad that is connected and free says only to start a profile with it. Drawn too, a free pad could be tried before any profile names it: whether its stick drifts, which button is which, whether it is the pad one thinks it is.

**What it would take.** The daemon opening a free pad for as long as its mirror is subscribed, and reading it: on the input thread, as a setup of one pad and no virtual pad, or on a thread of its own. Either way it is a reader with a life of its own beside the setups: it has to let the pad go the moment a setup wants it, which hides or grabs it, and take it up again when that setup stops, and it must never keep a pad open that the user has unplugged or asked to forget. A free pad isn't hidden, so the window could also read it itself, with the device crate's reader in the window; that leaves the daemon out, and puts kernel code in the window, which has none today.

**Why deferred.** The live view was built on what the input thread already reads, so that nothing new opens a pad. A reader for free pads is that new thing, and its hand-over to a starting setup wants a design.

**Would bring it in.** People wanting to try a pad before making a profile for it, or reports of a pad that behaves oddly where seeing it free would say whether the pad or the profile is at fault.
