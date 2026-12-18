# What identify does at its edges that a person wouldn't expect

Limits of `identify` as it was built with its lights and tone, the first three found in the review of that change, each left as it is by the maintainer on 2026-12-18.

- **Two identifies of one pad at once share an end.** A pad has one end for its buzz and its blinking, which the later identify sets. A virtual pad identified while a pad behind it is being identified cuts that pad's buzz short, or stretches it. Its tone is another matter: a pad fed its tone plays one at a time, the later taking the earlier's place.
- **The tone is played as far as it can be, and isn't waited for.** `identify` answers once the first of what it does has begun; the tone goes on a thread of its own, and one that can't be played, as with no PulseAudio server of PipeWire's, is said in the log alone. A pad asked by its speaker alone is then answered as identified, in silence, and a DualSense with no rumble is published as having something to be identified by on the strength of a tone that may not come.
- **Which of a virtual pad's pads blink isn't known to the daemon.** Asked by its lights alone, a virtual pad is refused where its setup has no hidden pad whose lights are written. Where it has one that its feedback doesn't reach now, as with the rumble sent to neither, it is answered as identified and nothing blinks.
- **A tone and a game's sound break each other up** on a DualSense on Bluetooth that a setup feeds: the tone is given to the pad's feed beside the game's sound, block for block, and not mixed with it, for the third of a second it lasts.

**Risk.** Low. Each is a signal that is short, cut or missing for a moment, on a request a person makes by hand and can make again; nothing is left in a wrong state after.

**What could be done,** none of it decided:

- An end for each identify of a pad, kept by the input thread, so that one doesn't move another's.
- The tone's start waited for where it is the only thing asked, and its failure answered as a refusal.
- The input thread saying which pads a virtual pad's blink reached, for the reply.
- The tone mixed into the game's sound before it is encoded, in the audio thread, where the latency of a game's sound would need care.

**Closes when** each is put right, or is seen not to matter to anyone.
