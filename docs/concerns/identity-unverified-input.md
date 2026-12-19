# Virtual pad identities were detected, not played

Each identity was listed and recognized by SDL and Steam, and rumble reached it. No buttons were pressed against a game, so whether each mapped control lands where it should, and what glyphs a game shows, are unverified. The two upper face buttons were crossed between pad families when the maintainer first compared an Xbox pad with a DualSense through the generic identity, in December 2026; they are now converted where a pad is read and where a uinput identity is written ([how](../architecture.md#pads)), which was checked by tests and played once, on 2026-12-09: an Xbox pad and a DualSense in one setup behind the generic identity, the one's X and Y matching the other's square and triangle; the rest of that check is in [its plan](../plans/face-buttons.md#on-hardware). A game's lights were seen on a DualSense over Bluetooth behind a virtual one, on 2026-12-16. Gyro and touchpad through a uhid pad, a Bluetooth-style DualSense, a DualShock 4 identity and any Proton game are untested.

**Risk.** Medium: a wrong mapping is obvious the first time someone plays, and cheap to fix.

**Mitigation.** None beyond the checks named in [hardware checks owed](hardware-checks-owed.md), which close on the same sittings.

**Closes when.** Each shipped identity has been played in a native game and a Proton game.
