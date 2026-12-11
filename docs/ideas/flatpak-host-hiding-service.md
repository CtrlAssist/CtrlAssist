# The Flatpak beside a hiding service on the host

A Flatpak can't install the hiding service, so its daemon grabs pads and uses Steam's blacklist. A hiding service installed on the host some other way would serve it as it serves a package's daemon, if the sandbox were shown the service's socket: `--filesystem=/run/ctrlassist` in the manifest. The daemon already looks for the service each time a setup starts. The mount is made as an instance starts, so a service installed later would be found only by a daemon started after.

What would put the service on a host that can't take a package: on Bazzite, layering the rpm, which is the whole of CtrlAssist and leaves the Flatpak no reason; on SteamOS, units and rules under `/etc` with the binary under `/var` or the home directory, as other tools for the Deck do, which nobody here has tried and which may not outlast an update.

**Why deferred.** There is no such install to find: the permission would name a path nothing makes. And how the service decides that its caller is the person at the seat was never looked at for a caller inside a sandbox.

**Would bring it in.** A way of installing the hiding service alone on SteamOS, with someone to try it.
