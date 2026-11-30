# A virtual DualSense's node now and then takes no rumble

Seen only where the tests run for a pull request, a few times in some hundreds of runs: a game's upload of a rumble effect to a virtual DualSense's event node is refused with `ENOSYS`, which the kernel answers for a node that takes no force feedback. The test is `a_virtual_dualsense_is_a_dualsense_to_the_kernel_s_driver`. What the failure said of the node, the one time it said anything: the pad's own name with nothing after it, the pad's address, a parent the PlayStation driver has, and no force feedback at all, neither as opened nor in sysfs. The kernel's log had the driver register the pad as it always does, its four input devices among that.

The driver's source (v7.0) gives the pad's own input device its rumble before it registers it, and gives each of the others a name with a word after it, so none it makes should have that name and no rumble. Which input device the node was isn't known: the message didn't say where in sysfs it was or what was beside it, and says so now. Making a pad only once udev has announced it ([a made pad's node](../architecture.md#a-made-pads-node)) didn't end it.

Perhaps the same thing, seen once in a test of a whole setup: a game's lights and rumble sent to a virtual DualSense, the rumble never reaching the pad behind it.

**Risk.** Unknown, and low as far as is seen. It was never seen on a person's machine, nor in some 750 repeats of the device crate's tests on a runner made to look for it. If it happens outside the tests, a game that starts just as a setup does finds a pad that can't rumble, and most games don't ask again.

**Mitigation.** None in the code. The test's message says what the node was, where it was and what was beside it, for the next time.

**Closes when.** A failure's message says which input device the node was, and what made it one with no rumble is found and ended, or found to be the runner's own.
