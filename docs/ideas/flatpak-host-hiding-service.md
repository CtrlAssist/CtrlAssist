# The Flatpak beside a hiding service on the host

A Flatpak can't install the hiding service. Its manifest shares `/run/ctrlassist`, where a service the host has some other way listens, so the Flatpak's daemon hides pads through it as a package's does. Tried on 2026-12-20 on the development machine, with the service run from the build tree and its directory shared by an override: the daemon found the service as its socket was made, was admitted, and a profile's two DualSense pads were hidden. The service's installed path, which the manifest names, hasn't been tried from a bundle.

What is left:

- **A way to put the service on a host that can't take a package.** On Bazzite, layering the rpm is the whole of CtrlAssist and leaves the Flatpak no reason; on SteamOS, units and rules under `/etc` with the binary under `/var` or the home directory, as other tools for the Deck do, which nobody here has tried and which may not outlast an update.
- **A service installed after the daemon started.** The mount is made as an instance starts, so where the directory wasn't there then, the service is found only by a daemon started after.

**Why deferred.** There is no such install to find on the systems the Flatpak is for.

**Would bring it in.** A way of installing the hiding service alone on SteamOS, with someone to try it.
