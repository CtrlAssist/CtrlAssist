# A free pad's raw node for identify, where the seat user can't open it

`identify` blinks a free DualSense's or DualShock 4's lights, and plays a DualSense on Bluetooth its tone, by the pad's raw node, which the daemon opens by its path. CtrlAssist's own rule gives a `playstation` pad's raw node to the hiding service's group and not to the seat user. So the daemon opens it only where another package's rule gives the seat user the node, as Steam's does; elsewhere the pad is buzzed, played the tone into its sound card on USB, and no more.

**The direction chosen:** the hiding service hands the daemon the node open, as it hands over the nodes of a pad it hides. Only CtrlAssist has the pad then. The Moonshine work (#120) hands the daemon a stream's pads open in the same way, raw node and all, so the two are to be built as one: the daemon's `raw_node` and `event_node`, each a function of its own for this, are where a handed descriptor is taken in place of an opened path. Chosen by the maintainer on 2026-12-17 and again on 2026-12-18.

**The other way, not taken:** a udev rule of CtrlAssist's that gives the seat user the node, as Steam's does. It is a few lines, needs no service and so works in the Flatpak, and adds nothing where Steam's rule is installed already. Its cost is that every program the seat user runs can then write the pad's lights, motors and speaker and read its reports, a pad a setup has hidden included, which is a way around hiding. Steam has no service of its own to ask, which is why a rule is its way.

**Why deferred.** The case is narrow: a free PlayStation pad on a machine without Steam's rule, which still buzzes. What the service's request is, a node handed over or a report written by the service, is open, and is better settled with the Moonshine work's hand-over than before it.

**Would bring it in.** The Moonshine work merging, or someone without Steam whose free DualSense doesn't blink.
