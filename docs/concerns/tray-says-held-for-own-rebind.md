# The tray says held and running again for a re-bind the daemon asked

Hiding a pad re-binds its driver, and the pad is away until its nodes are back. A setup with a pad away is held (`settle` in `crates/ctrlassist-daemon/src/setups.rs`), and the tray says of a running setup that turns held "… is held", and "… is running again" when it turns back (`crates/ctrlassist-tray/src/state.rs`). So where the daemon has a running setup's pad hidden, the tray says both, a moment apart, for something nobody did: when the hiding service comes back and the pads grabbed for want of it are hidden, and on NixOS when a switch has udev run its rules again and the service re-binds once more.

**What is known.** Recorded when the workspace was reviewed, in November 2026, and read again in the code in December; not looked at on a desktop since. The daemon doesn't publish such a pad as gone ([the protocol](../architecture.md#the-hiding-services-protocol)); it is the setup's phase that shows.

**Risk.** Low. Two notifications that mean nothing, at a moment the player may take for a pad dropping out.

**Mitigation.** None. Trouble's notifications can be switched off, which also silences a pad that really left.

**Closes when.** The daemon's own re-bind doesn't show as held, or the tray is told which it is and says nothing.
