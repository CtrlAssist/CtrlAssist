# A free PlayStation pad is told apart in full only where another's rule opens its raw node

`identify` blinks a free DualSense's or DualShock 4's lights, and beeps a DualSense on Bluetooth, by opening the pad's raw node for as long as it lasts. On a clean machine that node is root's alone ([the table](../architecture.md#permissions-on-a-clean-machine)), and CtrlAssist's rule doesn't give it to the seat user: where it opens, it opens by a rule that isn't CtrlAssist's, as Steam's or Sunshine's. Everything [seen of a free pad's raw node](../architecture.md#a-free-dualsenses-raw-node) was seen on a machine with such a rule.

Without one the node doesn't open, and the pad is buzzed and nothing more, with nothing said: a raw node that can't be opened is passed over silently. A pad a setup has hidden doesn't depend on it, the hiding service handing its raw node out, and a DualSense on USB still beeps, through its sound card.

Not seen: a package on a machine with no such rule. A free DualSense on USB was reported once, from the Flatpak, to buzz without blinking, with nothing in the journal; its node was readable when looked at after, and it blinked every time since.

**Risk.** Low: nothing fails, and a pad that only buzzes is still told apart. What it costs is a feature that works on the maintainer's machine and on most with Steam, and not on a clean one, with no word of why.

**Mitigation.** None. Giving the seat user a PlayStation pad's raw node by a rule of CtrlAssist's own would let any program of theirs read the pad raw and write to it, on machines that keep hidraw closed today, which is what the hiding service handing out descriptors is there to avoid; the Steam Controller's grant was made as an exception, with [a concern of its own](steam-raw-node-grant.md).

**Closes when.** It is tried on a machine with no rule but CtrlAssist's, and then one of: the guide says a free PlayStation pad only buzzes there, and the daemon says once that the raw node wouldn't open; or the hiding service hands out a free pad's raw node for an `identify`, as it does a hidden pad's.
