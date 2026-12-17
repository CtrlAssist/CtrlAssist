# A DualSense's headphones are silent on USB until its sound card is turned up

**What happens.** Headphones in a DualSense on USB are silent, through any program, though the desktop shows the pad's volume at its full. The pad's speaker, its microphones and its actuators work.

**Why.** The pad's sound card has a volume of its own, `PCM Playback Volume`, which stands at 0 of 100, 100 dB down, each time the pad is plugged in. The speaker doesn't go by it. alsa-ucm-conf's use case for the pad names no volume, so PipeWire takes the card to have none (`route.hw-volume` false), changes only its own, and leaves the card's at 0. Found on 2026-12-15 on the maintainer's pad (alsa-ucm-conf 1.2.15.3, PipeWire 1.6.11, Linux 7.3.8): at 0 after each of three times it was plugged in, silent at that, and heard with nothing but the card's volume raised.

**What CtrlAssist does.** When a running setup is to have a pad heard, the daemon turns the pad's card up if its volume is at its lowest, to its full, once each time the card comes. A level anyone has set is left. Heard so on the maintainer's pad, plugged in again with a headset in it and a setup running, and nothing else done. So the desktop's slider has the whole range, and a pad in no such setup is as silent as before.

**What isn't known.** Whether it is so of every DualSense, its firmware or a DualSense Edge. The maintainer's pad had been given a headphone volume by a report of its own, for a test, before the card's was raised alone; it may have kept that through being plugged in again, its battery being in it. A pad whose headphones are still silent with its card's volume up would say that the report's is needed too.

**The way out.** alsa-ucm-conf's files for the pad (`USB-Audio/Sony/DualSense-PS5*.conf`) would name the card's volume, for PipeWire to set with its own. Not offered to them yet.

**Closes when.** A release of alsa-ucm-conf has the volume, and headphones are heard in a DualSense that CtrlAssist has not touched; what the daemon does then goes.
