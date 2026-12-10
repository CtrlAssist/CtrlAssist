# A DualSense paired over Bluetooth was never sent a game's lights and trigger effects

A hidden DualSense on Bluetooth is written whole output reports, as one on USB is ([feedback on a virtual pad](../architecture.md#the-playstation-identity)): the same settings wrapped in the Bluetooth report, with its sequence number and checksum. No real DualSense paired to the machine over Bluetooth has been behind a virtual DualSense with a game running, and no trigger effect has been sent to a pad on Bluetooth by any route.

**What is known.** The wrapped report was seen to work one way round. On 2026-11-22 a game streamed through Moonshine 0.16.1 to Moonlight on a tablet, with a DualSense and a DualShock 4 paired to the tablet and a virtual DualSense in front of Moonshine's two virtual pads, which the kernel takes for DualSenses on Bluetooth: the lightbar colors the game set showed on both real pads, every rumble was told to both, and the daemon's log had no write refused. That is the daemon's report as the kernel's driver and Moonshine read it, not as a pad's own firmware does, and the game set no trigger effect.

**Risk.** Low to medium. A report a real pad doesn't take would show at once, as lights and triggers that don't follow the game, or as rumble that stops, since rumble travels in the same report; but only to someone with a DualSense on Bluetooth, which is how many are used.

**Mitigation.** The report's layout, sequence and checksum have unit tests, and a test writes the daemon's reports to a stand-in for a DualSense on Bluetooth (a uhid device on that bus, bound by the kernel's PlayStation driver) and holds them to the shape of the reports the driver itself writes it.

**Closes when.** A real DualSense paired to the machine over Bluetooth has been hidden behind a virtual DualSense while a game sets the lightbar and a trigger effect, and the pad showed the color, gave the effect and rumbled. The same sitting can settle [the last report over Bluetooth](rest-over-bluetooth.md) and [a DualSense's motion over Bluetooth](motion-untried-transports.md).
