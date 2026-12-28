# The web interface's page as a Nix derivation of its own

The Nix package builds [the web interface's](../architecture.md#the-web-interface) page inside its own build: a second run of cargo for a browser's target, after the binaries'.

The idea is a derivation for the page alone, which the package takes as an input and installs.

**Why deferred.** By the maintainer on 2026-12-28. A Nix build keeps nothing from the one before, so the page is spared a rebuild only if its derivation's source is narrowed to the crates it is built from: the protocol, the SDK, the bridge, the window's two and its own. That list has to be kept by hand, and one crate missed gives a page that is stale without saying so. The other packages gain nothing by it: for a deb, an rpm and an Arch package the page is a step before the files are gathered, which `just web-page` is already.

**What it would save.** The page's build, some minutes of it Slint's, each time something changes that the page isn't built from: the daemon, the device crate, the hiding service, the tray.

**Would bring it in.** The package's build grown long enough that the page's part is felt, as in CI's `package` job; or a second consumer of the page, such as a package of it alone.
