# A game that speaks to a DualSense itself sees a grabbed one twice

**What happens.** With a setup running whose pad is only grabbed and whose virtual pad is a DualSense, a game with support of its own for the DualSense can stall, picture and sound, at each button or stick moved. Seen on 2026-12-16 with Cyberpunk 2077 under Proton Experimental, Steam Input off, a DualSense on USB as the primary. Hidden by the hiding service instead, the same game and profile ran without a stall, its adaptive triggers and vibration working.

**Why.** A grab takes a pad's event node from others and leaves its raw node to whoever may open it, and such a game reads a DualSense by that. So it has the real pad and the virtual one, both a DualSense, and each press from both. That it changes over from one to the other at each, and stalls in doing so, is a guess that fits: moving the pad without pressing anything didn't do it, nor did presses while the game was in the background, nor the profile's audio, on or off.

**Who meets it.** A setup with no hiding service: the Flatpak's, one whose service isn't running, or a profile with `hide = "grab"` or `"none"`. A running profile whose virtual pad is a DualSense says so of each PlayStation pad of its that isn't hidden, in the window, the tray and the terminal interface: it took the maintainer, who knew of hiding, an evening to see that the development service wasn't running.

**What can't be done.** Nothing keeps a raw node from a program of the same user but the hiding service. A virtual pad of another kind may be enough for some games, untried.

**Closes when.** The guide has it among what to look at when a game stutters, and says what a Flatpak's user can do.
