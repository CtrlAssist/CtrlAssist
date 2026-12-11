# That a made pad's node can be opened at once was tried less than it took to see it fail

A test was refused a virtual pad's node it had just made once in about 735 repeats of the device crate's tests on a CI runner, which is what led to a pad being handed out only once udev has announced it ([a made pad's node](../architecture.md#a-made-pads-node)). The cause was read from systemd's source and the kernel's, never reproduced by running. With the change, the tests were repeated on a runner 212 times, each making and opening a hundred virtual pads one after another, and no pad was refused; the repeats took longer each than they had, so the count stopped short of the 735.

**Risk.** Low. The change waits for the one signal udev sends after everything a node needs, and what was read says the refusal can't come after it. If that reading is wrong somewhere, a test fails now and then as before, and `identify` on a setup just started can be refused a node.

**Mitigation.** Tests that make pads and open their nodes at once, a virtual pad's, a virtual DualSense's raw node and a virtual Steam Controller's among them, run in every pull request, so each run adds to the count.

**Closes when.** No such refusal has been seen in CI for long enough to be sure, some months of pull requests, or one is seen and explained.
