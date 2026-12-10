# Checks on real pads that have not been run

Where tests and the virtual machine checks can't reach, the rewrite named a check to run on real pads. Most have been run, and what each showed is in [the architecture](../architecture.md#what-the-platform-does). On 2026-12-06 five of the guide's recipes were played with a DualSense, a DualShock 4 and an Xbox One pad, through a daemon and a hiding service run from the build tree. The checks below have no run recorded, and no other concern tracks them.

- **`identify` on a real pad.** The buzz of `ctrlassist identify` was to be felt on a DualSense and on an Xbox pad, each on USB and over Bluetooth, both alone and while a setup holds the pad, where the buzz goes through the input thread.
- **Each mode in a native game and in a Proton game.** Priority, average and toggle were each to be played in both. The recipes played on 2026-12-06 cover the modes on real pads; which games they were played in, and whether one of each kind, isn't recorded. The same two kinds of game are what [each identity](identity-unverified-input.md) waits for.
- **A trigger effect felt.** A game's trigger effects were seen in the daemon's tap on their way to a real DualSense on USB behind a virtual DualSense. Nobody is recorded as having felt one, on USB or [over Bluetooth](dualsense-bluetooth-output-untried.md).
- **Without the hiding service, beside a running Steam.** With the pads only grabbed, Steam is expected to go on listing a PlayStation pad, which it reads through its raw node, until [the blacklist](../architecture.md#without-the-hiding-service) takes effect at Steam's next start. The blacklist's edit of `config.vdf` was never made beside a running Steam, which may write its own copy of the file back as it exits.
- **The tray's notification for a held setup.** A pad unplugged as its setup runs was to be seen to raise it on a desktop. The tray's icon, its marks and its menu have been looked at on Plasma; this notification has no look recorded.
- **The deb, rpm and Arch packages on a machine.** They are installed in containers, where systemd doesn't run, so the units starting, the udev rule applying and a pad hidden are covered on NixOS alone.

A suspend and resume, also named, is [a concern of its own](suspend-and-reconnect.md).

**Risk.** Low to medium. Each is covered by tests on fake pads or in a virtual machine, and most would show at once to someone who met them; the trigger effect and the blacklist beside a running Steam are the two with nothing but reading behind them.

**Mitigation.** `just daemon-start` and `just hider-dev` run the stack from the build tree for the first five, and `just cli identify <id>` buzzes a pad by the id `just cli pads` prints. The daemon's log at debug level has the tap, which shows what a game asks of a virtual pad.

**Closes when.** Each has been run and what it showed is written where it belongs: in the architecture's observations if it held, or as a concern of its own if it didn't.
