# Some drivers never say a pad's battery moved

A pad's battery is read when something says to, and on no clock ([the architecture](../architecture.md#battery)). What says so is udev's change event for the battery, which a driver causes by calling `power_supply_changed`. `hid-steam` and the generic HID code call it. `hid-nintendo`, for a Switch pad, and `hid-sony`, for a DualShock 3, never do, read in mainline on 2026-12-19, with no patch for either seen. `playstation`, for a DualSense and a DualShock 4, does only from Linux 7.5.

So such a pad's level is as old as its last reading: as it connected, or as a setup with it last started or took a change. A DualSense or DualShock 4 a setup reads by its raw node is the exception on any kernel, the pad's own report saying when; one that is only grabbed, or visible, or in no setup, is not.

**What is known.** On Linux 7.3.9 a DualSense's `status` went between Charging and Discharging five times with no event, and with the 7.5 patch built into the same module, an event each time. Nobody here has a Switch pad or a DualShock 3.

**Risk.** Low. The level shown is one that was true, a session's length old at most, and a virtual pad behind such a pad warns late or not at all. The desktop's own battery list, which polls, stays right.

**Mitigation.** Restarting the profile, or unplugging and plugging the pad, reads it again.

**Closes when.** The least kernel supported has the PlayStation driver's patch, and the Switch and DualShock 3 drivers call `power_supply_changed` or are found not to matter; or a reading is added at some other moment that happens anyway.
