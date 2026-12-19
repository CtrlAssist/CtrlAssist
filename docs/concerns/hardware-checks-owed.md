# Checks on real pads that have not been run

Where tests and the virtual machine checks can't reach, the rewrite named a check to run on real pads. Most have been run, and what each showed is in [the architecture](../architecture.md#what-the-platform-does). On 2026-12-06 five of the guide's recipes were played with a DualSense, a DualShock 4 and an Xbox One pad, through a daemon and a hiding service run from the build tree. The checks below have no run recorded, and no other concern tracks them; a plan in flight keeps the checks it owes itself, under its State.

- **`identify` on an Xbox pad.** `ctrlassist identify` buzzes a pad, and blinks and sounds one that can. It was seen and heard on a DualSense on USB and over Bluetooth on 2026-12-18, alone and while a setup held the pad; an Xbox pad's buzz, on USB and over Bluetooth, both alone and in a setup, where it goes through the input thread, has no run recorded.
- **Each mode in a native game and in a Proton game.** Priority, average and toggle were each to be played in both. The recipes played on 2026-12-06 cover the modes on real pads; which games they were played in, and whether one of each kind, isn't recorded. The same two kinds of game are what [each identity](identity-unverified-input.md) waits for.
- **Without the hiding service, beside a running Steam.** With the pads only grabbed, Steam is expected to go on listing a PlayStation pad, which it reads through its raw node, until [the blacklist](../architecture.md#without-the-hiding-service) takes effect at Steam's next start. The blacklist's edit of `config.vdf` was never made beside a running Steam, which may write its own copy of the file back as it exits.
- **The tray's notification for a held setup.** A pad unplugged as its setup runs was to be seen to raise it on a desktop. The tray's icon, its marks and its menu have been looked at on Plasma; this notification has no look recorded.
- **A pad on a wireless receiver,** hidden in a setup: its anchor is the receiver, which stays as the pad is switched off ([a pad's anchor](../architecture.md#a-pads-anchor-by-kind-of-pad)). And one switched off between the hiding service's request for a re-bind and udev running it, which is taken for away until it is switched on again.
- **A USB pad that comes back on another port while hidden.** Its setup is expected to take it back and hide it there.
- **The settings window in a made-up language.** `just i18n-pseudo`'s pictures were looked through by the agent that made them, off screen; the maintainer's own look, for what isn't wrapped or doesn't fit, has no run recorded. Nor has a look at a profile's header at the window's least width, where a long name is cut short and shows whole on hover; at "Saving…" and "Applying…" on a profile's row while its request is on its way; or at a dropdown left open while the list behind it is rebuilt. Each is held by a test off screen.
- **The deb, rpm and Arch packages on a machine.** They are installed in containers, where systemd doesn't run, so the units starting, the udev rule applying and a pad hidden are covered on NixOS alone.

A suspend and resume, also named, is [a concern of its own](suspend-and-reconnect.md).

**Risk.** Low to medium. Each is covered by tests on fake pads or in a virtual machine, and most would show at once to someone who met them; the blacklist beside a running Steam is the one with nothing but reading behind it.

**Mitigation.** `just daemon-start` and `just hider-dev` run the stack from the build tree for the first four, and `just cli identify <id>` identifies a pad by the id `just cli pads` prints. The daemon's log at debug level has the tap, which shows what a game asks of a virtual pad.

**Closes when.** Each has been run and what it showed is written where it belongs: in the architecture's observations if it held, or as a concern of its own if it didn't.
