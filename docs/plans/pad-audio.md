# A pad's audio

## State

- **Status:** researched, decided and spiked on 2026-12-13, the [research](#research) gathered and the [steps](#steps) rewritten from what was found. Two spikes ran as far as measuring and the maintainer's ears went: [the engine on USB](#found-2026-12-13) and [a DualSense on Bluetooth](#found-2026-12-13-1), with [the two crates](#found-later-that-day-the-two-crates), [the jack](#found-later-that-day-the-jack) and [the mute light](#found-later-that-day-the-mute-light). The maintainer lifted their hold on the build on 2026-12-13, and the nine steps of the USB half were built on the branch `feat/pad-audio` and merged on 2026-12-17 as [#124](https://github.com/CtrlAssist/CtrlAssist/pull/124): the core's audio nodes, the profile schema, the route from the input thread into the daemon's published state, and the audio thread, each checked by its tests. A pad on USB plays, is felt and is heard through its virtual pad. [The shape](#the-shape-proposed) carries their choices and is otherwise a proposal.
- **Next action:** the Bluetooth steps, on the branch `feat/pad-audio-bluetooth` and in a pull request of their own: steps 10 to 12 and 14 are built, and [felt and heard in a game](#found-on-2026-12-17-a-game-over-bluetooth). Step 13, the microphone, is proposed as steps of its own and waits for the maintainer's review. Steps 10 to 12 and 14 merged on 2026-12-17 as [#126](https://github.com/CtrlAssist/CtrlAssist/pull/126). [Haptics beside lights and rumble](#found-on-2026-12-17-haptics-beside-a-games-lights-and-rumble) were tried for it. The USB half was heard and felt [in a game, with the pad hidden](#found-on-2026-12-16-a-game-with-the-pad-hidden); a click between two pads that both have a card is still to be listened for. A patch for [the kernel driver's rumble](../concerns/kernel-rumble-silences-audio-haptics.md) is filed with its concern, tried with a real pad and for the maintainer to send.
- **Owed on hardware:** what [To find out](#to-find-out) lists, each before the step that needs it; a second DualSense for a hand-off between two; and the two things played and not judged, a link's click and a pop at a silence.
- **The spikes' programs** are kept on the branch `spike/pad-audio`, at `8a40cf3`, as they were run: never for main, and deleted once the Bluetooth steps are built.

## Goal

A DualSense has a speaker, a headphone jack, a microphone, and two actuators a game can drive as sound. A setup already carries a pad's controls to a virtual pad and a game's rumble back; its audio goes nowhere. A game's sound for the pad in a player's hands reaches neither player, and neither player's microphone reaches the game through the pad it is playing.

After this, a profile says where a virtual pad's audio goes and whose microphone it hears, as it says whose buttons a game reads and who feels its rumble: the speaker in both players' hands or one's, the microphones mixed or one at a time, moved by the same switches that move the controls. For a DualSense on USB first, and on Bluetooth once a spike has shown how.

## Decided

Each was the maintainer's choice on 2026-12-13, among options put to them, but where another day is named.

- **A game sees PipeWire nodes, not a sound card.** Each virtual pad a profile gives audio gets a PipeWire sink and a source, named for it. A game that looks for the sound card belonging to a DualSense, to send it audio haptics, finds none: a uhid pad has no card, and giving it one means a virtual USB device and, as [vDS](#what-others-do) found, a kernel module. That is [set aside](#set-aside).
- **All four of a pad's paths are in scope:** the speaker, the headphone jack and its headset microphone, the built-in microphone, and the actuators driven as audio.
- **A pad's sound follows its jack,** and so does its microphone: a profile names two ends of a pad, `speaker` and `microphone`, and plugged headphones or a headset take each over, as on a console. No profile word tells the speaker from the headphones.
- **Audio is nodes in the routing graph,** with muxes and fan-outs of their own in a full-form profile, their own inputs, modes and switches. Not a fixed setting beside `rumble`, and not something that only follows it.
- **Audio haptics go where rumble goes.** They are feedback: the pads a virtual pad's feedback reaches are the pads that feel its audio haptics, and no profile key routes them apart. A pad only grabbed is linked too, though its kernel driver silences them after a rumble, and a setup publishes which pads they reach, both the maintainer's choices of 2026-12-15. Every virtual pad with audio has them, settled the same day once [a stereo program was found not to be felt](#found-on-2026-12-15-a-stereo-program-isnt-felt).
- **The user points sound at the nodes.** They show in the desktop's sound settings and in a game's own device list. CtrlAssist never changes the default device and never moves another program's stream.
- **A hidden pad's own sound card stays visible.** Nothing is taken from the desktop while a setup runs, so nothing has to be put back.
- **A virtual pad's PipeWire nodes are named for the profile and the virtual pad:** "CtrlAssist couch" for a preset's one, "CtrlAssist couch: player-one" where a profile has several. Not as a DualSense is named, which would sit in the list beside a real pad's card and be taken for it.
- **Without PipeWire a setup runs without audio and says so.** Its controls never wait on sound: the daemon's state says the audio is off and why, and it comes up by itself when PipeWire does. A setup is neither held nor refused for it.
- **The audio thread is tested as plain logic, and for real on a private server.** What links a route asks for is plain data with unit tests and no PipeWire, as the tray's menu is. A PipeWire and a WirePlumber of the test's own, with no hardware and a second virtual sink in the pad's place, show the links made and made again after a restart; those tests run with the others and skip where PipeWire isn't installed. The match to a card is tested as plain functions and by hand on a DualSense. Chosen on 2026-12-15, over the VM check chosen first.
- **The audio thread is one loop over events,** which after each compares the links that should be there with the ones that are, the maintainer's choice of 2026-12-15 from [what the spike found](#found-on-2026-12-15-a-pads-card-the-registry-and-a-restart).
- **A pad with no sound card doesn't hold a setup up.** The setup runs, the other pads' audio works, and the daemon's state names the pad as having no card: an Xbox pad, or a DualSense on Bluetooth until its steps are built. It joins by itself if a card appears. Chosen on 2026-12-15.
- **Presets say nothing of audio unless asked,** and have shorthand that implies the audio nodes, as `mode` implies the mux. The tray, the window and the terminal interface gain those choices.
- **The modes are one list for both directions:** `all`, `selected`, `active` and `held`, a microphone's mix being `all` and push to talk `held`. Loudest wins was dropped: it needs the samples heard and a hold time that is neither the user's nor the game's.
- **Push to talk is not in the presets.** A DualSense's own mute button does a player's part of it, with a light. The full form's `held` mode stays for who wants it.
- **A mix has no gains at first.** Each microphone at the level its pad gives; a link has no volume of its own, and a gain for each would be a node for each.
- **A Bluetooth pad's microphone is to be had by a filter in the kernel, built narrowly:** only what loads it has the privilege, a helper beside the hiding service that ends once it has, installed ready and started only when asked, and only for a DualSense on Bluetooth whose profile uses the microphone. Chosen on 2026-12-17 over waiting for the kernel's own fix, with which the filter can go.
- **A virtual pad's sink stays where no pad can play it,** silent, and the running profile says which pads have no sound card, as before. Chosen on 2026-12-17, when a DualSense moved to Bluetooth left the maintainer's game playing to nobody, over taking the sink away and over playing it on the desktop's own output meanwhile.
- **Bluetooth's pull request is for what is felt and what is heard,** and the microphone has one of its own once the kernel's reading of it is got round. The maintainer tries the two together, and the branch stays local until haptics work on a pad. Chosen on 2026-12-17.
- **The audio side is a thread in the daemon, on TisVlay's PipeWire client,** `pipewire-native`, a Rust client of PipeWire's protocol that links no libpipewire. Never the input thread. Chosen again on 2026-12-15 over a process of its own and over the bindings to libpipewire, once [a panic in it was found](#found-on-2026-12-15-a-panic-in-the-client-and-which-client) to end the process: the client is carried as a fork with a fix that lets one be caught, in the project's organization as evdev is, and offered upstream once it has proven itself.
- **After a panic in the client the audio is off until a setup with audio starts or takes another profile,** and the daemon's state says why. A switch moved doesn't have it tried again. PipeWire going away is no failure, and is come back from by itself. Chosen on 2026-12-15.
- **An audio node's ends are a pad's own audio,** with the schema shaped so another kind of end (any PipeWire node, an assist's headset) could be added later. That is [an idea](#set-aside), not this plan.
- **USB whole, then Bluetooth.** The USB half is built through to its packages and guide and can ship alone; Bluetooth's steps follow it.
- **PipeWire's links move the samples,** not the daemon, for a pad on USB. [The engine spike](#found-2026-12-13) found them free of delay and of any library beyond TisVlay's client, and unable to fade. The maintainer kept them on 2026-12-13 without having judged the click, which is left to be heard in a game. A pad on Bluetooth still needs its samples carried, which is [its spike](#spike-a-dualsense-on-bluetooth)'s.
- **Bluetooth is later steps of this plan,** after the USB half, not a plan of its own: the same graph, schema and raw node, and a codec, a way to the samples and a clock besides.
- **Rust is tried first for both of those,** on 2026-12-13, with what the crates say of themselves in hand and none of them built: the `pulseaudio` crate, a client of the protocol PipeWire's PulseAudio server speaks, to record a virtual sink's monitor, before libpipewire; and `opus-rs`, a port of libopus that forbids `unsafe`, for the codec, before libopus through the `opus` crate. Each falls back to the C library if a spike shows it can't.
- **Silence stops a Bluetooth pad's stream at once, if that is clean.** Sound costs the pad an eighth of its input reports, so nothing is sent for a frame with no sound in it. A spike plays sound with gaps and no hold for the maintainer to hear; only if it pops is a hold asked about, with what it took.
- **The click and the pop are judged later, by a game.** Both were played to the maintainer, who left them to be heard with real sound: a link's click on a hand-off, and a speaker's pop where a silence stops its stream. Neither holds a step.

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

**PipeWire shows all four channels.** It applies alsa-ucm-conf's use case for the pad, `Direct`, which is the card whole; the spike [found](#found-2026-12-13) which channel is what. vDS's guide has its users set `pro-audio` by hand, which its own virtual card needs and a real pad's doesn't.

### A DualSense on Bluetooth

**It has no sound card.** Audio travels inside HID reports, in a format Sony hasn't published and no kernel driver writes. What follows is LinuxAudio4Dualsense5's README, which credits DS5Dongle and DS5_Bridge; none of it is confirmed here.

- Output report `0x36`, 398 bytes, holds four parts: a configuration (`0x11`), a state (`0x10`), haptics (`0x12`) and the speaker (`0x13`), or the jack in the speaker's place (`0x16`), closed by a CRC-32 seeded with `0xA2`.
- The speaker's part is Opus at 48 kHz, stereo, constant bit rate, 200 bytes a frame, one frame every 10.667 ms (512 samples at 48 kHz, resampled to 480). Sent every 10 ms it overruns the pad and stutters.
- The haptics' part is 64 signed bytes of sound, one frame's worth: 32 frames of two channels at 3 kHz, by DS5Dongle's source, where the README has one channel at 6 kHz.
- The microphone comes back as Opus, mono at 48 kHz, in input report `0x31`, the number the pad's ordinary input report has on Bluetooth. The kernel's driver reads those as stick movement. A bit of the configuration turns the microphone's stream on.

**CtrlAssist stands well for this.** A hidden DualSense's raw node is the daemon's already, written as whole output reports by a thread of the pad's own and read as raw input reports on the input thread. So the stream needs no new access, and no ownership of the pad's Bluetooth channels. The phantom stick movement lands on event nodes that are hidden from games; the daemon's own reader must tell the two kinds of `0x31` apart, which [the Bluetooth spike](#spike-a-dualsense-on-bluetooth) is to show it can.

### What others do

- **[LinuxAudio4Dualsense5](https://github.com/GeorgLegato/LinuxAudio4Dualsense5)** (AGPL-3.0, C): a PipeWire sink and source for one DualSense on Bluetooth, written to its hidraw node, with libopus. Its sink is two channels that are two outputs, the speaker and the actuators. It turns the microphone off by default because of the phantom input.
- **[vDS](https://github.com/hurryman2212/vds)** (MIT, C and C++): a virtual USB DualSense in front of a real one on Bluetooth, so a game sees a pad on USB whole, sound card included. It needs a kernel module of its own, a virtual USB host controller, because the kernel's `dummy_hcd` has no isochronous transfers; and it takes the pad's Bluetooth channels itself, which today means BlueZ's input plugin turned off and no Bluetooth keyboard or mouse.
- **TisVlay** watches PipeWire for a screencast with `pipewire-native` 0.2 (MIT, from PipeWire's GitLab), on a thread of its own (`crates/tisvlay-session/src/screencast.rs`, at `cab08cc6`). What it learned: the crate loads PipeWire's C support plugin from an SPA plugin directory baked in at build time, so a Nix build takes `pipewire` as a build input and a `build.rs` records the directory for a check before connecting; it skips `client.conf`; 0.1.4 aborted on a decode error against PipeWire 1.4 and later, so 0.2 is the floor.

### What TisVlay's client can do

Read in `pipewire-native` 0.2.0's source. It has `Core::create_object` (a link, or a node from a factory), `set_param` on a node (a volume) and on a device (a card's profile), metadata, and the registry TisVlay uses. It has no stream and no client node: it cannot carry a sample. So links can be made with it and nothing new linked; a daemon that carries samples needs libpipewire, through the `pipewire` crate, or some other way to the samples.

## Research

What was read for this plan, gathered in one place on 2026-12-13: where each thing came from, what may be taken from it, and what could not be checked. The findings of the spikes are under each spike; this is what they stood on.

### The reports, byte by byte

For a DualSense on Bluetooth, as the spikes wrote and read them on the pad's raw node, where a report begins at its number. The layouts are DS5Dongle's (`src/audio.cpp`, `src/main.cpp`, `src/bt.cpp`); each row was either written to the maintainer's pad with the effect its finding says, or is marked as read only. Every report ends in a CRC-32 of the byte `0xa2` and then the report up to there, least significant byte first, as the pad's ordinary reports do and `dualsense.rs` already computes.

**Report `0x32`, 142 bytes: haptics alone, or the microphone's switch.**

| At | Holds |
|---|---|
| 0 | `0x32` |
| 1 | A sequence number in the high half, 0 to 15, counted across every audio report sent |
| 2 | `0x91`, the configuration block |
| 3 | How many bytes of configuration follow the mask: 4 with haptics, 1 for the switch alone |
| 4 | A mask. Bit 0 is the microphone's stream, on while set. `0x66` with haptics; `0b10` or `0b11` for the switch alone |
| 5, 6 | A buffer length, twice: 64 as the spike sent it, 48 as DS5Dongle defaults |
| 7 | A counter, one more each report |
| 8 | `0x92`, the haptics block (`0xd2` for two frames in one report, read only) |
| 9 | 64, the block's length |
| 10 to 73 | 64 signed bytes: 32 frames of two channels at 3 kHz |
| 138 to 141 | The checksum |

**Report `0x36`, 398 bytes: haptics and one frame for the speaker or the jack.**

| At | Holds |
|---|---|
| 0 to 2 | `0x36`, the sequence number, `0x91` |
| 3 | 7 |
| 4 | `0xfe`; `0xff` turns the microphone's stream on |
| 5 to 9 | Five bytes, 48 each as sent. DS5Dongle marks the first three as guesses at volumes that have no effect, and the last two as the buffer length |
| 10 | The counter |
| 11, 12 | `0x92`, 64 |
| 13 to 76 | The haptics' 64 bytes |
| 77 | `0x93` for the speaker, `0x96` for the jack |
| 78 | 200, the frame's length |
| 79 to 278 | One Opus frame |
| 394 to 397 | The checksum |

DS5Dongle also has `0x39`, 547 bytes, two frames of each in one report, which it sends by default and the spike never wrote.

**The Opus frame out:** 48 kHz, two channels, 10 ms, CELT only (libopus's restricted low delay), constant rate at 160 000 bits a second, complexity 0: 200 bytes, the first `0xf4`. The jack plays both channels; the speaker is one. One report every 10.667 ms, 512 samples of the source at 48 kHz, which DS5Dongle resamples to the frame's 480, the pad playing a little slow of its nominal rate; the spike sent a tone a fifteenth sharp to the same end.

**The ordinary output report, `0x31`, 78 bytes,** which the daemon already writes for a hidden pad's lights and rumble. Its audio fields, by the kernel driver's names and vDS's `ds5_protocol.h`, counted from the report's number:

| At | Holds |
|---|---|
| 3 | The first flags: bit 4 marks the headphone volume, 5 the speaker's, 6 the microphone's, 7 the audio control |
| 4 | The second flags: bit 0 marks the mute light, 1 the mutes, 7 the second audio control |
| 7, 8, 9 | Headphone volume, 0 to 127 (heard at 100, not at 56); speaker volume, which the driver sets to 100 and whose author found taken only from 61 to 100; microphone volume, 0 to 64 (64 sent) |
| 10 | The audio control: bits 4 and 5 are the output path. By the jack series' own table: 0, both channels to the headphones and the speaker mute; 1, the left channel to both ears; 2, the left to both ears and the right to the speaker; 3, the right channel to the speaker and the headphones mute |
| 11 | The mute light |
| 12 | The mutes: bit 4 the microphone's |
| 40 | The second audio control: the speaker's preamp in its low three bits, 2 sent |

**The input report, `0x31`, 78 bytes,** two kinds under one number:

| At | The pad's state | A microphone's frame |
|---|---|---|
| 1, low half | 1 | 2 |
| 1, high half | A counter | A counter |
| 2 onward | The pad's state, as on USB from its second byte | From 3 to 73, one 71-byte Opus frame beginning `0xd4`: 10 ms, one channel |
| 55 | Status, the second of three such bytes: bit 0 headphones plugged, 1 a microphone plugged, 2 the microphone muted; `HP_DETECT`, `MIC_DETECT` and `MIC_MUTE` in Sony's datasheets, by the driver's author | Sound |
| 74 to 77 | The checksum | The checksum |

The kernel patches under review name the low half the same way, `DS_INPUT_TAG_INPUT` 1 and `DS_INPUT_TAG_MIC` 2.

**On USB there is nothing to lay out:** a sound card of four channels out and two in, at 48 kHz and 16 bits. By alsa-ucm-conf's `USB-Audio/Sony/DualSense-PS5-HiFi.conf` the headphones are channels 0 and 1, the mono speaker channel 1, the actuators 2 and 3, and the built-in microphone capture channel 0.

### Prior art

| What | Its way | License | Taken from it |
|---|---|---|---|
| [DS5Dongle](https://github.com/awalol/DS5Dongle) | A Pico between the pad on Bluetooth and the machine on USB, presenting a USB DualSense | MIT | The report layouts and the encoder's settings, read from its source and then tried. Its rules for silence. It may be copied from, with its notice |
| [vDS](https://github.com/hurryman2212/vds) | A virtual USB host controller in a kernel module of its own, and the pad's Bluetooth channels taken from BlueZ | MIT | The output report's field names. Why a sound card on a virtual pad is set aside: `dummy_hcd` has no isochronous transfers |
| [LinuxAudio4Dualsense5](https://github.com/GeorgLegato/LinuxAudio4Dualsense5) | A PipeWire sink and source over the pad's hidraw node, the kernel's driver left in place: nearest to what this plan does | AGPL-3.0 | Its README's account alone, the 10.667 ms interval and the microphone's cost among it. No source read, none copied |
| [DS5_Bridge](https://github.com/SundayMoments/DS5_Bridge) | DS5Dongle's fork, which the one above credits for the speaker's path | AGPL-3.0, by that README | Nothing; not read |
| [SAxense](https://github.com/egormanga/SAxense) | Haptics over Bluetooth by hidraw, the first to show it | MPL-2.0, by that README | Nothing; not read |
| [DualWave](https://github.com/jpbjesus/dualwave), a fork of DSZ | A Rust bridge for the pad's Bluetooth audio and microphone, with the kernel's driver patched through DKMS so microphone frames are not read as input | Not stated by GitHub; its kernel patch GPL-2.0-or-later | That others met [the mute problem](../concerns/dualsense-microphone-frames-read-as-input.md) and sorted reports by the same nibble. Its patch's message and its routing header were read; nothing copied |
| The kernel's `hid-playstation` | The pad's driver. On USB it picks the speaker or the jack since 6.18 and reports the jack's switches; on Bluetooth it has no audio, and parses every `0x31` report as state | GPL-2.0 | How a report is accepted, the mute button's handling, the flags' names. Read on GitHub's mirror of mainline |
| SDL, `SDL_hidapi_ps5.c` | The pad as games and Steam read it from its raw node | Zlib | That it too parses a `0x31` report without reading its second byte |
| alsa-ucm-conf | The use cases PipeWire applies to the pad's card | BSD-3-Clause | Which channel is what, and that the card needs no profile set |
| TisVlay, `tisvlay-session/src/screencast.rs` at `cab08cc6` | `pipewire-native` on a thread of its own, watching the graph | The template | The client, its plugin-directory check and its thread, to be copied |

**The kernel's list,** read through its patchwork, the archive itself refusing a fetch:

- The driver's author, of Sony, on 2021-02-15, in the thread on the mute button's patch: the microphone "is supported using USB, not yet using Bluetooth (uses a custom protocol)", the pad's other audio features "all work using custom protocols", and the work was deferred as "very complicated".
- The same author on 2025-06-09, reviewing the audio jack series, read in the maintainer's browser on 2026-12-13: he sees no path to Bluetooth audio in the kernel's driver, the pad's Bluetooth audio being Sony's own and compressed, and says it would have to be done "in userspace in something PulseAudio like". That is the suggestion the RFC below cites, and it is what this plan does. On 2025-07-22, in the same thread: Sony was then starting to study Bluetooth audio formally, which he called easier in its plumbing for being all HID; and the console changes a pad's volume by output reports, not at the sound card, so he doubted the USB sound card's own volume was the whole of it.
- The audio jack series, Cristian Ciocaltea of Collabora, v2 on 2025-06-24 and merged for 6.18, which Phoronix reported on 2025-09-24: it detects the jack and routes "the right channel of the audio source" to the mono speaker, on USB only.
- Two patches for the microphone's frames read as input, both open on 2026-12-13 and delegated to the HID maintainer: Du Yijie's "HID: playstation: ignore DualSense Bluetooth microphone reports", v1 on 2026-10-26 and v2 on 2026-11-25, which closes [a Fedora bug](https://bugzilla.redhat.com/show_bug.cgi?id=2554570) opened on 2026-10-17 with a program that reproduces it; and Macauley Lim's RFC of 2026-11-13, "Ignore Bluetooth input reports with interleaved microphone data", written while streaming audio to the pad from a userspace daemon through hidraw, as its author says the driver's author suggested, and asking whether Sony is looking at Bluetooth audio itself.
- Neither patch has had a reply on the list: each thread, and the first patch's v1, is its one message, read in the maintainer's browser on 2026-12-13. The v2 says it renamed things "per maintainer suggestion", which was made somewhere the archive doesn't show.
- A series for `snd-usb-audio` about the DualSense's input handles, v6 on 2026-12-12, not read.

### The crates

| Crate | What it is | By its own page, 2026-12-13 | Here |
|---|---|---|---|
| `pipewire-native` 0.2.0 | A client of PipeWire's protocol in Rust, PipeWire's own project | MIT; six releases since 2025-09; its README says sending and receiving audio is further work | Built and run: a node and a link made. TisVlay ships it |
| `pipewire` 0.10.1 | Bindings to libpipewire | MIT; fourteen releases since 2019 | Built and run on 2026-12-15: nodes, links and a restart. [Compared](#found-on-2026-12-15-a-panic-in-the-client-and-which-client) with the one above |
| `pulseaudio` 0.3.2 | A client of PulseAudio's protocol in Rust | MIT; seven releases since 2023-12; no shared memory yet; seven dependencies | Built and run: a sink's monitor recorded |
| `opus-rs` 0.1.42 | A port of libopus to Rust | BSD-3-Clause; forty releases since 2026-02; says it forbids `unsafe`, though its arm64 code has some, needs no allocator and is tested bit for bit against libopus | Built and run: the pad's frame encoded and the microphone's decoded |
| `opus` 0.4.0 | Bindings to libopus | MIT or Apache-2.0; the most used | Not built. The fallback for the codec; libopus itself was used through `ffmpeg` |
| `unsafe-libopus` 0.2.0 | libopus 1.3.1 translated to Rust by machine | BSD-3-Clause; last released 2024-11; its README calls its testing weak | Not built |
| `mousiki` 0.2.1 | Another Opus in Rust | MIT; three releases | Not built; its repository couldn't be read |

Each one's dependency review is owed at the step that adds it ([build.md](../build.md)).

### What could not be checked

- **The kernel list's own archive,** lore.kernel.org, answers an automated fetch with a challenge, and one mirror of it has moved behind Tor. Its patchwork answers, and the threads themselves were then read through the maintainer's browser, so nothing of the list is left unread that this plan cites. What stays unknown is what isn't there: any reply to the two open patches.
- **Phoronix** refused a fetch and was read from the Internet Archive's copy.
- **Taken on a README's word:** the licenses of DS5_Bridge and SAxense, and everything LinuxAudio4Dualsense5 says that a spike didn't repeat, its web interface and its LED analyzer among them.
- **Read and not tried:** DS5Dongle's two-frame report `0x39`, its resampling of 512 samples to 480, and its rules for silence; DualWave's patch, which was not built.
- **Never tried on hardware:** a DualSense Edge, a DualShock 4, a pad with other firmware than the maintainer's, a Bluetooth adapter other than theirs, and two pads at once.

## The shape proposed

Built as far as the profile: the core's audio nodes and the schema that writes them. Its words are the maintainer's, chosen on 2026-12-13: the ends' names, the jack followed, no gains, one list of modes, the end as a table's key. It follows what feedback does: [the graph answers one question](../architecture.md#feedback), and something beside the input thread applies the answer.

**The graph answers two more questions,** for each virtual pad with audio: which pads' speakers does its sound reach, right now, and which pads' microphones does it hear. An audio node is a node of the same graph, of a kind of its own, validated with the rest and stepped with it. It joins one end of one virtual pad to some of the profile's pads, and each step works out which. A step that changes an answer is seen by asking again, as a node that selects another input is. The audio thread turns the answer into PipeWire links for a pad on USB, and into which pads' writers are fed for a pad on Bluetooth.

**In a full-form profile,** an `[audio.<name>]` table for each node:

```toml
[sink.player-one]
input = "first"
identity = "dualsense"

[switch.hand-off]                  # a named switch, which the controls' toggle follows too

[audio.sound]                      # a game's sound, out to pads
speaker = "player-one"             # the virtual pad, by its sink's name
pads = ["one", "helper"]           # sources' names; every one of them, with no mode written

[audio.voice]                      # microphones, in to the game
microphone = "player-one"
pads = ["one", "helper"]
mode = "selected"
switch = "hand-off"                # or a button's name, or { button, input }, or false
```

**A table is for one end of one virtual pad:** it has `speaker` or `microphone`, never both, naming a sink. A pad's `speaker` is its sound, out of plugged headphones if there are any and its speaker if not, and its `microphone` a plugged headset's if there is one and the built-in if not: each follows the pad's jack, as the pad does on a console, and a profile has no word for the headphones or the headset. On USB the kernel's driver does the following; on Bluetooth the daemon does, from the plugged bits the pad's input report carries. A pad with no such end is skipped as a pad without lights is skipped by a virtual DualSense's lights.

**Four modes, the same whichever way the sound goes:**

| `mode` | The pads joined |
|---|---|
| `all`, and none written | Every one of the table's pads |
| `selected` | The one its `switch` last selected: a button of its own, a named switch's selection, or a client's |
| `active` | The ones the virtual pad's feedback goes to: whoever a game's rumble reaches, which moves with the controls |
| `held` | The ones holding the table's `button`, for as long as each holds it |

A pad that is gone is joined to nothing. A button an audio node reads is taken from its pads for every node and every game, as a named switch's is, and a profile where that would keep a node's own button from it is refused with which.

**A mix has no gains.** Each microphone is in it at the level its pad gives, which the desktop's sound settings change.

**In a preset of two pads,** two keys, each `none`, `both`, `primary`, `assist` or `active`:

```toml
mode = "toggle"
primary = "0a:1b:2c:3d:4e:14"
assist  = "a4:5e:60:c1:22:07"
speaker = "both"
microphone = "active"
```

Each key is an audio node of its name for the preset's one virtual pad. With neither, or with `none`, a preset makes no audio node and no PipeWire node, as today. The presets of one pad and several virtual pads have no audio keys.

**Audio haptics** have no key. The rear pair of a virtual pad's sink goes to the pads its feedback reaches.

## To find out

Sorted by when each must be known. What a spike answered is under its finding and no longer here.

**Before the step that needs it:**

- **Two DualSenses,** for the audio thread, by hand once it is built: the match to a card and the remaking of links [were found](#found-on-2026-12-15-a-pads-card-the-registry-and-a-restart) with one.
- **The jack on a hidden pad on USB,** for the audio thread: whether the kernel's driver still routes by the jack while the daemon writes whole output reports to the same pad.
- **The pad's clock,** for the Bluetooth speaker: whether it drifts from the machine's over minutes, and what the pad does when it runs dry or over.
- **The delay through PipeWire's PulseAudio server,** for the Bluetooth speaker.
- **Which kernels read a Bluetooth pad's microphone as its buttons,** for the microphone's step: [the fix](../concerns/dualsense-microphone-frames-read-as-input.md) is under review, and until it is in the kernels users run the step needs another way out or a minimum version, and a way for the daemon to tell which kernel it is on.

**While building, or by a game:**

- **What a surround game with no haptics does to the actuators.** A virtual pad's sink has rear speakers as far as a game can tell. Cyberpunk 2077 [sent haptics there](#found-on-2026-12-16-a-game-with-the-pad-hidden) and nothing else that was felt; a game that knows no DualSense may send what is behind the player.
- **Whether a link's click is a fault,** and whether a Bluetooth pad's speaker pops when its stream stops for a silence. Both were played and neither judged.
- **What had the pad's microphone silent on USB** until it was plugged in again, and how the daemon would know a capture that gives nothing.
- **What links held open cost a pad,** its card streaming silence for as long as a setup runs.
- **Kernels before 6.18,** where nothing routes the speaker on USB. Whether the daemon sets the route itself for a hidden pad, or the feature has a minimum version.
- **The Flatpak,** for a pad on Bluetooth: the daemon in the sandbox needs PipeWire's PulseAudio server's socket, which the manifest doesn't grant.
- ~~Which field unmutes a Bluetooth pad's microphone.~~ [Found](#found-later-that-day-the-mute-light): audio mute, in the ordinary report. What the pad's own mute button and its light should do to a microphone a setup routes is still open.

## Spike: the engine on USB

Answers who moves the samples. One DualSense on USB, then two, with the maintainer listening.

1. With `pipewire-native`, from a throwaway binary: make a four-channel sink and a two-channel source, link the sink's front pair to the pad's, play a tone, and move the link to a second pad while it plays. Note the click, if any, and whether a volume ramped down before and up after hides it.
2. Measure the delay from the virtual sink to the pad against playing to the pad directly.
3. Link the rear pair to the actuators, with and without a rumble playing, hidden and not.
4. Link two pads' microphones to the source, mixed and one at a time.
5. Restart PipeWire, unplug a pad, and note what is left and what must be made again.
6. Only if links fail on the click or the delay: the same with a stream of the daemon's own through libpipewire, and what linking it costs the packages.

The finding says links or samples, what `pipewire-native` couldn't do, and what the rumble and the jack did.

### Found (2026-12-13)

The parts that could be measured without ears or hands, on the maintainer's machine (Linux 7.3.8, PipeWire 1.6.11, WirePlumber), one DualSense on USB and not in a setup. Steps 1 and 2 are answered and step 6 was not needed to answer them; steps 3 to 5 are owed. It was made first with PipeWire's own tools (`pw-cli`, `pw-link`, `pw-record`) and then, for what the client can make, with a throwaway program on `pipewire-native` 0.2.0, built in TisVlay's dev shell.

**The nodes can be made, and nothing else in the session reacts.** A four-channel sink (`FL FR RL RR`) and a two-channel source from the `adapter` factory with `support.null-audio-sink` showed in the desktop's list under the names given. WirePlumber linked neither to anything and left both defaults where they were, and links made by hand stood untouched for the five minutes they were watched.

**`pipewire-native` makes them too.** `Core::create_object` made the sink and a link (`link-factory`, by node and port ids), both answered ok and both showed in the graph; when the program exited, both were gone. So a setup's nodes and links end with the daemon's connection with nothing to put back, and nothing is linked beyond what TisVlay links. Not tried with it: a volume set, the registry read for a pad's ports, a server that restarts.

**A virtual sink and a link add no delay.** A burst played into the virtual sink was recorded at its monitor and at the pad's sink in one capture: it arrived at both on the same sample.

**A link unmade is a step, and so is a volume.** A 440 Hz tone through the virtual sink to the pad, recorded as the pad's sink was given it: with the link removed mid-tone, the samples run -438, -453 and then 0, from 88% of the tone's peak to nothing in one sample, on a quantum's boundary (1024 samples here); made again, 0 then 303. Setting the sink's volume to 0 and back did the same, whole blocks at full level beside whole blocks at none, with and without `volumeRampSamples` set. So nothing PipeWire was asked for here fades, and a hand-off in the middle of a sound will click, as loudly as the sound was at that instant. How much that matters is for ears: a switch between two pads that both play the same sound (`both`) changes nothing, and one in a silence clicks not at all.

**A linked sink keeps the pad's stream running.** With the virtual sink linked to the pad and nothing playing, both stayed `running` and the card's playback stayed open (`/proc/asound/card2/stream0`), where an unlinked pad's suspends in seconds; unlinked, it stopped. So links held for as long as a setup runs keep every pad's sound card streaming silence. What that costs a pad, on a battery above all, isn't known.

**The card needs no profile set.** PipeWire applies alsa-ucm-conf's `USB-Audio/Sony/DualSense-PS5.conf`, whose first use case, `Direct` ("keep this use case first - wine compatibility"), is the card as it is, four channels out and two in, and that is what the card was in. Its other use case says which channel is what: the mono speaker is hardware channel 1, the front right; the headphones are channels 0 and 1; the built-in microphone is capture channel 0; and its `Speaker`, `Headphones`, `Mic` and `Headset` devices follow the card's `Headphone Jack` and `Headset Mic Jack` controls. So what the plan said of `pro-audio` was wrong, and a profile's `speaker` and `headphones` are the same two channels: which one sounds is the pad's output path, the kernel driver's to set.

**The microphone gave nothing,** and this is unexplained. A recorder on the pad's source ran and was handed no sample (`ticks:0`), alone or with the speaker playing; `ffmpeg` on `hw:Controller` blocked in its read until killed, while the card said its capture was `Running` at 48000 Hz. Nothing in the kernel's log. So step 4 was not run, and the actuators couldn't be measured by the pad's own microphone either; the pad's motion node, the other way to measure them, isn't the user's to read.

**What this says of the engine.** Links do the routing with no delay, no new linked library and TisVlay's client. They can't fade, can't give one route a gain without a node of its own in between, and keep the pads' cards awake. Carrying the samples would fix the first two, at the cost of libpipewire and of everything a mixer owns. The choice turns on whether the click is heard as a fault.

**Owed, by the maintainer with the pad in hand:**

- ~~Hear a link moved mid-sound.~~ Played twice, and [not judged](#found-later-that-day).
- Step 3 on a hidden pad, and what the actuators feel like; not hidden, they were [measured](#found-later-that-day).
- ~~Why the microphone gives nothing.~~ It [records](#found-later-that-day) since the pad was plugged in again.
- Step 4; step 5 was [found since](#found-on-2026-12-15-a-pads-card-the-registry-and-a-restart); and a second DualSense for the hand-off between two.

### Found later that day

After the maintainer had plugged the pad in again, and with it in their hands.

**The microphone records.** Two seconds from the pad's source peaked at -1 dB, and the desktop's meter showed its level. What had it silent before isn't known: the same pad, port and recorder, and only the plugging in between. So a pad's capture can be up and give nothing until the pad is plugged in again, and nothing said so.

**The actuators sound from the rear pair.** What this run says of a rumble beside them is wrong, and [put right since](#found-on-2026-12-15-rumble-or-sound-on-the-actuators-not-both). A 250 Hz tone on the rear two channels alone, the front two silent, played to the pad's own sink; the pad's microphone, in a band 20 Hz wide at 250 Hz, measured against a floor of -91 dB:

| | At 250 Hz |
|---|---|
| Nothing playing | -91 dB |
| The tone alone | -66 dB |
| A strong rumble alone, by the kernel's effect on the pad's event node | -90 dB |
| The tone during that rumble | -67 dB |
| The tone after the rumble had ended | -68 dB |

It was read at first as the two being there at once. The tone alone is some 30 dB louder where nothing has rumbled the pad: by every sign the actuators were already switched to rumble for the whole of this run, and what was heard was what leaks through. In the hands: the maintainer "felt a rumble" in that run, and didn't say whether the tone was felt apart from it.

**The click was played and not judged.** The tone with three cuts played twice through the pad's speaker. The maintainer said of it "Sounds fine", and asked afterward said they hadn't been listening for the click. Links stay decided, on their other merits, and a click is to be judged in a game.

### Found on 2026-12-15: a pad's card, the registry and a restart

What the audio thread had to know first, with a throwaway program on `pipewire-native` (`registry-probe` on the spikes' branch). The match and the links were made on the maintainer's own server with one DualSense on USB, in no setup, and nothing but silence sent. The restarts were a private PipeWire and WirePlumber 0.5.20 in a directory of their own, WirePlumber in its `policy` profile, which opens no hardware, with a second virtual sink in the pad's place. So the maintainer's sound was never stopped, and no restart was seen with a real card.

**A pad and its card share a USB device in sysfs, and that is the match.** The nearest parent with a `devnum` is the same, `usb1/1-1`, above `/sys/class/input/event8` (interface 3) and above the card (interface 0). PipeWire says where a card is in `device.sysfs.path`, so no name is compared, and two DualSenses, which share their names, should come apart by it; two weren't there to try. The machine's other two cards have no USB device above them and fell out.

**The registry announces all but that path.** A node comes with its `device.id` and `media.class`, a port with its `node.id`, `port.direction`, `audio.channel` and `port.monitor`, none needing a bind. A device's announcement lacks `device.sysfs.path`, so each `Audio/Device` is bound once for its info. From connecting to the pad's sink and source known and four links asked for took 11 ms. The links went monitor to playback, channel by channel, the machine's default sink stayed what it was, and nothing was left when the program ended.

**A made object's id comes by `bound_props`, not `bound`.** The client has a listener for each, and PipeWire 1.6.11 sends only the second: the first run waited on `bound` and linked nothing.

**A lost server is an event, and so is its return.** The client reports the loss at once as an error on the core's proxy, whether the server is killed or stopped, and everything is then made again on a new connection. What to wait for depends on who holds the socket, and neither needs a timer:

- systemd does, as on the maintainer's machine (`pipewire.socket`, `RemoveOnStop=no`): connecting succeeds while the server is down, and the requests wait in the socket until it is up.
- The server does: the socket goes with it, connecting fails, and inotify on the runtime directory says when it is back, the watch placed before the attempt so that none is missed. 8 ms after a server killed and started at once, and after one left down for 2 s.

TisVlay's loop sleeps 250 ms between looks at a flag and backs off between attempts. The audio thread waits on a channel and on inotify instead.

**A virtual sink has no ports until the session manager gives it some.** With PipeWire alone the sink is made, has an id, and shows no port, so there is nothing to link and no error says so. WirePlumber arriving gave it ports and the links followed. WirePlumber restarted by itself rebuilt every port of both sinks in two passes, 1 ms apart, which took the links with them while the connection stayed up. So links are made from what ports there are whenever one appears or goes, never once at the start; done so, all four came back each time.

**What this says for the audio thread.** One loop over events: the route from the input thread, the registry's objects coming and going, the connection lost. Its state is the registry as plain data and the links it has made, and each event ends in the same question, which links should there be and which are there, so a pad plugged in late, WirePlumber restarted and a switch moved are one case. That function is what the unit tests are for.

**A test without a DualSense is half answered.** A private server, WirePlumber's `policy` and a second virtual sink need no card, no root and no VM, and cover the links and both restarts. The match to a card isn't covered, the stand-in being in no sysfs: its two halves, the walk up to a USB device and a path compared, are plain functions over a directory and a string.

**A pad unplugged and plugged in again is linked again.** The maintainer did it later that day with the program running, into the same port. The card went first, then its two nodes 38 ms after, and the virtual sink stayed. The card came back under a new id, its path told in the first info, its nodes 8 ms after that, and the four links were asked for 8 ms later. The machine's default sink and source were the same after as before. Two things to build for:

- A device's later infos came without its path, three of them within 4 ms. An info says in its mask what it carries, so one that doesn't carry the properties leaves the match as it was.
- The pad's event node came back as another, `event8` as `event325`. The match is made from the node the daemon has now and not kept by its name.

**Not seen:**

- Two DualSenses, and a pad plugged into another port than it left.
- A restart with a real card in it, where the pad's device comes back only once WirePlumber has found it.
- The client's handlers for PipeWire's `add_mem` and `remove_mem` are `todo!()`, read in its source: a server that sent either would panic the client. Neither came in these runs. What that would do is [found below](#found-on-2026-12-15-a-panic-in-the-client-and-which-client).

### Found on 2026-12-15: a panic in the client, and which client

Looked into before the audio thread was begun, since the plan had the thread kept from taking the daemon with it and a thread turned out not to be enough.

**A panic in `pipewire-native`'s loop ends the process.** Its event loop is PipeWire's own, in C, which calls back through functions declared `extern "C"`, and Rust aborts where a panic would cross one. A callback that panicked under `catch_unwind`, on a thread of its own, ended the program with exit 134 (`abort-probe`). In the daemon that is every virtual pad gone in the middle of a game.

**The two handlers known to panic aren't reached by what the plan does on USB.** PipeWire sends `add_mem` and `remove_mem` when a block joins or leaves a client's memory pool, and in the whole of 1.6.11's source only `module-client-node` puts one there, for a client with a node that carries samples. This plan's daemon makes nodes and links on the server and has no such node. Upstream's main has both handlers unwritten still. What else could panic there is not known; the client has many an `unwrap`.

**There are two clients of PipeWire's own protocol for Rust,** both PipeWire's project's, and nothing else found does the job. The restart above was run through both, with the same result.

| | `pipewire-native` 0.2.0 | `pipewire` 0.10.1 |
|---|---|---|
| What it is | The protocol in Rust, with PipeWire's C plugin for its loop | Bindings to libpipewire, the C library every other client uses |
| Use | 1,800 downloads in 90 days; no published crate but its own tools depends on it; TisVlay ships it | 2.8 million; `cpal`, `ashpd` and `xcap` among some forty that depend on it |
| Upstream | Says its API will change; last release 2026-09-30, last commit 2026-11-16 | Says its API will change; last release 2026-08-19, last commit 2026-10-02 |
| A panic in a callback | Aborts, the crate's own code included | Aborts; its own code there is thin, so it is ours that matters |
| Known faults | An abort on reconnecting, which 0.2.0 has the fix for; no samples | Open reports of use after free from safe code, when a listener outlives its object (103, 109, 121, 123) |
| To build | pkg-config and PipeWire's plugin directory | libclang and PipeWire's headers as well, in the dev shell, the packages and the Flatpak |
| To run | `libspa-support.so`, looked for, so the daemon starts without it | `libpipewire-0.3.so` linked, so the daemon doesn't start without it |
| Samples, for Bluetooth | No | Yes, where the plan has the `pulseaudio` crate |

**The `pulseaudio` crate isn't a third way for USB.** It has no C loop, so its panics could be caught, and it can write the request that loads a module, but its client offers no call for it, and what a module gives is a loopback that copies samples with a delay, not a link.

**Where a panic could be stopped:**

- **In the client,** by a patch: its messages all come through one function, `source_io_trampoline` in `pipewire-native-spa`, where a panic could be caught and the loop told to end. (As built it is kept there and raised again from the call that runs the loop, for every kind of callback.) The daemon then drops that connection whole. A few lines, carried as evdev's are and offered upstream. It doesn't stop a crash in C.
- **In a process,** the daemon starting its own program as a helper and speaking to it over a pipe. It stops everything, a crash in C included, and takes `SPA_PLUGIN_DIR` out of the daemon's environment. It costs messages, a child to look after, and more to explain.
- **Nowhere,** with the daemon's service restarting it after 5 s (`Restart=on-failure`), which loses every virtual pad and starts again only the setups that start by themselves.

**After a failure,** a server lost is not one: it comes back by an event, as found above. A panic is a fault in the client, met while reading what the server said, and a new connection is told the same things again, so trying again at once most likely meets it again. PipeWire, WirePlumber and this project's services are all restarted by systemd on failure, which limits a loop by counting and by a delay; neither is wanted in the daemon.

**Decided the same day:** [this client, its panics stopped in a fork of it, and tried again when a setup changes](#decided).

### Found on 2026-12-15: rumble or sound on the actuators, not both

A 250 Hz tone at half scale on the rear pair of the pad's own sink, heard by the pad's microphone in a band 10 Hz wide, with the pad on USB in no setup. First with the reports the daemon writes to a hidden pad's raw node, then with the kernel's own rumble on the event node (`haptics-probe`).

| | At 250 Hz |
|---|---|
| Nothing | -98 dB |
| The tone | -37 to -39 dB |
| The tone, the daemon's rumble on, newer marks and older | -74, -81 dB |
| The tone, the daemon's rumble stopped | -38, -39 dB |
| The daemon's rumble alone | -89 dB |
| The tone, the kernel's rumble on | -83 dB |
| The tone, the kernel's rumble stopped, and a second later | -83, -80 dB |
| The tone, after a report that marks nothing | -39 dB |
| The tone, a report that marks haptics select alone (`0x02` of the first flag byte) | -93 dB |
| The tone, the newer rumble marked without haptics select | -39 dB |

**One bit switches the actuators,** haptics select, from sound to rumble, for as long as the last report has it set. The two are never felt together, on any pad, which is the pad's own doing.

**The daemon's way of stopping gives them back.** It stops a rumble with a report that marks none, so on a hidden pad sound is felt again as soon as a rumble ends. This is the pad a setup usually has.

**The kernel's doesn't.** Its driver stops a rumble by marking one of no strength, haptics select with it, so from the first rumble on a pad that isn't hidden the actuators are deaf to sound, until a report goes out for something else, as a light. Only grabbed, a pad in a setup is rumbled so.

**The driver's history gives no reason for it,** looked up the same day. The rumble came in [`51151098d7ab`](https://github.com/torvalds/linux/commit/51151098d7ab832f2a8b8f5c51fe224a9c98fdd5) (2021, by the driver's author at Sony), whose message says the actuators take sound and that there is "no appropriate API yet in the Linux kernel to expose these", so "classic rumble" alone is offered. [`9fecab247ed1`](https://github.com/torvalds/linux/commit/9fecab247ed15e6145c126fc56ee1e89860741a7) (2022) added the newer marks in the same place. The bit is set whenever the strength changes, to nothing included, under the comment "Select classic rumble style haptics and enable it", and neither message says anything of giving the actuators back. It reads as not thought of, not as chosen; that is this plan's reading. SDL's driver does the other: it names the bit "Disable audio haptics", sets it only while a motor runs, and says that "leaving emulated rumble bits off will restore audio haptics".

A game that drives a DualSense's actuators by sound has no need to rumble it too, and is expected to do one or the other; none was tried.

### Looked up on 2026-12-15: what the speaker is for

The maintainer asked how the PS5 means the pad's speaker to be used. Sony's own documents for developers aren't public and weren't seen. What can be read agrees:

- **It is a place of its own, not the game's mix.** [Unity](https://docs.unity.com/en-us/engine/6000.7/script-reference/unityengine/audiosource/playongamepad) sends one sound at a time to one player's pad, and has [three outputs](https://docs.unity.com/en-us/engine/6000.7/script-reference/unityengine/gamepadspeakeroutputtype) there: the speaker, the vibration, and a second pad's vibration. God of War Ragnarök, by [a patch that mends its speaker on PC](https://github.com/Alexsander720/gowr-dualsense-speaker), has a Wwise bus named `Controller_Speaker` with some groups of sounds of its own: sled bells, whispers, a companion's lines.
- **It is mono.** alsa-ucm-conf calls it "Internal Mono Speaker", one channel, the card's second, and the headphones two. The patch found the same on Windows: the first two channels are the headphones', and one path setting sends the right one to the speaker.
- **On PC a game finds the pad's sound card itself** and plays to it apart from the default device.

So a game that means its sound for the pad most likely loses nothing as things are, if it plays the same in both channels; whether games do was not found. It is a game's whole stereo mix, sent to the pad by the user, that loses its left side in the speaker. Both channels linked to the one would mend that and add up: what is the same in both comes out 6 dB louder, and may clip, so it wants a gain, which a link has none of. **Undecided** until a game has been listened to.

### Found on 2026-12-15: a stereo program isn't felt

Whether a program that plays stereo into a virtual pad's four channels would have its music felt, asked before the rear pair was linked, with a sink of four channels that went nowhere (WirePlumber's defaults, PipeWire 1.6.11). Stereo and mono, by PipeWire's own client and by its PulseAudio server, left the rear pair empty; four channels filled it only from their own rear pair. PipeWire can fill it from the front: `channelmix.upmix-method` is `none` unless the user sets it, and at `simple` the rear pair was 3 dB under the front. Who has set that will have every sound felt, and nothing on our side can tell it from a game's own.

### Found on 2026-12-15: headphones on USB are silent until the pad is turned up

The maintainer's first listen to a running profile, with the dev stack and the desktop's sound test, a Bose headset in the jack of a DualSense on USB:

- The front right channel is heard from the pad's speaker, and the rear pair is felt, headset plugged in or not. The pad's microphone and the headset's take each other's place as the jack is used. All as meant.
- **Neither front channel was heard in the headset,** through the virtual pad or through the pad's own sink. So it isn't the links.

Two volumes of the pad's stood in the way or might have, and nothing on the machine sets either:

- **Its sound card's,** `PCM Playback Volume`, read 0 of 100, which is -100 dB. PipeWire says of the pad's route that it has no hardware volume (`route.hw-volume` false), so its 100% is of its own and leaves that at 0, and alsa-ucm-conf's files for the pad don't name it. The speaker was heard at that 0, so it looks to be the headphones' alone.
- **The headphone volume in its output report,** which can't be read back. The kernel's driver, as headphones are plugged in, sets the path to them and no volume, where for the speaker it sets both.

With the card's at 70 of 100 (-30 dB), silent. The report's then set to 100 of 127 by hand, and the card's raised to 85 and to 100: heard in the front channels, at a loudness the maintainer expected once the headset's own volume was up. **Then the card's alone.** The pad plugged in again came back with its card's volume at 0 once more, and the headset silent, the speaker as loud as before. With nothing but the card's raised, to 85, the headset was heard. So the card's volume is what keeps headphones silent, it starts at 0 each time the pad is plugged in, and the speaker doesn't go by it. One doubt is left: a pad keeps its battery through a replug, so it may have kept the 100 its report's volume was given before. A pad never given one, the maintainer's second DualSense, would settle that.

**The daemon raises it,** the maintainer's choice of the same day: for a pad that a running setup has heard, only from its lowest, and to its full, with [the concern](../concerns/dualsense-headphones-start-silent.md) naming the way out in alsa-ucm-conf. Tried on the pad's card: from 0 to 100, a 40 left at 40, and the machine's other two cards left alone.

### Found on 2026-12-16: a game, with the pad hidden

Cyberpunk 2077 under Proton Experimental, Steam Input off, the DualSense on USB hidden as the primary and a DualShock 4 on Bluetooth the assist, in priority:

- **Adaptive triggers and vibration work,** to the maintainer's hands, and both pads play. With the pad only grabbed the game stalled at every press, which is [a concern](../concerns/grabbed-dualsense-seen-twice.md) and not the audio's doing.
- **The game found the pad's own sound card** and played to that, the desktop's default then, and not to the virtual pad's sink, which was silent. The card stays visible, as [decided](#decided), so this works for the pad it belongs to and goes past the profile: no switch moves it and no other pad hears it.
- **It played four channels,** and the rear pair had sound in it, at a peak of -33 dB over 8 s where the front had -19. The maintainer felt actions in it and neither ambience nor music, which says haptics and not the game's own sound from behind. A game with no haptics of its own that plays surround to any sink of four channels would still be felt, and wasn't tried: only [a stereo program isn't](#found-on-2026-12-15-a-stereo-program-isnt-felt).

**Then to the virtual pad's sink,** the desktop's default changed to it with the game running: its sound followed without a restart, the desktop's slider for that sink worked on it, and it was heard and felt as before. With `speaker` the assist's alone, what is felt stayed on the DualSense, being `rumble`'s to send; with `rumble` the assist's too, it stopped there. So the profile routes a game's sound and its haptics apart, as [decided](#decided), and the two being one sink's channels was not clear to the maintainer from the window: Rumble's help now says what it covers.

**The triggers stayed stiff** on the pad `rumble` had left, the effect a game last set. A pad no game's feedback reaches has them turned off since, and keeps its light. Felt by the maintainer the same day, on the rebuilt stack: the triggers follow the profile's Rumble choice.

## Spike: a DualSense on Bluetooth

After the USB steps are built, or beside them if the maintainer wants it sooner. One DualSense paired to the machine, hidden by a running setup.

1. Write report `0x36` with a tone to the pad's raw node at its own interval, beside the daemon's ordinary reports, and hear it: the speaker, then the jack, then the actuators.
2. Turn the microphone on and read input report `0x31` both ways: show the daemon's reader can tell a microphone's report from the pad's own, and what the kernel's driver makes of them on the hidden event nodes.
3. Settle the codec: libopus through a crate (which, and what it costs the packages and the Flatpak), or an encoder in Rust if one is good enough.
4. Settle how samples reach the daemon from PipeWire, if the engine spike chose links: this half needs them whatever it chose.
5. Say what paces the frames. The interval is the pad's own clock, 512 samples at 48 kHz; what it is driven by, PipeWire's graph or a timer of the pad's writer, is the question.

The finding says whether Bluetooth is a step of this plan or a plan of its own.

### Found (2026-12-13)

Run on the maintainer's DualSense, paired to their machine (Linux 7.3.8, an Intel adapter on `btusb`) and in no setup, by two throwaway programs that open the pad's raw node, which the seat's user may. Steam was running and the kernel's driver bound, each free to write the pad as well. The layouts are DS5Dongle's (`src/audio.cpp`, `src/main.cpp`; MIT), read for this; nothing was read from the AGPL projects but the README the plan already cites. Measured by the pad itself: its motion sensors, in the input reports the same programs read, and its event node. Nobody listened.

**The actuators take sound over Bluetooth, with no codec.** Report `0x32`, 142 bytes, carries haptics alone: a sequence number in the high half of the second byte, a configuration block (`0x91`, a count, a mask, two buffer lengths, a counter), then `0x92`, 64, and 64 signed bytes that are 32 frames of two channels at 3 kHz, and the CRC-32 the pad's ordinary reports end in, seeded `0xa2`. One every 10.667 ms for three seconds, a 150 Hz tone at half scale, with the pad lying still: the accelerometer's spread went from 9, 10 and 9 counts to 247, 1219 and 1457, and back to 8, 11 and 9 as it ended. All 281 writes were taken and none was late.

**The speaker takes Opus in report `0x36`.** 398 bytes: the same head with a mask of `0xfe` and five lengths, the haptics block, then `0x93`, 200, and one 200-byte Opus frame, after one ordinary output report that set the output path to the speaker, its volume and its preamp. The frames were made beforehand by `ffmpeg`'s libopus: 48 kHz, two channels, 10 ms, constant rate, CELT only, each beginning `0xf4`. With the pad still and the actuators sent silence, the accelerometer's spread rose from 9, 11 and 9 to 19, 33 and 24 for the three seconds and fell back: the speaker shaking the pad. That it was a clean tone, and not noise at that level, is for ears. The jack (`0x96` in the speaker's place) wasn't tried.

**The microphone is switched on by one report and its frames are told apart by one nibble.** Report `0x32` with a mask of `0b11` and nothing else turns it on; `0b10` turns it off. Every input report is `0x31` and 78 bytes. An ordinary one has a second byte whose low half is 1, the high half counting; a microphone's has 2 there, and from the fourth byte a 71-byte Opus frame beginning `0xd4`, 10 ms, mono. With it on they came at 100 a second, 199 in two seconds, among the ordinary ones; with it off, none. So the daemon's reader can sort them by that nibble before it reads anything else, and the plan's worry is answered.

**It comes muted.** Every frame of the first capture was Opus's silence (`d4 ff fe`, then zeros). After one ordinary output report that set the microphone's volume and cleared its mute, 197 of 199 carried something else. Which of the fields it set did that wasn't narrowed, and the frames weren't decoded, so that they hold the room's sound is inferred.

**The kernel's driver does read them as the sticks.** The pad's event node, with nobody touching the pad: its axes within 2 of rest before, at 127 and 253 from it during the two seconds the microphone was on, a stick thrown to its end, and within 2 again as it went off. That is the phantom input the README warns of. A setup's hidden pad has those nodes kept from games and the daemon reads the raw report, so it costs a setup nothing; a pad in no setup must never be left with its microphone on.

**Sound costs the pad's input.** The pad sent 788 ordinary reports a second at rest, and 695 while either stream was written to it, about an eighth fewer. DS5Dongle goes quiet after 300 ms of silence for this reason, and sends the haptics-only report when the speaker has nothing: the same two rules would suit here, and both are durations to ask about.

**Nothing fought over the pad.** The driver's own reports and Steam's shared the node for all of it, with a sequence number of the programs' own, and no write was refused. Not tried: a game setting lights or rumble at the same time, which a setup's whole output reports would be.

**Pacing held for three seconds.** Each write waited for its place on the monotonic clock, 10.667 ms apart. Whether the pad's own clock drifts from the machine's over minutes, and what it does when it runs dry or over, wasn't reached.

**The codec.** libopus does it and is everywhere the packages go; crates.io has bindings to it (`opus` 0.4.0, the most used and current), a transpiled copy (`unsafe-libopus` 0.2.0) and two written in Rust (`opus-rs` 0.1.42, `mousiki` 0.2.1). Only the encoder settings are known to work, from libopus by way of `ffmpeg`; none of the crates was built or tried, and whether the two in Rust can make a constant-rate CELT frame of exactly 200 bytes is the first thing to ask of them. The microphone needs a decoder too.

**The way from PipeWire to the daemon wasn't settled.** `pipewire-native` carries no samples ([above](#what-tisvlays-client-can-do)). The candidates are libpipewire for this alone, or PipeWire's PulseAudio server, which was running here (`/run/user/1000/pulse/native`) and has a client written in Rust (`pulseaudio` 0.3.2 on crates.io) that could record a virtual sink's monitor. Neither was tried; the second couldn't be tried by hand, the machine having no `pactl`.

**What this says.** A DualSense on Bluetooth can be given all of it from where the daemon already stands: the raw node it holds for a hidden pad, a writer thread it already has, and a reader that already sorts that report. What it adds is a codec, a way to the samples, and a clock to keep, none of which the USB half needs. That is enough of its own to be built after the USB half as its own steps, in this plan or the next, the maintainer's to say.

**Owed, to ears and time:** the speaker's tone heard; the jack; a run of minutes for the drift; a game's lights and rumble written beside the sound; the microphone's frames decoded; and the codec and the way to the samples each tried in Rust.

**Left as it was found, but for this:** the pad's output path is set to its speaker and its microphone unmuted, until it next connects. The microphone's stream is off.

### Found later that day: the two crates

Both of the crates [chosen to be tried first](#decided), each in a throwaway program, fetched from crates.io and built with the project's toolchain. Neither needed a C compiler or a system library.

**`opus-rs` 0.1.42 makes the frame the pad takes, and reads the microphone's.** An encoder at 48 kHz, two channels, `Application::RestrictedLowDelay`, 160 000 bits a second, constant rate, complexity 0, given 480 frames at a time: 600 frames out, every one 200 bytes and beginning `0xf4`, as `ffmpeg`'s libopus made them, in 28 ms for the lot, 47 µs a frame, on the maintainer's machine. Those frames were written to the pad's speaker over Bluetooth, 562 reports with none refused or late, and the pad's accelerometer rose as it had for libopus's. Its decoder, at 48 kHz and one channel, took all 199 of the microphone's 71-byte frames captured earlier and refused none: 480 samples each, peaking at 0.085 of full scale and averaging -45 dB, a quiet room and not silence. So the microphone's frames do hold sound, which the first finding only inferred. Its dependencies are two optional crates, neither used. Not judged: how the speaker sounds beside libopus's, which is for ears.

**The `pulseaudio` crate 0.3.2 brings a sink's samples to a process.** A virtual sink made as before, a tone played into it, and its monitor recorded by the crate over the socket PipeWire's PulseAudio server listens on, the samples copied through the socket, the crate having no shared memory yet. Asked for 16-bit samples and fragments of 512 frames, it was granted them: 330 chunks of 512 frames of four channels, 10.67 ms apart at the median and 10.82 at the longest, the tone on the front pair at the level it was played and nothing on the rear. Asked for 128 frames it was granted 256, every 5.33 ms. That 512 frames at 48 kHz is the pad's own 10.667 ms is PipeWire's quantum of 1024 halved, and luck; the pad's clock is still its own. With no socket the crate says so at once, which is what the daemon's state would say. Not measured: the delay from the sink to the process, beyond that the tone's start came within the 70 ms it took the player to begin. Its dependencies are seven small crates, `mio` and `futures` among them.

**Silence was sent as nothing, and nothing objected.** Six half-second tones with half a second between them in which no report was written at all, the stream starting and stopping six times: every write taken, the pad's reports at 725 a second across the six seconds, between the 750 of rest and the 695 of sound throughout. Whether the speaker pops at an edge is the maintainer's to hear, and wasn't yet said.

**What this says.** A pad on Bluetooth can be built with no C library added: TisVlay's client for the nodes and links, the `pulseaudio` crate for the samples, `opus-rs` for the codec. What that rests on is PipeWire's PulseAudio server being there, and one young port of a codec. Both have a C library to fall back to.

### Found later that day: the jack

With a headset, one plug for stereo and a microphone, in the maintainer's pad, on Bluetooth still. The maintainer listened and blew into its microphone.

**The jack is one socket for both,** and the pad says what is in it: bit 0 of the status byte at the report's 56th place is headphones and bit 1 a microphone, both set with the headset in. The kernel's driver reports them as switches on a "Headset Jack" device for a pad on USB and makes no such device for one on Bluetooth, so there the daemon reads the bits itself.

**The jack takes true stereo over Bluetooth.** The speaker's block with `0x96` in place of `0x93`, the output path set to the headphones: a tone in the left channel for a second and then the right was heard by the maintainer as "Left, then right", the pad's accelerometer at rest throughout, the speaker silent. Only at a headphone volume of 100: at 56 nothing was heard, so the scale is steep at its low end.

**The speaker can be chosen against a plugged headset.** A tone addressed to the speaker with the headset in came, the maintainer said, from "the pad's speaker". So following the jack on Bluetooth is the daemon's choice to make and not the pad's, and [forcing the speaker](#set-aside) would cost nothing there.

**With a headset in, the microphone's stream is the headset's.** Four seconds of the maintainer blowing into the headset's microphone decoded to full scale throughout. When nobody made a sound the stream decoded to exact zeros after its first second, three times, so the pad seems to send silence for a quiet headset microphone, where the built-in one in a quiet room sent room noise. Whether the built-in microphone is heard at all with a headset in wasn't tried, the pad's body never being tapped. The status byte's bit 2 was clear when the headset went in and set a few reports of the spike's later, and the pad's mute light was then on, the maintainer not having touched its button all session. So something the spike wrote muted the pad by its own account, or lit its light, and which report did wasn't found; the blowing was recorded at full scale with the bit set, so the bit and the light are not the stream's silence either. The maintainer also saw the light flicker rapidly at some point in the session, which moment not noted, and put it out afterward with the pad's button. A light that flickers is two things setting it by turns: the spike's reports and the kernel driver's, or something in the audio reports' own head, written 94 times a second, that the pad takes for its mute. That is to be found before a setup writes any of them, since one writer for all of a pad's reports is what a setup has and the spike had not.

**On USB, the maintainer's own listening** agrees with the use case file: "only the right front channel sounded the speaker and the rear left/right channels vibrated the haptics", the front left not known.

### Found later that day: the mute light

Why the pad's mute light came on and flickered, found by writing each kind of report alone and logging every change of the status byte's mute bit, each step followed by a report that clears it. The headset still in, on Bluetooth, in no setup.

**The bit flickers whenever the microphone's stream is on, and at no other time.** The microphone switched on alone: 19 changes in the 1.2 s before it was switched off. The speaker's report with the microphone's bit in its mask: 56 in a second. The haptics report with it: 42. The same haptics report without it, the speaker's without it, and each of the spike's ordinary reports alone, its route, its volumes and its unmute among them: none. One ordinary report that marks audio mute and mutes the microphone sets the bit once, and one that unmutes clears it, so the bit is the pad's own word for a microphone muted through that field.

**It is the kernel's driver pressing the mute button.** `dualsense_parse_report` in `drivers/hid/hid-playstation.c` toggles its `mic_muted` each time the mute button's bit in `buttons[2]` goes from clear to set, and answers with an output report that sets the mute light and the microphone's mute. It reads every `0x31` report so, a microphone's too, where that byte is the ninth of an Opus frame. Of the 399 frames captured while the maintainer blew into the headset, 214 had that bit set; of 800 of silence, 16. Each such frame between two ordinary reports is a press. So while a microphone hears anything, the driver mutes and unmutes it some tens of times a second, the light following, and the stream is left muted or not by chance: which is the silence the spike's captures fell into, the bit found set, the light found on, and the flicker the maintainer saw. The sticks thrown to their ends are the same misreading of other bytes.

**Hiding doesn't help this.** A hidden pad's nodes are kept from games, but its driver is still bound, still parses every report, and still writes the pad. So a setup that switched on a Bluetooth pad's microphone would have the kernel muting it at random under it. The ways out, none tried: the daemon writing the unmute as often as the driver mutes, a race it would lose audibly; the pad's driver unbound for as long as a setup holds it, which the hiding service may already do for a re-bind and which takes the event node the daemon reads the pad's controls from, so the pad would be read whole from its raw node as a Steam Controller is; or the driver taught to tell the two reports apart, which is a patch to the kernel. This is the Bluetooth microphone's first question, ahead of its codec.

**Others have met it, and a fix is under review.** Looked for on 2026-12-13, the maintainer finding it odd that a driver would do this, and [gathered](#prior-art) since. SDL's DualSense driver parses the report the same way. DualWave, a bridge for the pad's Bluetooth audio on Linux, ships its own copy of the kernel's driver through DKMS with a patch that sorts reports by the same nibble before they are parsed. LinuxAudio4Dualsense5 leaves the microphone off for it. DS5Dongle and vDS never meet it, neither having the kernel's driver on the pad's Bluetooth link. A first look found nothing on the kernel's input list, by web search; its patchwork has two patches for exactly this, both open, one closing a Fedora bug that reproduces it. So it is real, it is the driver's, and the fix is on its way to it. The whole of it, with a way out the list above lacks, a HID-BPF program, is [a concern](../concerns/dualsense-microphone-frames-read-as-input.md).

**The speaker and the actuators are clear of it.** Their reports, with the microphone's bit clear in the mask, changed nothing in the pad's status, the two that DS5Dongle's layouts differ in, four bytes counted or five, alike.

**Left as it was found:** the mute bit clear, the microphone's stream off, the maintainer having put the light out by the pad's button before this ran.

### Found on 2026-12-17: haptics beside a game's lights and rumble

On the maintainer's DualSense on Bluetooth, in no setup and lying still, by one throwaway program that wrote both kinds of report from one thread, as a setup's writer would: the haptics' `0x32` every 10.667 ms, a 150 Hz tone at half scale, and ordinary `0x31` reports that set the lightbar or the rumble, each for two seconds. The spread is the pad's accelerometer's over each tenth of a second, all three axes together, so a gap in the tone would show as a low one.

| Written | Lowest | Middle | Highest |
|---|---|---|---|
| Nothing | 14 | 16 | 20 |
| Haptics alone | 1414 | 1668 | 1920 |
| And the color ten times a second, one sequence number for both kinds | 1690 | 1938 | 2200 |
| The same, a sequence number for each kind | 1516 | 1789 | 1973 |
| And the color with every haptics report | 1691 | 1905 | 2177 |
| The color alone | 12 | 15 | 17 |
| Haptics after one rumble, and a report that ended it | 2084 | 2254 | 2514 |
| Haptics while a rumble is held | 1579 | 1769 | 2062 |
| A rumble held alone | 1812 | 1919 | 2169 |

- **Lights don't disturb them,** at any rate tried, and the pad takes either numbering: one count for both kinds, or one for each. The writer already counts the ordinary reports and [the sound's](#a-pad-on-bluetooth) count themselves, so each keeps its own.
- **A rumble doesn't end them,** as it does [on USB](#found-on-2026-12-15-rumble-or-sound-on-the-actuators-not-both) for a pad the kernel's driver rumbles. The report that ended this one marked no rumble and no haptics' choice, as the daemon's own do; the driver's, which leaves the choice marked, wasn't tried here.
- **During a rumble it isn't known which is felt.** The two together shake the pad no more than the rumble alone, so they aren't added; telling one from the other takes the tone's own frequency, which a spread doesn't show.
- **The pad sent about 340 reports a second with haptics and 390 without,** where [the first spike](#found-2026-12-13-1) had 695 and 788. The same eighth fewer; why both are half isn't known, another pad being on the same adapter this time and not then.
- **No write was refused.** One, of some 1,500, took 21 ms, two frames' time, where the rest took under 2 ms.

Not tried: a trigger effect, a game as the source of any of it, and the speaker's `0x36` beside the same.

### Found on 2026-12-17: a game, over Bluetooth

The maintainer's DualSense on Bluetooth, hidden, the primary of a preset with `speaker = "both"`, and Cyberpunk 2077 under Proton playing to the virtual pad's sink, through the daemon as built in steps 10 to 12:

- **The speaker was clean:** no crackle, no pop as a sound stopped for a silence, which settles the pop [left to a game to judge](#decided), and not late.
- **The jack works both ways,** headphones plugged in and out as the game played.
- **Nothing had changed after ten minutes,** of the sound or the controls. So the pad's clock, if it drifts from the machine's, doesn't by enough to be heard in that time; nothing corrects for it, and it wasn't measured.
- **Haptics felt about as they do on USB.**
- **Lights, triggers and rumble went on beside it,** which were seen and felt before the sound was built.

Not tried: hours of play, another Bluetooth adapter, and two such pads.

### Read on 2026-12-17: ways round the kernel's reading of the microphone

The question was whether a hidden pad can be read without the driver that takes its microphone's frames for buttons. Read in the kernel's source for 7.3.8 (`hid-core.c`, `hid-generic.c`, `hid-playstation.c`, `drivers/hid/bpf/`); nothing was run on a pad, each way wanting root.

- **No driver at all gives no raw node.** A report that comes while a HID device has no driver is dropped (`__hid_input_report`), and the raw node is made by whichever driver starts the device. So unbinding is not enough: another driver has to take the pad.
- **The plain driver, `hid-generic`, won't take it while `hid-playstation` would,** unless one of two things says to. One is a setting of the one device (`HID_QUIRK_IGNORE_SPECIAL_DRIVER`), which nothing outside the kernel can make for a pad on Bluetooth: usbhid's parameter is for USB, and a HID-BPF program may write a device's name, address and path and not its quirks. The other is a switch for the whole machine (`ignore_special_drivers` of the `hid` module), writable by root as it runs, and read as a device is bound. Set for a moment, it would reach any other device that came in that moment; and a pad bound so is given back to its driver if a driver with a match of its own is loaded later. It would also cost what that driver gives: the event node the pad's controls are read from, its lights, and its battery.
- **A HID-BPF program can keep the microphone's frames from the driver,** and nothing else of the pad's. Every report passes the programs attached to its device before its driver sees it, and one a program refuses goes no further (`dispatch_hid_bpf_device_event`). That includes the raw node, so the program has to hand the frames on itself, by a ring buffer that a process can be given a descriptor of. The driver, the event node and the raw node stay as they are for everything else, and it ends with the descriptor that attached it. This answers what [the concern](../concerns/dualsense-microphone-frames-read-as-input.md) left open.
- **What that would take:** a program of some twenty lines, loaded by the hiding service with a privilege it hasn't now; a compiler for it as the packages are built, or its compiled form kept in the repository; and a kernel built with HID-BPF and its type information, as the maintainer's is and as was not looked up for the distributions the packages are for. The Flatpak, having no hiding service, gets nothing.
- **The kernel's own fix hasn't moved:** v2 of the patch is still new on the input list's patchwork, from 2026-11-25, and mainline's driver still has no such check. With it, none of this would be needed, on kernels that have it.

**What this says.** The driver can be left in place and the frames kept from it, by a program in the kernel. Reading the pad without its driver is possible only by a switch for the whole machine, and gives up more. Waiting for the kernel's fix costs nothing and reaches nobody yet.

**Owed before any of it is built:** the program tried on a pad, as root: the microphone on for minutes of speech, the pad's mute bit and its sticks at rest throughout, and the frames whole on the other side.

### Found on 2026-12-17: the microphone with its frames kept from the driver

On the maintainer's DualSense on Bluetooth, in no setup, Linux 7.3.8, with `hid-playstation` bound throughout: a HID-BPF program of one function, loaded and attached as root by a throwaway program, which refuses each `0x31` report whose second byte's low half is 2 and puts it in a ring buffer first. The microphone was switched on by report `0x32` and unmuted by one ordinary report, the maintainer talking for three minutes and touching nothing.

| | Ordinary reports | Frames past the filter | By the filter | Mute bit changed | Sticks, most from rest | Buttons pressed |
|---|---|---|---|---|---|---|
| Microphone off, 3 s | 2330 | 0 | 0 | 0 | 0 | 0 |
| On, the filter on, 180 s | 116157 | 0 | 17998 | 0 | 0 | 0 |
| On, no filter, 2 s | 1343 | 200 | 0 | 37 | 128 | 504 |

- **It works.** The driver never saw a frame, and the pad's own reports went on as ever, to the driver and to the raw node. The last row is the same pad a moment later without it, so the rest of the table isn't a test that notices nothing.
- **The sound is whole.** 17,999 frames, 100 a second, none lost; `opus-rs` decoded every one, none of them blank, at -11 to -42 dB over each ten seconds and up to full scale at the loudest, which may have clipped.
- **The pad sent some 645 ordinary reports a second with the microphone on and 775 without,** a sixth fewer.
- **The program goes with whoever attached it.** Its link closed, the driver had the frames again at once.

The same was run before it in a virtual machine (Linux 7.3.7) against a fake pad sending noise: no change in 30 s with the filter, 109 changes of mute and 1340 presses in 2 s without.

**Still to settle, for the maintainer to choose:** whether the hiding service is given what loading this takes. That is `CAP_BPF` and `CAP_PERFMON`, [found after](#found-on-2026-12-17-what-loading-the-filter-takes). The program has to declare a license compatible with the GPL for the kernel's HID functions to be open to it, where CtrlAssist is Apache-2.0. And how its compiled form is made or kept, and which distributions' kernels can load it, are [as before](#read-on-2026-12-17-ways-round-the-kernels-reading-of-the-microphone).

### Found on 2026-12-17: what loading the filter takes

In a virtual machine on Linux 7.3.8 with a fake pad, the spike's program run by systemd as a user of no privilege, given one set of capabilities after another.

- **`CAP_BPF` and `CAP_PERFMON`, both and no less.** Either alone was refused, as was `CAP_BPF` with `CAP_NET_ADMIN`. With the two it loaded and attached under the settings the hiding service's unit has that were tried: no new privileges, no writable and executable memory, the system read-only. The unit's system call filter has to let `bpf` and `perf_event_open` through, which `@system-service` doesn't; the two were only let through together.
- **They are not small.** Together they let a process load programs that can read any of the kernel's memory, and so any program's. The hiding service has no capability at all today.
- **So a program of its own could hold them,** beside the hiding service and not in it: it would load this one filter, for a HID device the hiding service names, hand back the two descriptors, and end. The filter lasts as long as a descriptor of its link is held, as the spike showed, so nothing privileged stays running. Not tried.

**Which kernels can.** Attaching a HID-BPF program this way came with Linux 6.11, from memory. By their packaging as read that day, the kernels of Arch, CachyOS, Fedora 43 and rawhide, and of Debian's current development branch are built with HID-BPF and its type information, as the maintainer's NixOS one is. Debian 13's is not built with it, and Ubuntu 24.04's, at 6.8, is too old. Ubuntu 26.04's wasn't read. Where the filter can't load, the microphone stays off over Bluetooth, and the running profile would say so.

### Found on 2026-12-17: the filter handed over

In the same virtual machine: one program with `CAP_BPF` and `CAP_PERFMON` loaded and attached the filter, sent two descriptors over a Unix socket, its link's and its ring buffer's, and ended. The other had no capability, no new privileges and `@system-service`'s calls alone, so no `bpf` call either. It mapped the ring and read 1007 frames from it in 10 s, none wrong and none past the filter. As it closed the link the frames went to the driver and the raw node again. So nothing that holds the privilege has to stay, and whoever holds the link decides how long the filter lasts: a holder that dies takes it along.

The suggested change to the kernel's fix was run on the maintainer's pad the same day: 60 s, 5999 frames, no change of mute and no press.

### Found on 2026-12-17: how the filter is made and loaded

The spike's loader written again in Rust, and the filter in C with the few kernel types it needs declared in it and found by name as it loads, in place of the 3 MB header made from the running kernel's. In virtual machines on Linux 7.3.8 and 6.12.121, the hand-over as before:

- **It loads on both,** in 4 to 12 ms, and the holder with no capability read some 1010 frames in 10 s on each, none wrong, none past the filter.
- **`libbpf-rs` 0.28 does it,** LGPL-2.1 or BSD-2-Clause, with libbpf built in and the system's libelf and zlib linked. `aya`, which is Rust throughout, has nothing for this kind of program in its source as looked through that day. The helper was 660 kB.
- **The kernel takes `Dual MIT/GPL` for the license it asks for,** so the filter's one file can be had under the MIT license or the GPL, and CtrlAssist stays as it is.
- **The built filter is 3.7 kB, and building it twice gave the same bytes,** as did building it for x86-64 and for arm64. So it can be kept in the repository with a gate that builds it again and compares, with the compiler the flake pins; or built by each package's build, which then needs a clang that can target BPF.

## Steps

Commit-sized, in order. The USB half is whole and can ship by itself; Bluetooth follows as steps of its own. Each names how it is checked.

### A pad on USB

1. **The core's audio nodes, as scenario tests first.** A fan-out and a mix, their modes (multicast and unicast; mix, switched and push to talk), a switch of their own, a named switch shared with a toggle, an absent pad, and the two answers per virtual pad. Checked by the core's tests alone, no devices.
   Built on 2026-12-13: `crates/ctrlassist-core/src/audio.rs`, 27 scenarios in `tests/it/audio.rs`, a property over arbitrary audio nodes, and the no-allocation test stepping one of each mode.
2. **The profile schema.** `[audio.*]` in the full form with the two ends a pad has, every problem reported with where it is, and the presets' `speaker` and `microphone` expanded into it. Checked by the protocol crate's tests.
   Built on 2026-12-13: `[audio.*]` tables and the two presets' keys in `crates/ctrlassist-protocol/src/profile.rs`, a plan's list of audio nodes, and `tests/it/audio.rs`.
3. **The route off the input thread.** The answers reported by a step, as a selection is, and published in the daemon's state. Checked by the device crate's tests with fake pads.
   Built on 2026-12-13: the input thread's `Report::Joined` and its `SwitchAudio` and `SelectAudio` commands, a published virtual pad's `speakers` and `microphones`, and the `select` rpc reaching an audio node by its name. Checked with fake pads in the device crate's tests and in the daemon's.
4. **The audio thread.** `pipewire-native` copied from TisVlay with its plugin-directory check; a virtual pad's sink (four channels) and source made and dropped with the setup; a pad matched to its card; links from the answers, the front pair to a pad's speaker end and a pad's capture to the source; the daemon's state says when PipeWire isn't there. The state also names a pad that has no card. Checked by unit tests, by tests on a private PipeWire server, and by ear on a DualSense.
   Built on 2026-12-15: `crates/ctrlassist-daemon/src/audio/`, its `route.rs` saying which links there should be as plain data, its `client.rs` one connection, and the thread around it; the daemon's state's `audio` and a setup's pad's `no_card`. Run with a DualSense and an Xbox pad on USB: both virtual nodes made and linked, a 440 Hz tone of peak 60 measured at the DualSense's sink at 59 in the front pair and nothing in the rear, the Xbox pad said to have no card, the link gone and back as the selection moved, the machine's defaults unchanged, and nothing left once stopped. Not yet heard by ear, nor with a hidden pad.
5. **Audio haptics with feedback.** The rear pair linked to the pads feedback reaches, moved when a switch moves feedback, and whatever a hidden pad's rumble turns out to need. Checked by hand and by the pad's accelerometer.
   Built on 2026-12-15: the graph's `haptics`, the pads that are there of the ones feedback reaches, for any virtual pad with audio; reported, published and linked with the rest. Watched on a DualSense and an Xbox pad: the rear pair linked to the DualSense while the toggle had it selected and not otherwise, the sound staying where it was. Not felt by hand in a game yet. A hidden pad's rumble needs nothing: the daemon's reports give the actuators back as one ends. A grabbed pad's is [a concern](../concerns/kernel-rumble-silences-audio-haptics.md).
6. **`ctrlassist status` and the reference.** What a setup's audio is doing, in words; the generated pages.
   Built on 2026-12-15: `status` says whether the daemon's audio is on, not in use, or off and why; `setups` lists, under each virtual pad, the pads its speaker reaches, its microphone hears and its haptics drive now, a pad with no sound card said to have none. Each has it in its `--json` too.
7. **The tray, the window and the terminal interface.** The presets' two keys as choices, each a gettext message; `just i18n-extract`.
   Built on 2026-12-15: the two keys are fields of the served form, so the tray, the window and the terminal interface each have them, worded as Rumble's choices are with "Active pad" beside them; a card of their own in the window. What keeps a running profile's audio from being heard, none at all or a pad with no sound card, is said in the window's status, the tray's menu of the profile and the terminal interface's detail, and not notified. All the maintainer's choices of that day. Checked by each client's tests and by drawing the window; not yet looked at on a desktop.
8. **The packages and the Flatpak.** `pipewire` as a build input, the dependency review, the manifest's socket.
   Built on 2026-12-16, by the maintainer's choices of that day: the deb and the rpm recommend PipeWire, the Arch package can only be documented, the Flatpak has PipeWire's socket. The Nix package carries the one plugin its client needs and not PipeWire, which had taken it from 273 MB to 839; it is 275. Each package was built and the repository's install test passed over the deb, rpm and Arch packages in containers; the Nix package's daemon and the Flatpak's, the last in its sandbox, each made a virtual pad's sink and source in the maintainer's PipeWire. Not tried: audio from the deb, the rpm or the Arch package on a machine of their own, and a pad heard from the Flatpak.
9. **The guide and the architecture, for USB.** A page on a pad's audio; what is decided moved to `docs/architecture.md` and what stays untried to `docs/concerns/`.
   Built on 2026-12-16: the guide's Audio page, with the presets' keys and the `[audio.*]` tables in its reference, its troubleshooting and the Flatpak's permission; the architecture's Audio section. The examples were checked against the daemon's own parser.

### A pad on Bluetooth

Each writes to the raw node the hiding service gave a hidden pad, by the pad's own writer thread, never the input thread.

10. **The audio reports, as bytes.** Reports `0x32` and `0x36` built and checked: the head, the haptics block, the speaker's or the jack's block, the sequence and the checksum, beside the ordinary report the writer already wraps; and the reader sorting a microphone's `0x31` from the pad's own by its second byte before anything else reads it. Checked by unit tests against the bytes the spike wrote, and by the stand-in pad on that bus.
    Built on 2026-12-17: `crates/ctrlassist-device/src/sound.rs`, its checksums held to `cksum`'s, and the motion reader passing over a microphone's frame. The stand-in pad on that bus is sent them in the step that first has the writer write one.
11. **Audio haptics by report.** The rear pair's samples, taken from PipeWire's PulseAudio server by the `pulseaudio` crate, brought to 3 kHz and written as `0x32` to the pads feedback reaches, nothing written for a frame with nothing in it. No codec. Checked by the pad's accelerometer, as the spike did, and by hand.
    Built on 2026-12-17: the pad's writer takes it by a queue of its own (`output.rs`), and the audio thread has a thread for each sink that such a pad feels record it and filter it (`audio/carry.rs`, `audio/felt.rs`). Checked on a private PipeWire with its PulseAudio server, started again among it. [Felt in a game](#found-on-2026-12-17-a-game-over-bluetooth) the same day.
12. **The speaker and the jack.** `opus-rs` encoding the front pair, written as `0x36`; the output path and the block chosen by the pad's plugged bit; the pad's clock kept. Checked by ear, and by a run of minutes for the drift.
    Built on 2026-12-17: `audio/heard.rs` encodes, the pad's writer sets its way out as its jack changes (`output.rs`, `dualsense.rs`), and the motion reader notes the jack. Checked by decoding what was encoded and on a private PipeWire. [Heard in a game](#found-on-2026-12-17-a-game-over-bluetooth) the same day, by both ways. The drift was listened for and not measured.
13. **The microphone,** by [a filter in the kernel](#found-on-2026-12-17-the-microphone-with-its-frames-kept-from-the-driver), in a pull request of its own. Proposed on 2026-12-17, for the maintainer's review before any of it is built:
    1. **How the filter is made and loaded, tried first.** The spike's is C built by clang and loaded by libbpf. To settle: whether a loader in Rust can do it or libbpf is carried, whether the packages build the program or the repository keeps it built with a gate that says it is current, and its license, the kernel asking for one it takes for the GPL's, `Dual MIT/GPL` among them. The maintainer's to choose from what is found. [Found](#found-on-2026-12-17-how-the-filter-is-made-and-loaded), and chosen on 2026-12-17: `libbpf-rs` loads it, and each build compiles it, with no compiled file kept in the repository.
    2. **The helper.** A program that is told one HID device, makes sure that it is a DualSense on Bluetooth, loads the one filter for it, hands back the link and the ring, and ends. Its own unit, started by a socket only the hiding service's user can open, with the two capabilities and nothing else. Checked in a virtual machine, with the privilege missing and with a device that isn't such a pad.
       Built on 2026-12-17: `crates/ctrlassist-mic-filter` and its two units, by a user made for each request. Tried by hand with those units on Linux 7.3.8 and 6.12.121: the filter handed to the hiding service's user, a device that is no such pad and any other user refused, and nothing left running. A VM check of the repository's own comes with the hiding service's part.
    3. **The hiding service's part.** A request for the microphone of a pad it has hidden for that client, which asks the helper and passes the two descriptors on. The service gains no capability. The filter goes as the daemon lets the pad go or dies.
       Built on 2026-12-17: a request of its own in the service's protocol, and a case in `just vm hider` with the two as they are installed. The service may now open a Unix socket, which it couldn't, to ask.
    4. **Switching it on and off.** The pad's writer switches the microphone on only once the filter is there, and off before the filter goes; every report that carries sound says which as well, since [the bit is in each](#the-reports-byte-by-byte) and one left clear would switch it off. Only while a route joins it: a `held` microphone is on only while the button is, unless the switching is found to clip the first word.
    5. **Into the virtual pad's source.** The frames decoded by `opus-rs`, the first thing it decodes that a pad sent, and played where PipeWire can link them as it links a card's capture, so that a mix, a selection and a button work as they do on USB. How, the PulseAudio server having no way into a source, is to be tried: a sink of the pad's own whose monitor is linked is the first candidate.
    6. **Said where it can't be had.** A kernel without HID-BPF, or no hiding service: the setup runs, and the running profile says the pad's microphone isn't heard and why, in place of the settings' text that it never is.
    7. **The packages, the NixOS module, the architecture and the guide.** The helper installed ready and started only when asked, as the maintainer chose.
    8. **By the maintainer, on a pad:** a recording through the virtual pad's source for minutes of speech beside a game's sound, haptics, lights and triggers; push to talk; the mute light out and the sticks at rest once the setup has stopped, and after the daemon is killed.

    Chosen on 2026-12-17: the pad's own mute button mutes it, as on a console, the driver's light saying so, and nothing unmutes it against that. Whether a `held` microphone is switched on at each press or stays on is the maintainer's to choose once the time it takes to come on is measured. The filter is to go once the kernels the project supports have the fix.
14. **The packages, the Flatpak and the guide, for Bluetooth.** The two crates' review, PipeWire's PulseAudio socket in the manifest, the daemon's state when that server isn't there, and the guide's page.
    Built on 2026-12-17. The manifest needed nothing: the Flatpak has no hiding service, so no pad in it is hidden and a Bluetooth pad has no way in for its sound, which the guide says.

## Set aside

Each becomes a file under `docs/ideas/` when the plan retires, unless built by then.

- **A sound card on the virtual pad,** so a game's audio haptics find it. Would bring it back: a game the maintainer plays that sends audio haptics only to a DualSense's own card, and a way to a virtual USB device without a kernel module of the project's own.
- **Ends that aren't a pad's:** any PipeWire node a profile names, an assist's headset among them.
- **Loudest wins,** a microphone mode. Would bring it back: the daemon carrying samples anyway, and a hold time that is a profile's own key.
- **The speaker forced against plugged headphones,** or the built-in microphone against a headset's. On Bluetooth the choice is the daemon's already; on USB it is the kernel driver's. Would bring it back: someone who wants the pad's speaker for a game's effects while wearing a headset for its voices, as a console allows.
  The pad has an output path for the two at once, the left channel to both ears and the right to the speaker ([the audio control](#the-reports-byte-by-byte)), which the maintainer chose on 2026-12-13 to leave here with the rest.
- **A gain for each microphone in a mix.**
- **Audio haptics turned into rumble** for a pad behind that isn't a DualSense.
- **A profile that makes the virtual pad's sink the default,** or copies the desktop's output to the pads.
- **Hiding a hidden pad's own card** from other programs.
- **A DualSense Edge and a DualShock 4.** The first is likely the same with another product number; the second has another audio protocol.

## Deviations

- **The engine spike began with PipeWire's own tools,** not with `pipewire-native` as its first step says: they answer what PipeWire does in minutes, and the client was then tried for the one thing only it can show, that it makes the nodes and the link. Only the parts that need no ears were run, with one DualSense, so a link was removed and made again where the step moves it to a second pad.
- **The research was wrong about `pro-audio`,** corrected in place under [What was found](#a-dualsense-on-usb): it took vDS's guide for a real pad's case. The spike's third step no longer sets a profile.
- **The Bluetooth spike ran before the USB half was built,** at the maintainer's word, and on a pad in no setup, opened by its raw node directly, where the plan has it hidden by a running setup. It wrote the actuators first by a report the plan didn't know of, `0x32`, which needs no codec, and made the speaker's frames with `ffmpeg` beforehand, so no codec was linked.
- **The schema lost two of its four ends.** The plan's first sketch had `speaker`, `headphones`, `microphone` and `headset`; the maintainer chose two that follow the jack, after the spikes showed the kernel's driver does the following on USB.
- **The steps were rewritten on 2026-12-13,** from nine for USB with Bluetooth to be planned, to nine for USB and five for Bluetooth, once its spike had shown what it takes. The Bluetooth spike's own steps 3 to 5, the codec, the way to the samples and the pacing, were answered by trying two crates in Rust and not by settling on libopus or libpipewire.
- **The core has one audio node, not a fan-out and a mix.** The sketch had two kinds with a mode list each. Built, both directions are one node that joins a virtual pad's speaker end or its microphone end to some of its pads, with four modes that mean the same either way: all of them (multicast, or a mix), the one selected (unicast, or switched), the ones holding a button (push to talk), and a fourth the full form's sketch lacked, the ones the virtual pad's feedback goes to, which is the presets' `active` and needs no switch of its own because it moves with the controls'. A node's pads are pads only, never another node's output, so audio nodes don't chain. The schema step names the modes for a profile; whether it keeps `fanout` and `mix` as its words is that step's.
- **An audio node's button is taken from its pads for everything,** as a named switch's is: a toggle whose own switch is the same button on the same pad would never see it. So controls and audio that move together follow one named switch, or the audio node is `active`.
- **The schema's words changed from the sketch,** by the maintainer's choices of 2026-12-13 once the core had one node: `mode` with one list where the sketch had `fanout` and `mix`; `speaker = "<sink>"` or `microphone = "<sink>"` with `pads` where it had `from` and `to` and an end named on every pad; and the presets' `microphone` without `mix` or `push-to-talk`. A named switch may now have audio nodes alone to follow it, and its message for one nothing follows says so.
- **A setup publishes the pads joined and not each audio node,** the maintainer's choice of 2026-12-13: a virtual pad's `speakers` and `microphones`, as the names its profile gives the pads, a pad's own id being beside its name in the same setup. An audio node that selects is asked to by `ctrlassist select` with its name, which no node may share, but is not listed, so a client can't yet show or complete it.
- **An audio node's own selection is not carried over a change of profile taken as a setup runs:** it begins again at its first pad, where a toggle goes on selecting what it had. One that follows a named switch with a toggle goes where the toggle is carried. Carrying it wants the same matching of old to new that nodes have, which the step that shows audio in `ctrlassist status` can bring with the names.
- **The restart was tried on a private server,** where the engine spike's fifth step had the maintainer's own restarted: it needs nobody's sound stopped, and can be run again at will. What it can't show is a real card coming back.
- **The audio thread has no VM check,** which the maintainer had chosen on 2026-12-13: the spike showed a private server does as much for the links with no VM, and a card under a USB device in one was unsolved.
- **The session manager's word is waited for,** which the plan didn't foresee: a virtual sink has no ports until WirePlumber gives it some, so links are worked out afresh at each event and never made once.
- **A virtual pad gets both nodes whichever of the two its profile names,** as [decided](#decided): one with a `speaker` alone has a microphone that hears nothing.
- **What another program unlinks stays unlinked** until the route or the ports change: making it again at once would be a fight with whoever did it.
- **The PipeWire tests run in CI,** so its test job installs PipeWire and WirePlumber. The packages' own step is still to come; the Nix package already takes PipeWire as a build input, without which the daemon it builds would find no plugin.
- **What a setup's audio does is in `ctrlassist setups`,** and `status` says only whether there is any: `status` is of the daemon and `setups` of the parts of each setup, as they were before. The audio nodes themselves are still not listed, so `select` can't complete one's name.
- **A pad on Bluetooth is fed by one sink at a time,** the first that reaches it, where one on USB has every sink's links mixed: two virtual pads' sounds to one such pad would want a mixer of the daemon's own, and no preset sends two.
- **A Bluetooth pad's speaker has both sides of a sound together,** where on USB it plays the right channel alone, the kernel's routing: over Bluetooth the daemon makes what is sent, and a side left out would be lost for nothing.
- **The `pulseaudio` crate is used for its protocol and not its client,** whose thread and futures the daemon has no use for: one thread that reads a socket does, and it stops as the socket is shut.
- **A request PipeWire refuses is no lost connection.** The audio thread took every error said of the core for the connection's end, as TisVlay's client does, where reconnecting costs it nothing. Here it took every virtual pad's sink from its game: PipeWire answered a link taken away an instant after a pad's going had taken it with "unknown resource", at two of the maintainer's five unpluggings on 2026-12-15. The server's answers are told from the client's own by the sign of their error number.
