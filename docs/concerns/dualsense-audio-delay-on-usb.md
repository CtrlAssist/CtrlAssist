# A DualSense on USB delays its own sound, by some 150 ms round

**What happens.** A sound into a DualSense's microphone on USB comes out of the same pad's headphones 235 ms later at PipeWire's default quantum, and 172 ms later at a quantum of 64. A game's sound reaches the headphones late by the smaller half of that, and a player's voice reaches a game late by the larger. With or without CtrlAssist: none of it is a setup's doing.

**Where it is.** Measured on 2026-12-21 on the maintainer's pad (`054c:0ce6`, `bcdDevice` 1.00, Linux 7.3.9, PipeWire 1.6.12), by a click played to the headphones, heard by the headset's microphone held against its earcup, passed back to the headphones by a node, and heard again: the gap is the whole way round. [The plan](../plans/intercom.md#found-on-2026-12-21-the-delay-checked-corrected-and-split) has each run.

| Part | Delay | How it is known |
|---|---|---|
| PipeWire | Two quanta round: 43 ms at 1024, 3 ms at 64 | Measured: a motherboard card's line output cabled to its line input reads two quanta and 3.7 ms at each of three quanta |
| The card's headroom in PipeWire | A period each way, which is half the quantum the card was opened at: 21 ms round at 1024, 2 ms at 64 | Read in PipeWire's `alsa-pcm.c`; the runs agree |
| The kernel's USB driver | 12 to 18 ms, queued to the pad beyond what PipeWire counts | Read in `sound/usb`; not measured apart |
| The pad, from its USB endpoint to its own table of routes | 40 to 48 ms | Measured twice: the pad's jack cabled to the motherboard's line input, and the pad made by a factory command to capture what is played to it |
| The pad's microphone, with a headset | 110 to 124 ms | Measured: the whole loop less the loop by what is played; and one recording with the click in both channels, 123.9 ms apart at each quantum |

**What it isn't.** Not the pad's echo or noise cancelling, its choice of microphone, its capture mode or beam-forming: [each was switched](../plans/intercom.md#found-on-2026-12-21-no-bit-of-the-pads-audio-controls-moves-the-delay-and-none-is-a-sidetone) by the pad's output report and the loop read 171 to 172 ms at a quantum of 64 with every one. Not the measurement: the same click round an ordinary card reads as PipeWire's part and nothing more.

**What others saw.** Two projects timed the pad's own accelerometer answering sound on its actuators: about 90 ms from the write over USB, on Linux and on Windows, and 30 ms over Bluetooth ([ds5-native](https://github.com/iamkaf/ds5-native/blob/main/docs/limitations.md), [another](https://github.com/benhigham/ace-dualsense-feedback/blob/prototype/haptics/prototypes/haptics/FINDINGS.md)). Both took most of it for the pad buffering its USB audio. Nobody was found to have measured the microphone.

**How much it matters.** A game's sound in a pad's headphones is behind the picture by 90 ms or so at the default quantum, which is noticed by some and not by others. A voice from one pad's microphone to another pad's headphones is a fifth to a quarter of a second late, which is heard as an echo of anyone also heard through the air, and one's own voice at that delay disrupts speech. So it holds [the intercom](../plans/intercom.md) and rules out a sidetone through PipeWire.

**What CtrlAssist does.** Nothing yet. What a host could do is some 60 ms of the 235: a quantum of 64 or so asked for on the daemon's own nodes before the pad's card wakes, which takes two quanta off and has the card opened with a short period. Everything in the pad's graph then runs at that quantum.

**What a factory command showed.** The pad has its microphone at two places in its own table of routes, and gives a host the later, 72 ms after the other; and with the sooner as a source of its headphones it plays its microphone into them itself, 52 ms round ([the plan](../plans/intercom.md#found-on-2026-12-21-a-microphone-72-ms-sooner-in-the-pads-table-and-a-sidetone-in-the-pad-at-52-ms)). So most of the microphone's delay is something the pad does to it, and can be gone round, though by nothing a setup should send.

**What isn't known.** Whether another DualSense, another firmware or a DualSense Edge is the same. How the pad's microphone alone measures, with a sound of known time put into it. What the delay is over Bluetooth, where the daemon sends the pad's sound itself and others measured the pad's playback at a third. Whether the factory's test commands reach anything that shortens it. Whether Sony knows of it.

**Closes when.** The pad's part is shown to be shorter by some setting or connection a setup can use, or is accepted as the pad's and the guide says what to expect of sound through one.
