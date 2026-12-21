# A DualSense's own sidetone, by a factory command, for who asks for it

**The idea.** An option, off unless its owner turns it on for a pad they choose, that has a DualSense play its own microphone into its own headphones: a sidetone inside the pad, 12.6 ms from mouth to ear by the best of the sources found and 36.6 by another, where the best a setup can do through PipeWire is 156 ms and a clear echo ([the concern](../concerns/dualsense-audio-delay-on-usb.md)). And, by the same means, a setup's hearing of a pad taken from the pad's microphone 72 ms sooner than the one the pad gives a host.

**How it would be done.** By one of the factory's test commands, feature report `0x80` to the pad's raw node, device 6, action 4: twenty bytes that are the pad's table of routes, a place for each thing sound goes to and a value for where it comes from. `0x20` and `0x80` are the headset's microphone, each some 70 ms sooner than the one the pad gives a host. In the fifth place it becomes one of two things mixed into the headphones; in the ninth, the left channel the pad captures. [The intercom's plan](../plans/intercom.md#found-on-2026-12-21-a-microphone-72-ms-sooner-in-the-pads-table-and-a-sidetone-in-the-pad-at-52-ms) has what was sent and what was heard, on 2026-12-21.

**Why it was deferred.** It is a command Sony made for its factory and has published nothing of.

- **Found on one pad of one firmware,** a DualSense at `bcdDevice` 1.00. Another may number its routes otherwise, or take the same bytes for something else.
- **It isn't undone by command.** A nothing in a place leaves the place as it was, the values a pad starts with aren't known, and the pair a public tester sends for the headphones leaves them quieter than the pad's own. Only reconnecting the pad puts its table back.
- **It takes something away.** The sidetone takes the place of one of the two things mixed into the headphones, and what is played is heard lower beside it. No place was found that adds the microphone and keeps both.
- **Its neighbors can end a pad.** The same report, with other numbers, writes the codec's registers and stores to the pad's memory. A mistake of one byte in a device or an action is another command.
- **Not heard by anyone yet.** 12.6 ms is short enough to be heard as one's own voice, by a click and a passive headset; a headset with an amplifier of its own added 16 ms.
- **The table keeps more than a value a place,** so what one command leaves behind for the next isn't fully known.
- **Only on USB, as found.** Over Bluetooth the report needs a checksum and the pad's sound goes another way; nothing was tried there.

**What it would need, to be offered at all.** The command sent only to a pad its owner named, never by a profile's default, with what it does and that a reconnect undoes it said where it is turned on; the pad's firmware checked against the ones it was tried on, and refused on any other; the table's starting values found, so it can be put back as a setup stops; and the report built in one place that can build nothing but the path selector.

**What would bring it back.** Someone who wants it knowing all that; the same routes confirmed on other pads and firmware; or, better, Sony or the kernel's driver's maintainers saying which ordinary setting reaches the same thing, at which this stops being a factory's command and becomes a line of the pad's output report.
