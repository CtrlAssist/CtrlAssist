# A game's speaker sound through a Bluetooth virtual DualSense

GE-Proton writes a Bluetooth DualSense the sound a game plays on the pad's speaker in the same reports as its haptics, as Opus (`0x93`, or `0x96` for headphones). A setup's virtual DualSense in its Bluetooth form would be written it too ([the PlayStation identity](../architecture.md#the-playstation-identity)).

**The idea.** Decode it and send it on to the speakers of the pads behind, by the profile's Speaker choice, as the setup's sink's sound is sent now.

**Why deferred.** The maintainer chose haptics alone first, on 2026-12-27. The profile's Speaker choice already carries a game's sound through the setup's sink, so a game that plays to the pad's speaker is the only one that loses anything.

**Would bring it in.** A game played through a setup whose speaker sound is missed, as a game that plays a radio or a call on the pad's speaker.
