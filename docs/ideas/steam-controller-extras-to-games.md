# A Steam Controller's extras reaching a game through another identity

A Steam Controller (2026) pad is read whole: both trackpads, with touch and pressure, the four back buttons, and capacitive touch on both sticks and both grips are in the pad state. Behind a virtual Steam Controller all of it reaches a game ([the architecture](../architecture.md#a-steam-controllers-trackpads-and-motion)). Behind a virtual DualSense only the right trackpad does, as its touchpad; behind a generic or an Xbox one nothing of it does, and the back buttons serve only as a profile's own buttons, the Gyro button or a toggle's switch.

Ways more of it could reach a game that doesn't read a Steam Controller:

- **The left trackpad as a virtual DualSense's second contact.** A DualSense's touchpad takes two fingers, so the left trackpad's finger could be the second, placed on the left half. A game would read two fingers on one touchpad, a pinch or a scroll that nobody made, which is why the touchpad's rule never mixes two pads' fingers.
- **The back buttons as extra buttons of a generic virtual pad.** SDL's mapping for a generic pad can name four paddles; whether games read them from a generic pad, and Steam, is not known.

**Why deferred.** No other identity has a place for them that a game would read as meant, and the Steam Controller identity is there for games that read one.

**Would bring it in.** Someone asking for the back buttons in a game that doesn't read a Steam Controller.
