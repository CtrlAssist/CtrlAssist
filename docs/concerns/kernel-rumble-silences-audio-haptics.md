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

- **The kernel's driver.** It would leave the bit out where both motors are to stop. The pad's own stop needs no more: the daemon stops a rumble so. [A patch](kernel-rumble-silences-audio-haptics.patch) does it, and [has not been sent](#the-patch).
- **The daemon, for a grabbed pad.** One report that sets nothing, after each rumble ends. It needs the pad's raw node, which the packaged rule gives the seat for a Steam Controller alone, and would write to it beside the kernel's driver. Not done, by the maintainer's choice of 2026-12-15: it would mend here what is the driver's.

**Closes when.** The driver gives the actuators back as a rumble ends, in a release of Linux that the guide can name, or the daemon does.

## The patch

[`kernel-rumble-silences-audio-haptics.patch`](kernel-rumble-silences-audio-haptics.patch) is against mainline's `drivers/hid/hid-playstation.c` as it was on 2026-12-15, and is a change to the kernel, so GPL-2.0 as that file is and not under this project's license. It puts one condition around the rumble's flags: they are set only while a motor runs.

**Tried on 2026-12-15,** on Linux 7.3.7 in a virtual machine with a DualSense made through uhid, its firmware newer than 2.21 and older. The first flag byte and the third, of the reports the driver sent:

| | Newer, as it is | Newer, patched | Older, as it is | Older, patched |
|---|---|---|---|---|
| A rumble starts, both motors or one | `02`, `04` | `02`, `04` | `03`, `00` | `03`, `00` |
| It ends | `02`, `04` | `00`, `00` | `03`, `00` | `00`, `00` |

The report that ends a rumble with it is the one that gave a real pad's actuators back, written by hand. The programs are on the branch `spike/pad-audio`, under `spikes/pad-audio/kernel-rumble` (`vm.nix`, `fake.py`), and the measurement's under `haptics-probe`, until that branch is deleted.

**Then with a real DualSense,** later that day: the maintainer's, on firmware `0x010f000a`, given to the same kernel in a virtual machine over USB. A 250 Hz tone on the actuators, recorded by the pad's microphone, with rumbles played by the driver on its event node:

| | The driver as it is | Patched |
|---|---|---|
| No rumble yet | -39 dB | -39 dB |
| During the first rumble | -81 dB | -78 dB |
| After it | -94 dB | -38 dB |
| During the second | -88 dB | -74 dB |
| After it | -94 dB | -39 dB |
| A rumble alone, and after it ended | -82, -93 dB | -79, -100 dB |

So sound is back as each rumble ends, and a rumble still ends when it is stopped. `real.py` and `realvm.nix`, beside the others, are that run; the pad's USB node has to be made writable for whoever runs it. Not tried: a pad over Bluetooth, a DualSense Edge, and real firmware older than 2.21.

**Before it is sent,** which is the maintainer's to do:

1. Make it again on the HID tree's current branch, and run `checkpatch.pl --strict` there. Here, with no kernel tree about it, that said nothing of the code, and of the message only that it has no `Signed-off-by` and that it didn't know the commit `Fixes:` names, which is the one that brought the rumble.
2. Say in its message that it was found and written with an AI coding assistant, and what was and wasn't tested, as the kernel's [generated-content.rst](https://docs.kernel.org/process/generated-content.html) asks. The message has neither yet, and its figures are of the driver unpatched, the last after a report written through hidraw: the patched driver's, above, are better ones to give.
3. Add the sender's own `Signed-off-by`, which [coding-assistants.rst](https://docs.kernel.org/process/coding-assistants.html) forbids an assistant to add.
4. Send it as an ordinary bug to whom `get_maintainer.pl` names: Roderick Colenbrander at Sony, the driver's maintainer, and linux-input@vger.kernel.org among them.
