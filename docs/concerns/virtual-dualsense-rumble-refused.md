# A virtual DualSense's rumble went missing in ways the runner's kernel doesn't explain

Where the tests run for a pull request, a game's upload of a rumble effect to a virtual DualSense's event node was refused with `ENOSYS` in some jobs, in `a_virtual_dualsense_is_a_dualsense_to_the_kernel_s_driver`. That was the runner's kernel: GitHub's runners hosted on AWS boot Ubuntu's kernel for AWS, whose PlayStation driver is built without rumble. Every job there was refused, and every job on Azure passed ([concern](playstation-driver-without-rumble.md)). The test now leaves its rumble out on such a kernel and says so.

What that doesn't explain:

- **Once perhaps on a developer's machine,** the same refusal of the upload, from the same test. Nothing of what the node was was kept.
- **A test of a whole setup, twice:** a game's lights and rumble sent to a virtual DualSense, the rumble never reaching the pad behind it. The second time was on 2026-12-07, on a developer's machine, with every test of the workspace running at once: `a_game_s_lights_reach_a_dualsense_behind_a_virtual_one` failed with "the real pad never got the rumble", and passed six times run alone straight after. That test sends the rumble through the virtual pad's raw node, which a driver built without rumble doesn't stop, and it passed in all 12 jobs on AWS, so the runner's kernel isn't its cause.

**Risk.** Unknown, and low as far as is seen. It was never seen on a person's machine outside the tests, nor in some 750 repeats of the device crate's tests on a runner made to look for it. If it happens outside the tests, a game that starts just as a setup does finds a pad that can't rumble, and most games don't ask again.

**Mitigation.** None in the code. The upload test's message says what the node was, where it was, what was beside it and how the kernel's driver was built, for the next time.

**Closes when.** Either is seen again with what it was kept, and what caused it is found and ended.
