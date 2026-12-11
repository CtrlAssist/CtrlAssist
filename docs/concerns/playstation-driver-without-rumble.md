# A kernel whose PlayStation driver has no rumble leaves a virtual DualSense's event node without it, and nothing says so

The kernel's PlayStation driver (`hid-playstation`) gives a DualSense's gamepad its rumble only when the kernel is built with `CONFIG_PLAYSTATION_FF`. It sets the rumble before it registers the gamepad (`ps_gamepad_create`, v7.0 and later), so a driver built without it gives no DualSense rumble, real or virtual, and no wait brings it later. A virtual DualSense's event node then has no force feedback at all: a game that asks it for rumble finds none, and one that uploads an effect anyway is refused with `ENOSYS`.

**Known to be built that way,** read from Ubuntu 26.04's packages on archive.ubuntu.com on 2026-12-10:

- **Ubuntu's kernel for AWS,** `linux-modules-7.0.0-1021-aws`: its configuration has `# CONFIG_PLAYSTATION_FF is not set`, and its `hid-playstation.ko` doesn't depend on `ff-memless`, which a driver with rumble needs.
- **Built with it:** the same release's `generic`, `azure`, `gcp`, `gke`, `oracle`, `ibm`, `vmware`, `nvidia`, `oem` and `realtime` kernels, read from their configurations (`CONFIG_PLAYSTATION_FF=y`). Other distributions' kernels weren't looked at.
- **Seen where the tests run for a pull request:** GitHub's `ubuntu-26.04` runners hosted on AWS boot such a kernel. Of the CI jobs that ran `a_virtual_dualsense_is_a_dualsense_to_the_kernel_s_driver` from 2026-11-27 to 2026-12-10, all 12 on AWS were refused the upload and all 99 on Azure passed, on the same image releases. The node was the pad's own gamepad, with `ev b` and no force feedback bits in sysfs, and the kernel's log had the driver register the pad as it always does.

**What a person sees** on such a kernel:

- A game that rumbles a pad through its event node, as SDL does where it reads the pad that way, gets no rumble from the virtual DualSense, and nothing tells the player why. A game may treat the pad as one that can't rumble from the start.
- A game that writes the pad's output reports to its raw node, as SDL's HIDAPI driver and Steam do, isn't affected: those reports reach CtrlAssist whatever the driver was built with. On the same AWS runners, both tests that send a virtual DualSense rumble and lights through its raw node passed in all 12 jobs.
- CtrlAssist says nothing: the daemon, the window and the tray make the virtual DualSense as on any kernel.
- A real DualSense on the same kernel has no rumble on its event node either, so the daemon, which learns whether a pad rumbles from its event node, publishes it as unable to. Whether a setup still rumbles it through its raw node there wasn't tried.

**Risk.** Low for a person playing: the one kernel found is built for cloud machines, which few people play on, and the games that read a DualSense through its raw node are unaffected. It is a rumble that silently never comes, which reads to a player as CtrlAssist's fault.

**Mitigation.** The device crate's test of a virtual DualSense leaves its rumble out where the running kernel says its driver was built without it (its configuration in `/boot`, or the loaded driver's not using `ff_memless`), and says so; where nothing says, it tries the rumble and fails as before. Nothing in the product.

**What could be done,** none of it decided:

- The daemon could read how the kernel's driver was built, as the test does, and say so where a DualSense identity is chosen: in the window beside the identity, in `ctrlassist status`, or once in the log as a setup with one starts.
- It could read the virtual DualSense's own gamepad once it is made, which has force feedback or none for good, and say the same from that, with no reading of the kernel's configuration.
- It could steer away from the identity on such a kernel, offering the Xbox one, whose rumble is CtrlAssist's own through uinput, where a profile asks for rumble.
- The documentation could name the kernel option among what a virtual DualSense needs, beside the driver itself.

**Closes when** CtrlAssist says, where a person would look, that a virtual DualSense on this kernel can't be rumbled through its event node; or when no kernel a person is likely to play on is known to be built without the option.
