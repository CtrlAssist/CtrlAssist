# Identify by the lights of other pads

`identify` blinks a DualSense's and a DualShock 4's lights, whose reports CtrlAssist already writes. Other families have lights a person could tell a pad by: a Switch Pro Controller's and a Joy-Con's four player lights (`hid-nintendo`), a DualShock 3's four (`hid-sony`), an Xbox 360 pad's ring (`xpad`), a Wii Remote's four (`hid-wiimote`). An Xbox One or Series pad has none the kernel sets, and a Steam Controller only its Steam button's brightness.

**Why deferred.** The kernel gives those lights through its LED class, whose files are root's: every `brightness` under `/sys/class/leds` was `root:root 0644` on the maintainer's machine, and `uaccess` doesn't reach sysfs attributes. Writing one takes a udev rule that hands the file to a group as it appears, and the hiding service or a group the seat user is in to write it; or, for the Switch and DualShock 3 pads, a report on their raw node that CtrlAssist doesn't write. None of these pads was at hand to try it on. Read from the kernel's drivers on 2026-12-17, nothing tried.

**Would bring it in.** Someone with two of such a pad who can't tell them by the buzz, and a pad to test on.
