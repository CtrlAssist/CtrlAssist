# A DualSense's audio haptics stay silent after the kernel has rumbled it

**What happens.** On a pad that a setup only grabs, a game's sound for the actuators is felt until the first ordinary rumble, and then no more, until something else has the kernel's driver write to the pad. Ordinary rumble always works. It matters only to a game that does both.

**Who meets it.** A setup with no hiding service to hide its pads, as the Flatpak has none, or whose profile has `hide = "grab"` or `"none"`. A pad the hiding service hides is rumbled by the daemon's own reports, which give the actuators back.

**Why.** One bit of the pad's output report, haptics select, has the actuators play rumble and not sound, for as long as the last report set it. `hid-playstation` sets it whenever the rumble's strength changes, to nothing included, so a rumble ended leaves it set. Its history gives no reason, and reads as if the actuators' sound had been out of its scope. SDL's driver sets the same bit only while a motor runs, and says that leaving it off restores audio haptics. Measured over USB on 2026-12-15, by the pad's microphone, a 250 Hz tone on the actuators:

| | |
|---|---|
| No rumble yet | -39 dB |
| While the kernel rumbles it | -83 dB |
| After that rumble, and a second later | -83, -80 dB |
| After a report that sets nothing | -39 dB |

**The ways out.**

- **The kernel's driver.** It would leave the bit out where both motors are to stop. The pad's own stop needs no more: the daemon stops a rumble so. A change that does it is kept on the branch `spike/pad-audio`, under `kernel-rumble`, and was tried on 2026-12-15 on Linux 7.3.7 in a virtual machine with a fake DualSense, of the newer firmware and the older: with it the report that ends a rumble carries none of the rumble's flags, and the ones that start one are as they were. That report is the one that gave a real pad's actuators back. The changed driver itself has not been run with a real pad, and nothing has been sent to the kernel's list.
- **The daemon, for a grabbed pad.** One report that sets nothing, after each rumble ends. It needs the pad's raw node, which the packaged rule gives the seat for a Steam Controller alone, and would write to it beside the kernel's driver. Not done, by the maintainer's choice of 2026-12-15: it would mend here what is the driver's.

**Closes when.** The driver gives the actuators back as a rumble ends, in a release of Linux that the guide can name, or the daemon does.
