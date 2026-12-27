# A stream's DualSense haptics stop at the client: Moonshine and Moonlight V+ speak different messages

A game streamed by Moonshine to Moonlight V+ (the Android client) moves a DualSense's adaptive triggers on the player's pad, but never its haptic actuators. The waveform a game plays to a virtual DualSense's actuators reaches the client in a message the client doesn't read, or doesn't reach it at all. CtrlAssist sits in the middle of that path when a setup has a stream's pads, so this is written down here, though the fix is in Moonshine or the client.

**What was seen,** on 2026-12-27, on the maintainer's desktop with Moonshine 0.22 (the fork's `remapper-2`), a DualSense on a Galaxy Tab S8 Ultra running Moonlight V+, Cyberpunk 2077 on Proton Experimental, and a `solo` profile in disguise mode with a `dualsense` identity:

- **With the pad on the tablet's USB,** sticks, buttons, motion, lights and rumble worked; adaptive triggers and haptics didn't. Moonshine logged the client's pad as `client_kind=PlayStation capabilities=0x00bb`: the client's own DualSense driver, which sets battery and its "prefer DS5" bit, wasn't driving it, and the pad was Android's.
- **With the pad on Bluetooth** and the client's "DualSense system Bluetooth output" on, the pad came as `capabilities=0x80bf`, and the triggers worked through the whole chain: the game, the setup's virtual DualSense, Moonshine's, the client and the pad. Haptics still didn't: Moonshine 0.22 has no haptics path at all.
- **The game's audio went to Moonshine's own PulseAudio server in the sandbox,** and the setup's four-channel sink, `ctrlassist_output.solo.virtual`, stayed unlinked and suspended. `ctrlassist setups` said `haptics of virtual → to pad (no sound card)`.

**Why,** read in Moonshine 0.24.0, in the Sunshine fork Moonlight V+ is made for (`qiin2333/foundation-sunshine`, read 2026-12-27), and in the client and its moonlight-common-c (`qiin2333/moonlight-common-c`, branch `mic`):

| | Moonshine 0.24 | The Sunshine fork and Moonlight V+ |
|---|---|---|
| Message | `0x5601` | `0x550A` (raw PCM); `0x550B` (an analysis of it) |
| Header | 12 bytes: version 1, format 1, pad, sequence, frame count, two zero bytes | 28 bytes: version 1, flags (start 1, end 2, discontinuity 4), header size, pad, frame count, sequence, presentation time in µs, sample rate, channels (2, or 4 with the speaker), bits |
| Samples | 48 kHz, 16-bit, the two actuators interleaved | the same |
| Blocks | 48 frames (1 ms); nothing sent after 960 silent frames | up to 240 frames |
| Sent when | the pad's capabilities have `0x8000` | the client offers `0x04` (`ML_FF_DS5_HAPTICS_PCM`) in the stream request's `x-ml-general.featureFlags` |

- **The samples are the same; the header and the message number aren't.** Moonshine 0.24 already gathers what a game plays to a pad's actuators, from the pad's own sound card in the session's PipeWire or from the Bluetooth output reports that GE-Proton and CtrlAssist write, into exactly the samples the client takes.
- **The client reads `0x550A` from any host** whose callback for it is set; it doesn't check that the host agreed. Moonshine counts as a Sunshine host to moonlight-common-c.
- **The client asks for it only with a pad it can play a waveform on:** its own USB DualSense driver, or a Bluetooth pad with both "DualSense system Bluetooth output" and "Allow experimental haptic protocols" on, the second off by default.
- **The client's "prefer DS5" bit is `0x8000`,** the bit Moonshine 0.24 reads as "this pad plays the actuators' waveform". So Moonshine 0.24 sends this client haptics, as `0x5601`, which the client drops, and gives the pad a sound card in the session, which a game can take as a pad with haptics and play to in place of rumble. That loss of rumble is read, not seen.

**What isn't known.**

- **Whether a game plays haptics to the setup's virtual DualSense at all** under Moonshine 0.24, where the session's PipeWire is Moonshine's own and the setup's sink is the host's.
- **Rumble on 0.24 with this client,** given the `0x8000` above.
- **The Tab S8 Ultra's own Bluetooth stack:** the client's settings say a direct Bluetooth output depends on the device's ROM.

**Risk.** Moderate for the maintainer's own use, which is this chain: the triggers work and the actuators never do, and a later Moonshine may cost rumble with this client. None for a setup on the desk.

**What could be done,** none of it decided:

- **A bridge in the Moonshine fork,** on 0.24: read `x-ml-general.featureFlags` in the stream request, and for a client that offers `0x04`, send the haptics as `0x550A` with the 28-byte header in place of `0x5601`, start and end flags at the edges of silence, and presentation times from the session's clock. About 150 lines with tests; `moonshine-session-test` prints what the server would send, so a virtual machine can check it.
- **The client could read `0x5601`,** or advertise `0x8000` only for what it means to Moonshine. It is an Android app this project doesn't keep.
- **The speaker,** four channels for a client that offers "pad-audio", after the actuators.

**Closes when** a game's haptics are felt on a client's DualSense through a setup's virtual one, or when Moonshine and the client agree on one message.
