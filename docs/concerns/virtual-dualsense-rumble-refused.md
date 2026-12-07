# A virtual DualSense's node now and then takes no rumble

Seen where the tests run for a pull request, a few times in some hundreds of runs, and once perhaps on a developer's machine: a game's upload of a rumble effect to a virtual DualSense's event node is refused with `ENOSYS`, which the kernel answers for a node that takes no force feedback. The test is `a_virtual_dualsense_is_a_dualsense_to_the_kernel_s_driver`. What the failure said of the node, the one time it said anything: the pad's own name with nothing after it, the pad's address, a parent the PlayStation driver has, and no force feedback at all, neither as opened nor in sysfs. The kernel's log had the driver register the pad as it always does, its four input devices among that.

The driver's source (v7.0) gives the pad's own input device its rumble before it registers it, and gives each of the others a name with a word after it, so none it makes should have that name and no rumble. Which input device the node was isn't known: the message didn't say where in sysfs it was or what was beside it, and says so now. Making a pad only once udev has announced it ([a made pad's node](../architecture.md#a-made-pads-node)) didn't end it.

Perhaps the same thing, seen once in a test of a whole setup: a game's lights and rumble sent to a virtual DualSense, the rumble never reaching the pad behind it. It was seen a second time on 2026-12-07, on a developer's machine and not where pull requests are tested, with every test of the workspace running at once: `a_game_s_lights_reach_a_dualsense_behind_a_virtual_one` failed with "the real pad never got the rumble", and passed six times run alone straight after.

**Risk.** Unknown, and low as far as is seen. It was never seen on a person's machine outside the tests, where it was seen the once above, nor in some 750 repeats of the device crate's tests on a runner made to look for it. If it happens outside the tests, a game that starts just as a setup does finds a pad that can't rumble, and most games don't ask again.

**Mitigation.** None in the code. The test's message says what the node was, where it was and what was beside it, for the next time.

**Closes when.** A failure's message says which input device the node was, and what made it one with no rumble is found and ended, or found to be the runner's own.
