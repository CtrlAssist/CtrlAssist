# A pad's audio

## State

- **Status:** research and decisions, 2026-12-13. Nothing is built and no spike has run. What is under [Decided](#decided) is the maintainer's, answered that day; the schema under [The shape proposed](#the-shape-proposed) is a proposal and not yet reviewed.
- **Next action:** the maintainer's review of this plan, then [the engine spike](#spike-the-engine-on-usb).
- **Owed on hardware:** every spike here needs a real DualSense, and ears: the maintainer's.

## Goal

A DualSense has a speaker, a headphone jack, a microphone, and two actuators a game can drive as sound. A setup already carries a pad's controls to a virtual pad and a game's rumble back; its audio goes nowhere. A game's sound for the pad in a player's hands reaches neither player, and neither player's microphone reaches the game through the pad it is playing.

After this, a profile says where a virtual pad's audio goes and whose microphone it hears, as it says whose buttons a game reads and who feels its rumble: the speaker in both players' hands or one's, the microphones mixed or one at a time, moved by the same switches that move the controls. For a DualSense on USB first, and on Bluetooth once a spike has shown how.

## Decided

Each was the maintainer's choice on 2026-12-13, among options put to them.

- **A game sees PipeWire nodes, not a sound card.** Each virtual pad a profile gives audio gets a PipeWire sink and a source, named for it. A game that looks for the sound card belonging to a DualSense, to send it audio haptics, finds none: a uhid pad has no card, and giving it one means a virtual USB device and, as [vDS](#what-others-do) found, a kernel module. That is [set aside](#set-aside).
- **All four of a pad's paths are in scope:** the speaker, the headphone jack and its headset microphone, the built-in microphone, and the actuators driven as audio.
- **Audio is nodes in the routing graph,** with muxes and fan-outs of their own in a full-form profile, their own inputs, modes and switches. Not a fixed setting beside `rumble`, and not something that only follows it.
- **Audio haptics go where rumble goes.** They are feedback: the pads a virtual pad's feedback reaches are the pads that feel its audio haptics, and no profile key routes them apart.
- **The user points sound at the nodes.** They show in the desktop's sound settings and in a game's own device list. CtrlAssist never changes the default device and never moves another program's stream.
- **A hidden pad's own sound card stays visible.** Nothing is taken from the desktop while a setup runs, so nothing has to be put back.
- **Presets say nothing of audio unless asked,** and have shorthand that implies the audio nodes, as `mode` implies the mux. The tray, the window and the terminal interface gain those choices.
- **The microphone modes are mix, switched and push to talk.** Loudest wins was dropped: it needs the samples heard and a hold time that is neither the user's nor the game's.
- **The audio side is a thread in the daemon, on TisVlay's PipeWire client,** `pipewire-native`, a Rust client of PipeWire's protocol that links no libpipewire. Never the input thread.
- **An audio node's ends are a pad's own audio,** with the schema shaped so another kind of end (any PipeWire node, an assist's headset) could be added later. That is [an idea](#set-aside), not this plan.
- **USB first; Bluetooth behind a spike.**
- **Who moves the samples is a spike's to decide:** PipeWire's links, or the daemon ([the engine spike](#spike-the-engine-on-usb)).

## Guardrails

- **Nothing of audio runs on the input thread.** The graph answers a route there, as it does for feedback, with no sample and no system call; the answer leaves by the queue a selection already leaves by.
- **No new timeouts.** A Bluetooth pad's frame interval is the pad's own clock and a fade's length would be a new duration: the first is allowed and said so, the second is asked about before it is written.
- **A daemon without PipeWire carries on.** Its state says the audio side is off and why; every setup runs as it does today.
- **Nothing is copied from AGPL code.** [LinuxAudio4Dualsense5](#what-others-do) is AGPL-3.0 and CtrlAssist is Apache-2.0: its README's facts about the pad's reports are read, its source is not copied. vDS and DS5Dongle are MIT.
- **Stop for the maintainer's review each time a spike finding is written.**

## What was found

Read on 2026-12-13, on the maintainer's machine (Linux 7.3.8, PipeWire 1.6.11) with a DualSense on USB.

### A DualSense on USB

**It is a USB sound card,** and always was. `/proc/asound/card2/stream0`: playback of 4 channels, S16_LE at 48 kHz, mapped `FL FR RL RR`; capture of 2, `FL FR`. The front pair is the speaker or the jack and the rear pair the actuators; the capture is the microphone.

**The kernel's driver picks the speaker or the jack.** `drivers/hid/hid-playstation.c` in mainline: the pad's input report says whether headphones and a microphone are plugged (`DS_STATUS1_HP_DETECT`, `DS_STATUS1_MIC_DETECT`), and since Linux 6.18 the driver answers a change with an output report that sets the output path (`DS_OUTPUT_AUDIO_FLAGS_OUTPUT_PATH_SEL`), the speaker's volume and its preamp gain, and reports the jack as switches on an input device of the pad's, "Headset Jack". Linux 6.17 gave `snd-usb-audio` the jack's detection. This is what [the Phoronix article](https://www.phoronix.com/news/Sony-DualSense-Audio-Handling) reports; the article itself refused a fetch, so the driver was read in its place.

**CtrlAssist already meets that report.** A virtual DualSense's creation waits for the driver's answer where it has made the jack (`routes_audio` and `sets_audio` in `crates/ctrlassist-device/src/dualsense.rs`), and a virtual DualSense keeps a volume among the settings its games set ([the PlayStation identity](../architecture.md#the-playstation-identity)). A pad let go of has its audio "left as a game set them, the driver keeping nothing of them to put back".

**Hiding doesn't hide the card.** With the pad plugged in, PipeWire lists its sink and its source beside the built-in ones. The card belongs to another USB interface than the one the hiding service's rule marks.

**PipeWire shows the front pair alone by default.** The card's four channels are reachable under its `pro-audio` profile, which vDS's guide has its users set by hand.

### A DualSense on Bluetooth

**It has no sound card.** Audio travels inside HID reports, in a format Sony hasn't published and no kernel driver writes. What follows is LinuxAudio4Dualsense5's README, which credits DS5Dongle and DS5_Bridge; none of it is confirmed here.

- Output report `0x36`, 398 bytes, holds four parts: a configuration (`0x11`), a state (`0x10`), haptics (`0x12`) and the speaker (`0x13`), or the jack in the speaker's place (`0x16`), closed by a CRC-32 seeded with `0xA2`.
- The speaker's part is Opus at 48 kHz, stereo, constant bit rate, 200 bytes a frame, one frame every 10.667 ms (512 samples at 48 kHz, resampled to 480). Sent every 10 ms it overruns the pad and stutters.
- The haptics' part is 64 signed bytes of sound at 6 kHz, one frame's worth.
- The microphone comes back as Opus, mono at 48 kHz, in input report `0x31`, the number the pad's ordinary input report has on Bluetooth. The kernel's driver reads those as stick movement. A bit of the configuration turns the microphone's stream on.

**CtrlAssist stands well for this.** A hidden DualSense's raw node is the daemon's already, written as whole output reports by a thread of the pad's own and read as raw input reports on the input thread. So the stream needs no new access, and no ownership of the pad's Bluetooth channels. The phantom stick movement lands on event nodes that are hidden from games; the daemon's own reader must tell the two kinds of `0x31` apart, which [the Bluetooth spike](#spike-a-dualsense-on-bluetooth) is to show it can.

### What others do

- **[LinuxAudio4Dualsense5](https://github.com/GeorgLegato/LinuxAudio4Dualsense5)** (AGPL-3.0, C): a PipeWire sink and source for one DualSense on Bluetooth, written to its hidraw node, with libopus. Its sink is two channels that are two outputs, the speaker and the actuators. It turns the microphone off by default because of the phantom input.
- **[vDS](https://github.com/hurryman2212/vds)** (MIT, C and C++): a virtual USB DualSense in front of a real one on Bluetooth, so a game sees a pad on USB whole, sound card included. It needs a kernel module of its own, a virtual USB host controller, because the kernel's `dummy_hcd` has no isochronous transfers; and it takes the pad's Bluetooth channels itself, which today means BlueZ's input plugin turned off and no Bluetooth keyboard or mouse.
- **TisVlay** watches PipeWire for a screencast with `pipewire-native` 0.2 (MIT, from PipeWire's GitLab), on a thread of its own (`crates/tisvlay-session/src/screencast.rs`, at `cab08cc6`). What it learned: the crate loads PipeWire's C support plugin from an SPA plugin directory baked in at build time, so a Nix build takes `pipewire` as a build input and a `build.rs` records the directory for a check before connecting; it skips `client.conf`; 0.1.4 aborted on a decode error against PipeWire 1.4 and later, so 0.2 is the floor.

### What TisVlay's client can do

Read in `pipewire-native` 0.2.0's source. It has `Core::create_object` (a link, or a node from a factory), `set_param` on a node (a volume) and on a device (a card's profile), metadata, and the registry TisVlay uses. It has no stream and no client node: it cannot carry a sample. So links can be made with it and nothing new linked; a daemon that carries samples needs libpipewire, through the `pipewire` crate, or some other way to the samples.

## The shape proposed

A proposal, for the review to change. It follows what feedback does: [the graph answers one question](../architecture.md#feedback), and something beside the input thread applies the answer.

**The graph answers two more questions,** for each virtual pad with audio: which pads' outputs does its sink reach, right now, and which pads' microphones reach its source, each with a gain. An audio node is a node of the same graph, of a kind of its own, validated with the rest and stepped with it, so it can follow a named switch a toggle follows, rest on a pad that is absent, and select the next when its pad has gone, by the code that does those for controls. A step that changes an answer reports it as a step reports that a node selects another input. The audio thread turns the answer into PipeWire links and volumes, or into its own mixing, as the spike decides.

**In a full-form profile,** a sketch:

```toml
[sink.player-one]
input = "first"
identity = "dualsense"

[audio.sound]                      # a game's sound, out to pads
from = "player-one"                # the virtual pad's PipeWire sink
fanout = "multicast"               # or "unicast", with a switch
to = ["one.speaker", "helper.speaker"]

[audio.voice]                      # microphones, in to the game
to = "player-one"                  # the virtual pad's PipeWire source
mix = "switched"                   # or "mix", or "push-to-talk"
from = ["one.microphone", "helper.microphone"]
switch = "hand-off"                # a named switch the controls' toggle follows too
```

An end is `<source>.<path>`: a source the profile already has, and one of `speaker`, `headphones`, `microphone`, `headset`. Whether `speaker` and `headphones` can be told apart on USB, where the kernel's driver picks by the jack, is [to find out](#to-find-out). A pad with no such path is skipped as a pad without lights is skipped by a virtual DualSense's lights.

**In a preset,** two keys:

```toml
mode = "toggle"
primary = "0a:1b:2c:3d:4e:14"
assist  = "a4:5e:60:c1:22:07"
speaker = "both"                   # both, primary, assist, active, none
microphone = "active"              # mix, primary, assist, active, push-to-talk, none
```

`active` is whoever the mux's switch lets through. With neither key a preset makes no audio node and no PipeWire node, as today.

**Audio haptics** have no key. The rear pair of a virtual pad's sink goes to the pads its feedback reaches.

## To find out

- **Whether links are enough.** What a switch sounds like when it is a link unmade and another made, how late sound is through a virtual sink and a link, and whether WirePlumber leaves links it didn't make alone ([the engine spike](#spike-the-engine-on-usb)).
- **What `pipewire-native` can really make.** A four-channel null sink and a source that outlive nothing but the daemon's connection; a link; a card's profile set to `pro-audio`, and whether setting a profile on the user's card is ours to do at all, given that the card stays the user's.
- **Rumble and audio haptics on one pad.** The daemon's reports switch a DualSense's haptics to rumble (`dualsense.rs`, "The haptics are switched to rumble, and rumble marked"). Whether the rear pair sounds at all while they are, and what a pad does given both.
- **The jack on a hidden pad.** Whether the driver still routes by the jack while the daemon writes whole output reports to the same pad, and whether a profile's `speaker` can hold against plugged headphones without the two writers undoing each other.
- **Kernels before 6.18,** where nothing routes the speaker. Whether the daemon sets the route itself for a hidden pad, or the feature has a minimum version.
- **A pad and its card.** How a pad the daemon knows by its event node is matched to its PipeWire nodes: by the USB device above both in sysfs, most likely.
- **The Flatpak.** The daemon in the sandbox needs PipeWire's socket, which the manifest doesn't grant.
- **A test without a DualSense.** The fake pads are uhid and have no card. What stands in: `snd-aloop` or `snd-dummy` in a VM check with PipeWire running, and how a fake pad is tied to a stand-in card.
- **Everything about Bluetooth** ([its spike](#spike-a-dualsense-on-bluetooth)).

## Spike: the engine on USB

Answers who moves the samples. One DualSense on USB, then two, with the maintainer listening.

1. With `pipewire-native`, from a throwaway binary: make a four-channel sink and a two-channel source, link the sink's front pair to the pad's, play a tone, and move the link to a second pad while it plays. Note the click, if any, and whether a volume ramped down before and up after hides it.
2. Measure the delay from the virtual sink to the pad against playing to the pad directly.
3. Link the rear pair to the actuators under `pro-audio`, with and without a rumble playing, hidden and not.
4. Link two pads' microphones to the source, mixed and one at a time.
5. Restart PipeWire, unplug a pad, and note what is left and what must be made again.
6. Only if links fail on the click or the delay: the same with a stream of the daemon's own through libpipewire, and what linking it costs the packages.

The finding says links or samples, what `pipewire-native` couldn't do, and what the rumble and the jack did.

## Spike: a DualSense on Bluetooth

After the USB steps are built, or beside them if the maintainer wants it sooner. One DualSense paired to the machine, hidden by a running setup.

1. Write report `0x36` with a tone to the pad's raw node at its own interval, beside the daemon's ordinary reports, and hear it: the speaker, then the jack, then the actuators.
2. Turn the microphone on and read input report `0x31` both ways: show the daemon's reader can tell a microphone's report from the pad's own, and what the kernel's driver makes of them on the hidden event nodes.
3. Settle the codec: libopus through a crate (which, and what it costs the packages and the Flatpak), or an encoder in Rust if one is good enough.
4. Settle how samples reach the daemon from PipeWire, if the engine spike chose links: this half needs them whatever it chose.
5. Say what paces the frames. The interval is the pad's own clock, 512 samples at 48 kHz; what it is driven by, PipeWire's graph or a timer of the pad's writer, is the question.

The finding says whether Bluetooth is a step of this plan or a plan of its own.

## Steps

Commit-sized, in order, after the engine spike; each names how it is checked. They will be revised by what the spike finds.

1. **The core's audio nodes, as scenario tests first.** A fan-out and a mix, their modes and switches, an absent pad, a named switch shared with a toggle, the answer per virtual pad. Checked by the core's tests alone, no devices.
2. **The profile schema.** `[audio.*]` in the full form, every problem reported with where it is, and the presets' two keys expanded into it. Checked by the protocol crate's tests.
3. **The route off the input thread.** The answer reported by a step and published in the daemon's state. Checked by the device crate's tests with fake pads.
4. **The audio thread.** `pipewire-native` copied from TisVlay with its plugin-directory check, the virtual pad's nodes made and dropped with the setup, a pad matched to its card, links and volumes from the answer; the daemon's state says when PipeWire isn't there. Checked by a VM check with a stand-in card, and by ear on a DualSense.
5. **Audio haptics with feedback.** The rear pair to the pads feedback reaches, and whatever the spike found rumble needs. Checked by ear and hand.
6. **`ctrlassist status` and the reference.** What a setup's audio is doing, in words; the generated pages.
7. **The tray, the window and the terminal interface.** The presets' two keys as choices, each a gettext message; `just i18n-extract`.
8. **The packages and the Flatpak.** `pipewire` as a build input, the dependency review, the manifest's socket.
9. **The guide and the architecture.** A page on a pad's audio; the plan's decisions moved to `docs/architecture.md`, what stays untried to `docs/concerns/`, and the rest to `docs/ideas/`.

## Set aside

Each becomes a file under `docs/ideas/` when the plan retires, unless built by then.

- **A sound card on the virtual pad,** so a game's audio haptics find it. Would bring it back: a game the maintainer plays that sends audio haptics only to a DualSense's own card, and a way to a virtual USB device without a kernel module of the project's own.
- **Ends that aren't a pad's:** any PipeWire node a profile names, an assist's headset among them.
- **Loudest wins,** a microphone mode. Would bring it back: the daemon carrying samples anyway, and a hold time that is a profile's own key.
- **Audio haptics turned into rumble** for a pad behind that isn't a DualSense.
- **A profile that makes the virtual pad's sink the default,** or copies the desktop's output to the pads.
- **Hiding a hidden pad's own card** from other programs.
- **A DualSense Edge and a DualShock 4.** The first is likely the same with another product number; the second has another audio protocol.

## Deviations

None yet.
