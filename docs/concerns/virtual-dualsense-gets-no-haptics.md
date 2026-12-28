# A virtual DualSense gets no haptics from a game under Proton, and a stream's never reach a Moonlight V+ client

A game under Proton plays a DualSense's haptics, the waveform its actuators play, only into the sound card it pairs with the pad, and it pairs them by the USB device above both. A virtual DualSense has none: CtrlAssist's and Moonshine's are uhid devices. So a game gives a virtual DualSense rumble and trigger effects, and no haptics at all, on the desktop as in a stream. A stream to Moonlight V+ has two gaps behind that one.

## The pairing, seen and read

**Seen,** on 2026-12-27, on the maintainer's desktop, Cyberpunk 2077 under Proton Experimental with Steam Input off, its audio on the TV:

- **A DualSense on USB, no setup running:** haptics felt. The game had three audio streams, two of them into the pad's own card, `alsa_output.usb-Sony_Interactive_Entertainment_DualSense_Wireless_Controller-00.Direct__Direct__sink`, four channels, one with that card as its `target.object`.
- **A DualSense on Bluetooth, no setup running:** trigger effects and rumble, no haptics. No DualSense node was in PipeWire, and the game had one stereo stream. Proton's `winedevice.exe` held the pad's raw node.
- **The same DualSense on USB behind a `solo` setup's virtual DualSense:** trigger effects and rumble, no haptics. The game had one stereo stream, to the desktop's default output, and none to a pad's card; the setup's sink, `CtrlAssist solo`, was linked to the pad's card, front pair to front and rear (the actuators) to rear, as designed.
- **The desktop's default output set to `CtrlAssist solo`:** the actuators followed the game's whole mix, its music and voices, not the effects a game authors for them: audio-to-haptics, not authored haptics. The game's stereo went into the four-channel sink, the rear pair was filled from it, and the rear pair is the actuators.

**Why,** read in Valve's Wine (`ValveSoftware/wine`, branch `experimental_10.0`, 2026-12-27):

- **A pad and an audio device are tied by a container ID,** made the same way on both sides from the `usb_device` above them in sysfs: its vendor and product, bus and device numbers, and when udev initialized it. `winebus.sys/bus_udev.c` makes the pad's (`get_container_id_for_usb_udev_device`); `winepulse.drv/pulse.c` makes the audio device's from its `sysfs.path` (`get_container_id`). A game takes the audio endpoint whose container is its pad's.
- **A uhid pad has no `usb_device` above it,** so it gets no container ID ("Failed to get parent device"), and no audio endpoint is its. A null sink, as a setup's is, has no `sysfs.path`, and no container either. Nothing a setup links changes that: the game never makes the stream.

## A stream's two further gaps

Seen in a stream from Moonshine 0.24 (the fork's `remapper-2`, rebased onto 0.24.0) to Moonlight V+ on a Galaxy Tab S8 Ultra, the pad on the tablet's Bluetooth:

- **Trigger effects needed a setting of the client's.** Moonlight V+ sends them only to a pad it drives itself: its own USB driver, or its "DualSense system Bluetooth output". With neither, the pad came as `capabilities=0x00bb` and the effects were dropped; with the second, as `0x80bf`, they reached the pad through the setup's virtual DualSense and Moonshine's.
- **The session's audio is the session's own.** Moonshine 0.24 runs a PipeWire for each session, and the setup's sink is in the desktop's, out of the sandbox's sight. Moonshine makes a four-channel card for the client's pad in the session's PipeWire, named as a real DualSense's, with `device.bus`, vendor and product but no `sysfs.path`: no container, and a game played nothing into it.
- **Moonshine and the client speak different messages,** read in Moonshine 0.24.0, the Sunshine fork Moonlight V+ is made for (`qiin2333/foundation-sunshine`) and its moonlight-common-c (`qiin2333/moonlight-common-c`, branch `mic`):

| | Moonshine 0.24 | The Sunshine fork and Moonlight V+ |
|---|---|---|
| Message | `0x5601` | `0x550A` (raw PCM); `0x550B` (an analysis of it) |
| Header | 12 bytes: version 1, format 1, pad, sequence, frame count, two zero bytes | 28 bytes: version 1, flags (start 1, end 2, discontinuity 4), header size, pad, frame count, sequence, presentation time in µs, sample rate, channels (2, or 4 with the speaker), bits |
| Samples | 48 kHz, 16-bit, the two actuators interleaved | the same |
| Blocks | 48 frames (1 ms); nothing after 960 silent frames | up to 240 frames |
| Sent when | the pad's capabilities have `0x8000` | the client offers `0x04` (`ML_FF_DS5_HAPTICS_PCM`) in the stream request's `x-ml-general.featureFlags` |

- The client reads `0x550A` from any host whose callback for it is set, and asks for it with a pad it can play a waveform on: its own USB driver, or a Bluetooth pad with "DualSense system Bluetooth output" and "Allow experimental haptic protocols" on.
- The client's "prefer DS5" bit is `0x8000`, which Moonshine 0.24 reads as "plays haptics": it sends this client `0x5601`, which the client drops.

## What could carry haptics to a virtual pad

For a stream with no setup, GE-Proton and the bridge below together carry them; for a setup's virtual DualSense, the same with a Bluetooth form of the setup's, planned and built in [#165](https://github.com/CtrlAssist/CtrlAssist/pull/165) and [#167](https://github.com/CtrlAssist/CtrlAssist/pull/167), and felt through a stream (below).

- **GE-Proton's Bluetooth path, which pairs without a USB device.** Seen on 2026-12-27 with GE-Proton11-17, `PROTON_USE_PIPEWIRE=1` and Steam Input off, Cyberpunk 2077 and a DualSense on Bluetooth, no setup running, logged with `PROTON_LOG=+winebus,+hid,+mmdevapi,+pipewire`:
  - The pad was presented to the game as one on USB (`Using DualSense USB report descriptor`), and the game's output reports were turned into Bluetooth report `0x31`.
  - Its container ID was made from its vendor, product, `0x4254` ("BT") and its Bluetooth address, `{0ce6054c-4254-7ca8-5d0f-8ca5…}`, and a four-channel haptics endpoint was made with the same container. The game opened two streams into it.
  - Haptic reports were written to the pad's raw node in one interval of the thirteen logged, 19 of them, the rest silence; the maintainer felt haptics briefly, beside the game's rumble.
  - The pad itself is a uhid device, as BlueZ makes it (`/sys/devices/virtual/misc/uhid/0005:054C:0CE6…`). So a virtual DualSense on Bluetooth with an address of its own would be expected to get such an endpoint too, read and not tried: Moonshine's own pad is one (address `00:11:03:e8:00:00`), and its 0.24 already gathers haptic reports written to it into the samples above, so a bridge to `0x550A` was what remained for a stream with no setup; it now carries them, below. A setup's virtual DualSense is on USB, and would need a Bluetooth form to get the endpoint, then to pass the reports to its pads.
- **A virtual DualSense with a USB device above it,** made over USB/IP through the kernel's `vhci_hcd`, with the pad's HID and audio interfaces: `snd-usb-audio` makes its card under the same `usb_device`, and Wine pairs them as a real pad. Faithful, and large.
- **A change in Wine** pairing a uhid pad with an audio device by something both carry. Proton's to take.
- **A bridge in the Moonshine fork,** for the stream's end, built on the fork's `vplus-haptics` branch: Moonshine reads `x-ml-general.featureFlags`, and a client offering `0x04` gets the haptics as `0x550A` with the 28-byte header. Seen on 2026-12-27, Cyberpunk 2077 under GE-Proton11-17 (`PROTON_USE_PIPEWIRE=1`, Steam Input off), streamed to Moonlight V+ with "DualSense system Bluetooth output" and "Allow experimental haptic protocols" on:
  - **One DualSense on the tablet, no setup running:** Moonshine logged that the client takes PCM, and trigger effects and the game's authored haptics were felt.
  - **Two DualSenses behind a setup's virtual DualSense:** the setup held both of Moonshine's pads, the game held the setup's, on USB with no USB device above it, and no haptics endpoint was made; trigger effects and rumble only.
- **A setup's virtual DualSense on Bluetooth,** on a profile's request, which GE-Proton pairs as it pairs a real one, and whose haptics the daemon passes to the Bluetooth pads behind: seen on 2026-12-27 through a stream to Moonlight V+, Cyberpunk 2077 under GE-Proton11-17 with Steam Input off:
  - **One DualSense on the tablet, behind a disguise on Bluetooth:** trigger effects and the game's haptics felt. GE-Proton exposed the virtual pad as a USB DualSense with a container from its address, and the daemon's writer for the pad behind wrote some 93 haptics reports a second. Turned on with the game running, the haptics came without a restart.
  - **Two DualSenses on the tablet:** nothing felt, trigger effects included, on either form, though every hop to Moonshine's pads carried the game's reports. Moonlight V+ asked for no PCM in a session begun with two, and a second joining a session begun with one turned the first's haptics back into rumble. Its system Bluetooth output finds which paired device a DualSense is by an address Android shows only to an app with the legacy `BLUETOOTH` permission, and without one took "the one DualSense". The org's fork matches each pad to its paired device by its input descriptor, the SHA-1 of its numbers and address ([CtrlAssist/moonlight-vplus#2](https://github.com/CtrlAssist/moonlight-vplus/pull/2)); with its build, on 2026-12-28, both DualSenses got trigger effects and the game's haptics.

**Risk.** Moderate for the maintainer's own use: a game's haptics are lost behind any virtual DualSense, at the desk too, though trigger effects and rumble pass. The game's mix on the actuators, by the default output, is no substitute for them.

**Closes when** a game's authored haptics are felt on a pad behind a setup's virtual DualSense, on the desktop and through a stream. A stream with no setup gets them, and so does a setup's virtual DualSense on Bluetooth, through a stream and at the desk, on 2026-12-28: a DualSense on Bluetooth to the computer behind a disguise on Bluetooth, Cyberpunk 2077 under GE-Proton with Steam Input off, felt trigger effects and the game's haptics, GE-Proton pairing the virtual pad by its address. Left open: a pad on USB behind one, which gets none yet, Valve's Proton, which pairs no Bluetooth DualSense, and two DualSenses on Moonlight V+, which want the fork's fix until upstream has one ([qiin2333/moonlight-vplus#1108](https://github.com/qiin2333/moonlight-vplus/pull/1108)).
