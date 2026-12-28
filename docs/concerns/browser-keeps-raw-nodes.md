# A browser keeps the raw nodes of pads that are gone, and the machine has 64

The kernel has 64 raw HID nodes for the whole machine (`HIDRAW_MAX_DEVICES`), and a node's place is free again only once the last program that opened it has closed it, however long ago its device left. A device made when none is free gets no raw node, and no error says so. A virtual DualSense and a virtual Steam Controller are each read by games through their raw node, and a Steam Controller pad is read by the daemon through its own.

Chrome opens the raw nodes of pads it knows, and was seen to keep them open after the pads were gone.

**What was seen,** on 2026-11-28, Linux 7.3.4:

- **On the maintainer's desktop,** Chrome 157, open through a day of test runs, held 43 raw nodes whose pads were gone. With the machine's own 18 that left two places. A fake Steam Controller was then made without a raw node, nine of its tests failed, and one waited eight hours on a read. Closing Chrome freed all 43 at once.
- **In a trial,** Chrome 158, headless, with a profile of its own and one page that asks for the pads five times a second (`navigator.getGamepads()`), while the tests that make pads ran: it was left holding 12 nodes of pads that were gone after one run, 26 after two, 38 after three.
- **Which pads.** Sampled as the tests ran, Chrome opened fake DualSense pads on a cable and over Bluetooth, fake Steam Controllers on a cable and behind a Puck, and the daemon's own virtual Steam Controller, and kept most of each after they were gone: 11 of the 14 the sampling caught in one run. A virtual DualSense has the name and numbers of the fake one, so the two weren't told apart.
- **Tests fail before the places run out.** With that Chrome polling, between two and seven Steam Controller tests failed in each run. That is as [testing.md](../testing.md) says of any program that opens a fake Steam Controller's raw node: the driver takes the pad's input devices away while it is open.

**Seen again,** on 2026-12-20, Linux 7.3.9, on the maintainer's desktop:

- **Chrome 159** (159.0.8154.107), open since the machine started that day through test runs and a Moonshine stream played to a browser, held 55 raw nodes whose pads were gone. With the machine's own 15 that left none: from then a fake DualSense was made with no raw node, the kernel's line for it naming none (`playstation …: : USB HID …` where a node's name, `hidrawN:`, stands), and 57 of the tests failed, each on a pad its driver had bound having no raw node. A run of all the tests earlier that evening had passed.
- **Event nodes too.** The same process held 239 event nodes whose pads were gone (`/dev/input/eventN (deleted)`), beside one live event node and one joystick node. The input subsystem's places are far more than 64, so nothing failed for it; why Chrome keeps them wasn't read.
- No other program of the maintainer's held a raw node of a pad that was gone; the system's own programs, which only root could look in, weren't looked at.

**Seen a third time, and made on purpose,** on 2026-12-28, Linux 7.3.9, on the maintainer's desktop:

- **Chrome 159** (159.0.8154.107) held 51 raw nodes whose pads were gone after a day of test runs, and 59 of the tests failed, each on a pad with no raw node. Closed, it freed them, and all 1405 passed.
- **A script that does only this.** 300 uhid devices with a gamepad's descriptor and a made-up vendor and product, `1234:5678`, each made as the last was destroyed and kept for 50 ms: in a new Chrome 159 no page of which had asked for pads, Chrome opened none and kept none, and every device was given `hidraw17`. After `navigator.getGamepads()` in one page's console, the same run left Chrome's browser process holding 24, the devices' numbers climbing from `hidraw17` to `hidraw41`. `1234:5678` is on no list of Chrome's, so a node is opened whatever pad it is.
- **Firefox,** after `navigator.getGamepads()` in its console, held none after the same run, and every device was given `hidraw17`.

**What wasn't.**

- **One pad at a time.** A fake DualSense, a fake Steam Controller, a virtual Steam Controller and a uinput pad, each made alone by the fixture and held for up to seven seconds, six times each: Chrome opened none of their raw nodes and kept none. What differs between that and a test run, in which Chrome opened dozens, isn't known: how many pads there are at once, how quickly they come and go, or something a test does to its pad.
- **One setup at a time.** A daemon with two uinput fakes behind a virtual DualSense, the setup started and stopped twenty times under the same Chrome and page: the virtual pad's raw node was there each time, and Chrome opened it not once and kept nothing. The same again with the machine's two real pads unplugged, and then with a virtual Steam Controller: nothing opened, nothing kept.
- **The tests one at a time.** With the real pads unplugged, the DualSense's tests and then the Steam Controller's, each run with one test at a time, left Chrome holding nothing. The same tests run together, as they are by default, left it holding eight.

**Why,** read in Chromium's source (`device/gamepad/gamepad_platform_data_fetcher_linux.cc`, as of 2026-11-28) and then seen:

- Chrome treats a raw node's removal as it treats its arrival: `OnDeviceRemoved` calls the same `RefreshDevice` as `OnDeviceAdded`, which for a raw node opens it by its path.
- Before opening, it asks whether the pad is one it reads this way, a DualShock 4, some Xbox pads and a few others, by the `HID_ID` of the node's parent. A DualSense and a Steam Controller aren't among them, which is why a pad alone was never opened. Where the parent can't be read, as of a node already removed, the question is skipped and the node is opened.
- So a removed pad's node is opened by its path, which is there only if another pad has been given the same number meanwhile. Chrome then holds the new pad's node under the old pad's name, which nothing later matches, and never closes it.
- **Seen:** fake DualSense pads made one after another with three seconds between, five times, and Chrome opened none. Each made as the last was removed, eight times, with never more than one at a time: Chrome opened the reused node and kept it after that pad was gone too, once in the eight.
- Reported on 2026-12-28 as [Chromium issue 601128241](https://issues.chromium.org/issues/601128241), none having been found in its tracker before. The list of pads it asks about came in a change of December 2025; before it every raw node was opened as it arrived.

**What isn't known.**

- **How often a quick swap is caught.** Once in eight by hand; the tests, with dozens of pads in seconds, lose about a dozen places a run.
- **A person's own use over days,** with a browser's own windows and tabs, not a headless one with one page.
- **Whether it stops with the page that asked.** A page must have asked for pads in the browser's life, the script showed; whether closing that page, and not the browser, ends it wasn't tried, nor which of the maintainer's own tabs had asked.
- **Other browsers** built on Chromium, which likely do the same, and other programs that read pads through raw nodes. Firefox doesn't.
- **Why event nodes are kept,** and whether the same open on removal does it. Chrome reads pads through their event nodes too, for rumble; that path wasn't read.

**Risk.** Low for a person playing. A place is lost only when a pad's raw node goes and another takes its number before Chrome has heard of the first, with a page open that asks for pads. A setup stopped and started again at once, fifteen times for each kind of virtual pad, lost none; started and stopped with a pause, twenty times, none. It isn't none: two setups changing together, or a pad that drops and returns as a setup starts, could be caught, each time one place until the browser is closed, and with none left the next virtual DualSense or Steam Controller has no raw node, which a game reading it that way sees as no pad, and a real pad plugged in has none either. High for whoever runs the tests on a desktop with a browser open on such a page: they fail, and for no reason a failure names.

**Mitigation.** Closing the browser frees every place it held, and [testing.md](../testing.md) names a browser among what to close before a run. A test that reads a virtual Steam Controller's raw node now fails within its own twenty seconds where it waited without end.

**What could be done,** none of it decided:

- A fake pad made without the raw node its test needs could say how many of the 64 places are taken, and by which programs where that can be read.
- The daemon could say the same where a virtual pad it makes has no raw node, if it doesn't already notice: unchecked.
- It is Chromium's to fix: a removal shouldn't open anything, and a pad whose parent can't be read shouldn't pass for one on the list. It is [reported](https://issues.chromium.org/issues/601128241), with the script of 2026-12-28 to show it.

**Closes when** Chromium no longer opens a raw node on its removal, in a release the distributions carry; or, short of that, when a fake pad made without the raw node its test needs says why.
