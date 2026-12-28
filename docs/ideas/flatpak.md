# What the Flatpak leaves out

The [Flatpak](../../packaging/README.md#flatpak) is an experimental bundle on GitHub's releases, for x86_64, built and tried as far as [its concern](../concerns/flatpak-untried.md) says. What it was built without, each for a later change if anyone wants it:

- **Run in CI,** and not only built: [`flatpak-run-in-ci.md`](flatpak-run-in-ci.md).
- **A restart, and a start where there is no desktop:** [`flatpak-start-at-login.md`](flatpak-start-at-login.md).
- **A hiding service put on a host that can't take a package:** [`flatpak-host-hiding-service.md`](flatpak-host-hiding-service.md). One the host already has is used.
- **The hiding service's directory shared read-only,** `/run/ctrlassist:ro`, which is what Flatseal would then show. A socket on a read-only mount should still take a connection; nobody has tried it from a bundle. The maintainer's pick for after the change that shared it.
- **The DualSense identity offered only where it can be made.** The daemon tells the window an identity can be made wherever its device node opens. A virtual DualSense also needs the kernel's PlayStation driver loaded, which a package's `modules-load.d` file sees to and a Flatpak's host may not have, so the window can offer one that the start then refuses, with the reason. Offering it only where the driver is loaded would be a rule for every channel, not a branch for the sandbox.
- **[The web interface](../architecture.md#the-web-interface).** The bundle carries neither its page nor its unit, by the maintainer's choice on 2026-12-28: there `ctrlassist service web` says that no page is installed. It would take the page built offline in the Sdk, with `wasm-bindgen` and binaryen as sources of the manifest; its port let out of the sandbox, which sharing the network already does; and the tray started at login through the Background portal, which is where the page's missing switch for that would come back, the service asking the portal in the page's place.
- **An arm64 bundle.** The release builds x86_64 alone, which is what a Steam Deck is. A second leg on the arm64 runner is the same job again.
- **A release list in the metainfo,** which a software center shows: [`appstream-metainfo-and-icon.md`](appstream-metainfo-and-icon.md).

**Why deferred.** The bundle is for machines nobody here has: each of these is worth its cost once someone on a Steam Deck or Bazzite uses it and says what is missing first.

**Would bring it in.** That report.

## Not Flathub

The bundle is published on GitHub's releases only, and its manifest can't go further: it was written with an AI tool, and Flathub's requirements keep AI-generated or AI-assisted content out of a manifest, disclosed or not. That is the maintainer's decision of 2026-12-09, taken to have a bundle to try, with this as its known cost. Nothing in the repository prepares a submission, and no linter for one is run.

Recorded so that nobody reads the manifest as a start on one: what Flathub would ask is a manifest written by hand and kept beside this one at each release, by a person who also writes the submission; an icon of CtrlAssist's own and a metainfo with a release list; and a review against clauses this app sits close to, since it relies on a udev rule the host must already have, is a utility for the host's devices, and asks for all devices and the network. 0.4.0's Flatpak was offered there and closed unmerged in 2026-01, as a tray with no window.
