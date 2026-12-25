# What the clients could still share

The tray, the settings window and the terminal interface share what they once each wrote: `ctrlassist-runtime` holds what the services link in common, the SDK holds a client's snapshot, a preset's fields and a pad's tag, and the protocol crate holds which pads a start binds, for the daemon too ([the crates](../architecture.md#crates)). One thing was left where it is.

**The window links the device crate,** through the bundle's library, for the host report it reads of itself: `ctrlassist-runtime`'s `host` feature brings it. The tray and the terminal interface link no daemon, device crate, hiding client, PipeWire or Opus.

**Why deferred.** It is in nobody's way: the window uses what it links of the device crate, to read its own host report.

**Would bring it in.** A [Flatpak](../../packaging/README.md#flatpak) of the window alone, or any build of the window that shouldn't carry the kernel side: the reader's use of the device crate would be looked at then.
