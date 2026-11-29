# A made pad's node is handed out once udev has finished with it

## Goal

Whatever makes a pad, the daemon's virtual pads and the tests' fake ones alike, hands out its event node only once udev has announced it: rules run, permissions and the seat's access in place. Today a virtual pad made through uinput hands its node out at once, while it is still root's alone, and the tests paper over that with `udevadm settle`, which doesn't wait for what they need. A test fails for it now and then, and outside the tests `identify` on a setup just started can meet the same refusal.

## What was found (2026-11-29)

Found from a test that failed once in about 735 repeats of the device crate's tests on a CI runner: `a_virtual_pad_is_marked_as_our_own_output_and_other_pads_are_not`, refused permission opening the event node of a virtual pad it had just made, after `udevadm settle` had returned. Everything below was read from source, systemd's from v255 to main and the kernel's at v7.0; none of it was reproduced by running.

- **A node is never made ready.** The kernel makes `/dev/input/eventN` as root's, mode 0600, inside the call that makes the pad, and sends its event to udev after. udev changes the node later, in separate steps: mode and owner as its rules run, then the seat's access (`uaccess`, an ACL) as a program it runs after them.
- **`udevadm settle` waits for nothing when it isn't root.** As root it first pings udev's daemon, which answers only after it has taken in every event waiting; as anyone else it only looks for udev's queue file, which the daemon makes once it has read an event. Run just after a pad is made it can find no file, the daemon not having read the event yet, and return. systemd calls settle deprecated and says to listen for udev's events.
- **udev announces a device last.** Its worker runs the rules, sets mode and owner, runs the programs that set the seat's access, writes its database, and only then sends the device to those listening to it (the `udev` group, which the `udev` crate's monitor listens to). One listening from before the pad was made misses nothing, and what it hears is a node that can be opened, or one that never will be.
- **udev's database says a device is initialized before the seat's access is set,** on the systemd releases that write it before the programs run. So asking whether a device is initialized, as `udevadm wait` and `connected()` do, isn't the same promise.
- **A pad made through uhid arrives later still.** The kernel adds it from a work queue after the call that makes it returns, so not even a settle run as root is sure to see it.
- **The virtual DualSense already waits the right way.** `Emulator::create` listens to udev before it makes the pad and returns once the driver has bound it and the pad's event node has been announced, with no time limit. The uinput path is the one that waits for nothing.
- **The settles in the tests do three jobs:** most wait for a node to be opened; one waits for udev's own view of a pad (`phys_of`, before `connected()`); one waits for a pad's removal after a setup is dropped.
- **Two waits in the tests hide a failure.** `FakeBluetoothDualSense::event_node` polls for its node 400 times, 10 ms apart. The tests of a virtual DualSense's raw node skip when it can't be opened, even where fake pads are required, so a pad not ready there would pass unseen.
- **What others do.** libinput's tests listen to udev before they make a uinput device and block for its `add`, with no time limit. SDL watches `/dev/input` for attribute changes only where it has no udev. python-evdev tries the open again on a timer.

## Decisions

- **udev's announcement is what is waited for,** heard by a listener made before the pad is. It is the one signal that comes after everything a node needs and that comes even for a node this user will never be let open, so a refusal stays a refusal at once and never becomes a wait without end.
- **Not a watch on the node.** An attribute change can't tell "not yet" from "never": a pad our own hiding rule keeps from the user, or a session with no seat, would wait forever. It also answers only for permissions, and the first change seen may be the mode, with the seat's access still to come.
- **Not `udevadm wait` or a look in udev's database.** A node's number is handed on to the next pad made, and the database is kept by that number, so a pad made just after another went can read as finished from the old one's entry; and on some releases the entry precedes the seat's access.
- **The wait is in the device crate, not the tests.** `VirtualPad::create` returns a pad udev has finished with, as `VirtualPad::dualsense` does, so the node the daemon publishes for a setup's virtual pad is one a client can open. The tests' fakes use the same code.
- **No udev, no pad.** Where udev's daemon isn't running (no `/run/udev/control`) udev's library listens to nothing and says nothing of it, so a wait there would never end. Making a pad fails there instead, with an error that says udev isn't running, and the tests' check that fake pads can be made asks for udev as well. The hotplug watch is as deaf there today and as silent; it fails the same way, so the daemon says why it sees no pads. That is a state looked at once, not a time limit.
- **Events lost are handled as `udevadm wait` handles them.** If the listener is told it lost events, the pad is looked for in udev's database, and the wait ends if it is processed there, which is to say initialized and no longer marked `ID_PROCESSING`, and goes on if it isn't. Nothing is done for a systemd release that lacks the mark, where the database can say so a moment before the seat's access is set: it takes events lost on such a release to meet it.
- **A pad that goes before it is announced ends the wait with an error.**
- **No new time limit,** and one fewer: the fake Bluetooth DualSense's poll goes.
- **The checks in VMs keep their settle.** They run it as root, where it does wait.

## Steps

1. `ctrlassist-device`: `Announcements`, beside the hotplug watch and sharing how it reads a monitor to its end. It listens to the subsystems asked for, before the pad is made; waits, blocking, for the device at a place in sysfs and gives back its node as udev named it; and can be read without blocking, for a loop that has other things to serve. With it, a function that builds a uinput device and returns it with its announced event node. `hotplug::Monitor::new` fails as it does where udev isn't running. Unit tests of what can be tested without a pad: no udev daemon, and events lost.
2. `sink.rs`: `Uinput::create` builds through it. `VirtualPad::create` and `event_node` say in their docs that the node is one udev has finished with. A test that makes a virtual pad and opens its node at once, many times over in the one test, with no settle between.
3. `dualsense.rs`: `Emulator::create` reads its monitor through `Announcements`, so lost events are handled in one place. A test that a virtual DualSense's raw node can be opened as soon as the pad is returned, to hold the claim that the driver's binding is announced after every node under it.
4. `ctrlassist-test`: `FakePad` and `RumblePad` build through the same function. `FakeBluetoothDualSense` listens before it makes its pad and waits in `new` for its event node, which `event_node()` then returns outright.
5. The tests and the bench: every `udevadm settle` goes. The one after a setup is dropped is deleted if a pad's removal can be read from sysfs at once, and otherwise becomes a wait for the pad's `remove`.
6. The tests of a virtual DualSense's raw node fail, where fake pads are required, when the node can't be opened, as the other tests do for uinput.
7. On CI, for the PR only and reverted before merge: the device crate's tests repeated for some minutes in one run, as was done to find the failure. Passing means no refusal in at least as many repeats as it took to see one.
8. Docs: `docs/testing.md` on how a fake pad is waited for, the architecture's note of what the platform was observed to do, and this plan retired into them.

## State

Steps 1 to 6 are built, each with the whole gate passing here. Step 7 is done and its loop taken out again: the device crate's tests were repeated on a runner in two runs, 114 times and 98, each of those making and opening a hundred virtual pads one after another in the one test that does so, and no pad was refused in any. That is short of the 735 or so repeats it took to see the refusal, the tests taking longer each time than they did, so it is evidence for the change and not the proof the step asked for. What did fail in them, six times in the 212, was a test of the output writer that has no pad in it, `a_writer_that_panics_says_so_and_still_leaves_the_pad_at_rest`: it takes its first level to have been accepted, and the writer, which panics as the test means it to, can have broken off by the time that is looked at. It is fixed apart from this. Step 8's docs are written, in `docs/testing.md` and the architecture; the plan itself is retired when the maintainer says the PR is ready to merge.

Here, on the maintainer's machine, the device crate's tests were run 25 times over after step 5 with no pad refused; the one failure in them was the output writer's test that fails now and then, which another PR fixes.

## Deviations

- **The listener waits for a HID device's binding as well as for a node** (`Announcements::wait_for_hid`), which the plan didn't have. A pad made through uhid has a raw node beside its event node, and udev finishes with the two apart; what it announces after both is the driver's binding of the HID device above them. The wait gives the caller back its turn whenever the kernel has sent the pad something, the driver binding a pad only as its maker answers it. The virtual DualSense and the fake DualSense on Bluetooth both wait by it, so the virtual DualSense reads no announcements itself, as step 3 first had it do, and listens for HID devices alone.
- **The fake DualSense on Bluetooth says where it is by its own `phys`,** `ctrlassist/test/bluetooth/<last>`, where every one of them said `ctrlassist/test/bluetooth`: its binding is told from another's by it.
- **The tests' checks that fake pads can be made ask for udev in step 2,** not step 4, a virtual pad failing without it from then on.
- **The check that fails for a raw node that can't be opened** (`can_open_raw`) came with step 3, whose test needed it; step 6 moved the older tests onto it.
- **Both the settle before a virtual pad is looked up and the one after a setup is dropped were deleted** with nothing in their place: udev's database has a pad by the time it is returned, and a uinput pad leaves sysfs as it is destroyed.
- **After a loss, a HID device's binding is read from the nodes under it, not from the device's own entry in udev's database.** udev keeps no entry for a device with no node and nothing a rule set, so a HID device is never there as initialized; a test of the look, made for coverage, failed on a runner for it, having passed on a machine whose rules do set something on HID devices. A driver having the device, a pad being under it and udev having finished with every node under it are what the binding's announcement is sent after, and are what is looked for.
