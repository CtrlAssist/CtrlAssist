# A suspend and resume is untested, and a reconnect was seen with no game running

No setup has been run across a suspend. The design says a setup is held and the pad is hidden again before a game can see it, which follows from udev applying rules before a node can be opened. TisVlay found zenoh links can drop across a suspend.

**What is known.** A reconnect was watched on real pads on 2026-11-23, with CtrlAssist as its NixOS module installs it: a DualSense's USB cable pulled and put back, and a DualShock 4 on Bluetooth switched off and on, each as its setup ran. Each time the setup was held, the pad was published as disconnected and then connected, and it came back to its setup with every one of its nodes hidden. No game was running to see whether one caught sight of the pad, and a Bluetooth link that drops by itself, out of range or with a flat battery, was not among them.

**Risk.** Medium: these are ordinary events in a living room.

**Mitigation.** The hiding service's and the daemon's virtual machine checks unplug a fake pad and plug it back in as its setup runs. Nothing stands in for a suspend.

**Closes when.** A setup survives a suspend and a pad power-cycle with a game running.
