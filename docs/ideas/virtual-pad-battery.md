# A virtual pad's battery, from its inputs

A virtual DualSense says it is full and on a cable, always. So a launcher that shows a controller's battery shows none for a setup's virtual pad, or a full one, whatever the pads behind it have left. Seen in Steam through a Moonshine stream: the client's own pad, which Moonshine makes as a Bluetooth DualSense with the client's charge, has a level, and the setup's virtual pad beside it has none.

CtrlAssist could carry its inputs' charge to the virtual pad: read from each input as the kernel has it (a `power_supply` under the pad's device, where its driver makes one), and written into the virtual pad's reports. A virtual pad with more than one input shows the lowest of them, the pad that will be gone first, and says it is charging only when each is.

**Why deferred.** It is no part of what a setup is for, and what makes a launcher show a level is not known: Steam shows none for a DualSense on a cable that is full, and whether it shows one for a pad on a cable that says it is discharging, or only for one on Bluetooth, hasn't been tried. A virtual DualSense on Bluetooth is another report layout, with a checksum, and another identity to keep. An Xbox identity through uinput has no battery to say at all.

**Would bring it in.** People who play through a stream, or with wireless pads on the desk, asking where the battery went; or a launcher's warning of a low battery being missed for a pad that then went mid-game.
