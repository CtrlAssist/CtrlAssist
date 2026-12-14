# The kernel's driver reads a Bluetooth DualSense's microphone as its buttons

A DualSense on Bluetooth sends its microphone's sound under the same report number as its input, `0x31`, and the kernel's `hid-playstation` parses every such report as the pad's state. So while the microphone's stream is on, the driver sees sticks thrown to their ends and the mute button pressed over and over, and answers each press by muting or unmuting the pad's microphone and switching its mute light. Nothing CtrlAssist ships turns that stream on; [the plan for a pad's audio](../plans/pad-audio.md) would.

**What is known.** Found on 2026-12-13 on the maintainer's DualSense, paired over Bluetooth to a machine on Linux 7.3.8, with throwaway programs writing its raw node ([the plan's finding](../plans/pad-audio.md#found-later-that-day-the-mute-light)).

- The two kinds of report are told apart by the low half of the second byte: 1 for the pad's state, 2 for a microphone's frame, 71 bytes of Opus from the fourth byte. Both are 78 bytes and both end in a good checksum.
- `dualsense_parse_report` in `drivers/hid/hid-playstation.c` takes a Bluetooth report by its number, its length and its checksum, and never reads that second byte (mainline, read that day). It toggles `mic_muted` when the mute button's bit in `buttons[2]` goes from clear to set, and writes the pad an output report with the mute light and the microphone's mute.
- The pad's own mute bit changed only while the stream was on: 19 times in 1.2 s with the microphone on alone, 56 in a second while the speaker's report kept it on, and never for any other report written alone. Of 399 frames captured while someone blew into a headset, 214 had the mute button's bit set; of 800 of silence, 16.
- The pad's event node showed its sticks at 127 and 253 from rest while the stream was on and within 2 of rest before and after.
- SDL's own DualSense driver (`src/joystick/hidapi/SDL_hidapi_ps5.c`, main, read that day) parses a `0x31` report the same way, from its third byte, without reading the second. So a program that reads the pad's raw node through SDL, Steam among them, misreads the frames too.
- Others met it. DualWave, a bridge for a DualSense's Bluetooth audio on Linux, carries a patch to the driver, `0001-ignore-dualsense-media-as-input.patch`, whose message begins "CRC-checked media packets must never be parsed as controller state" and which sorts reports by `tag & 0x0f`, state at 1 and below, audio at 2. LinuxAudio4Dualsense5's README says the microphone "disturbs the gamepad input" and leaves it off by default. DS5Dongle and vDS don't meet it: the first is a microcontroller between the pad and the machine, and the second takes the pad's Bluetooth channels from the kernel.
- No report of it or fix for it was found on the kernel's input list. Its archive refuses a fetch, so that is by web search alone, on 2026-12-13. The driver's series for the audio jack, merged for 6.18, says of itself that it is restricted to USB "since Bluetooth audio is currently not supported".

**Risk.** None to what ships. High for a Bluetooth pad's microphone as the plan has it: hiding a pad keeps its nodes from games and leaves its driver bound, parsing and writing, so a setup that switched the stream on would have the microphone muted and unmuted under it tens of times a second while anyone spoke, its light flickering, and left muted or not by chance. A pad let go of with its stream still on would be left throwing its sticks at whatever reads it next.

**Mitigation.** The Bluetooth microphone is not built until one of these is shown to work, none of which was tried:

- **A fix in the kernel's driver,** a few lines where it takes a Bluetooth report: one whose second byte's low half is above 1 is not the pad's state. It is what DualWave's patch does at its smallest, and it would reach users only with their kernels.
- **A HID-BPF program** for the pad, which the kernel loads to correct a device's reports before its driver reads them, as the ones under `drivers/hid/bpf/progs` do for other devices. Whether one can keep a single report from the driver and still leave it for the raw node's reader isn't known, and loading one takes privilege the daemon doesn't have and the hiding service might be given.
- **The pad's driver unbound for as long as a setup holds it,** the pad read whole from its raw node as a Steam Controller is. The hiding service can already ask for a re-bind.
- **The daemon unmuting after the driver,** as often as it mutes. A race, lost audibly.

The speaker's and the actuators' reports leave the stream off and are clear of it: written alone, they changed nothing in the pad's status.

**Closes when.** A DualSense on Bluetooth, hidden by a running setup, has had its microphone's stream on through minutes of speech with its mute bit never changing and its event node at rest; or the Bluetooth microphone is given up and the plan says so.
