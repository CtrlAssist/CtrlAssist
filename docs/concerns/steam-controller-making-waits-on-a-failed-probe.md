# A virtual Steam Controller's making waits without end if the driver's probe fails

A virtual Steam Controller is returned once udev has announced both HID devices the kernel's driver makes of it as bound. While it waits, the kernel may tell it to stop. A stop after either is bound ends the making with an error. A stop before either is bound is passed over: it can be another driver, the generic one, letting the pad go before `hid-steam` takes it, and failing there would fail a making that was about to succeed.

What that leaves: if `hid-steam`'s own probe fails after it has started the pad, the kernel stops the pad and nothing binds after. No binding is ever announced, the stop was passed over, and the making waits with no end. It runs off the reactor, so the daemon goes on; the setup that asked stays starting.

Whether the generic driver ever does take and let go of the pad first isn't known. It was reasoned from how the kernel hands a HID device from one driver to another, not seen: on the kernels tried, with the driver loaded before the pad is made, no stop came before a binding.

**Risk.** Low. The probe has not been seen to fail for the virtual pad, which answers what the driver asks as a pad on a cable does. A kernel whose driver asks something new could.

**Mitigation.** None in the code. udev not running and announcements lost, the two ways the wait was once without end in ordinary use, both fail the making with why.

**Closes when.** A stop before any binding is traced to its cause on a kernel where it happens, or shown never to happen once the driver is loaded: then any stop can end the making, as it does a virtual DualSense's.
