# A game's haptics to a USB pad behind a Bluetooth virtual DualSense

A setup's virtual DualSense in its Bluetooth form is written a game's authored haptics by GE-Proton, as Bluetooth reports, and the daemon passes them on to the Bluetooth pads behind it ([the PlayStation identity](../architecture.md#the-playstation-identity)).

**The idea.** The same haptics to a DualSense on USB behind it: the 3 kHz samples brought up to 48 kHz and played into the rear pair of the pad's own card.

**Why deferred.** On USB, PipeWire carries every sample from a setup's sink to a pad's card, and the daemon plays none; this would be the first stream of samples the daemon makes itself. The maintainer chose the Bluetooth pads first, on 2026-12-27, which need no resampling and include a Moonshine stream's pads.

**Would bring it in.** Someone playing on a USB DualSense behind a Bluetooth virtual DualSense and missing the game's haptics.
