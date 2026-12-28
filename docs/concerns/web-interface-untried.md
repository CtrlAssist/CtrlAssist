# What of the web interface is untried

[The web interface](../architecture.md#the-web-interface) was seen working in Chrome, and by the maintainer in Steam's overlay, where it loads and a pad steers it. This is what nobody has seen.

**How much it matters.** It is experimental, ships turned off, and nothing else depends on it. Each of these would be a rough edge for whoever turns it on, not a risk to a setup: the page asks the daemon what the window asks.

- **A profile started or stopped through the page.** A switch and a field were changed through it, on a daemon started for the purpose, and a reload answered; a start and a stop go by the same request and the same lanes as the window's, and were left alone on the maintainer's own daemon.
- **Whether Steam's overlay keeps the page's preferences,** couch mode among them, from one run of Steam to the next. They are in the browser's storage for the page's address.
- **A link opened in a new tab,** as the About pane's are, in the overlay or anywhere.
- **The packaged page in a browser.** The virtual machine check and the packages' container checks run the service and fetch the page; no browser runs there. The same page built by `just web-page` is what was seen.
- **aarch64:** neither the packages' build of the page nor the pinned binaryen for it has run.
- **An icon theme with no scalable icons.** The page loads an SVG and nothing else, so a theme of PNG files alone leaves its icons bare, as a theme without the name does.
- **A page smaller than the window's least size,** as in a small overlay: it scrolls, where a narrower layout would be the window's to gain.
- **Whether building for size costs anything felt** while a pad's live card redraws. Nothing was seen, and nothing was timed.
- **The module names the paths it was built from,** in what a panic would say: a home directory, for one built by hand. A package's build has none to name.

**What would close each:** seeing it. The first two want a session in the overlay with a setup running; the rest a browser, a machine or a theme of the kind named.
