# Writing the user guide

The user guide is this mdBook, published on [Read the Docs](https://ctrlassist.readthedocs.io/). Everything else under `docs/` is for developers. `just docs-serve` previews it live, and `just docs-links` checks its links and anchors. After TisVlay's.

## Who it is for, and why it is shaped this way

The rules below were each learned by getting it wrong first. The reasons are here so a rule isn't dropped by someone who doesn't know what it prevents.

- **It is for someone who has never seen the project,** and may be new to Linux. Everything else under `docs/` is for people changing the code. Keeping the guide apart, under `docs/book/`, and published where a search finds it, lets each be written for its reader, and keeps the README short.
- **It leads with the app.** A reader who wants something done looks for a window to do it in. So the guide walks through the window and the tray first, by the labels they show, and puts the command line and the files under Advanced. A terminal on the main path loses the reader the guide most needs to keep.
- **What can be generated is.** A flag, a default or a release number copied by hand into prose is wrong within a few merges and nobody notices. Each is written from the code behind a gate that fails CI when it is stale.
- **One home per fact,** because the guide grows by accretion: each fact is added where it is first needed and then restated wherever a reader might look. In time one change in behavior needs edits on several pages, some are missed, and the pages disagree.
- **What drifts is left out,** for the same reason: a count beside the list it counts, another project's menu path, a list of models tried. Each is true the day it is written and unowned after.
- **Links and anchors are checked** in CI, since moving a fact to its one home is done by linking to it, and a guide of links is only as good as its links.

## Rules

- **Written for someone who has never seen the project.** It says "controller" where the code and the developer docs say "pad".
- **One canonical home per fact.** Elsewhere, keep only the consequence the reader needs at that point, in a clause, plus a link.
- **The CLI reference and the release version are generated,** into `src/generated/` behind a drift gate (`just docs-gen-check`). Don't hand-copy a flag into the prose.
- **Describe tasks with the labels the tray and the window show,** taken from `crates/ctrlassist-tray/src/menu.rs` and `crates/ctrlassist-gui/ui/`, and keep implementation vocabulary (sockets, keys, rpcs) off the main path. When a label changes, grep the book and `.github/` for the old one.
- **Command-line equivalents live in one of two places:** the "Which command does what the tray does" table on the Command Line page, or a collapsed "From a terminal" `<details>` aside where a terminal really is the fix.
- **Screenshots are made, not taken.** `just docs-screenshots` draws the real window off screen, filled from made-up state, and writes `docs/screenshots/`, which is in Git LFS. When the window changes, run it, look at each picture, and commit them. A new picture is an entry in the tool's list (`crates/ctrlassist-gui-app/src/bin/screenshots.rs`), and a page links it as `../docs/screenshots/<name>.png`, through the links under `src/docs/`. Every picture comes from the one made-up state, so they agree with each other, and nothing in it is anyone's real controller, address or name. The tray's icon, tip and menu are drawn by the desktop, so their two pictures are made by `just docs-tray-shots`, from a Plasma session in a virtual machine (`packaging/nix/shots-tray.nix`) with fake pads and profiles of its own.
- **Leave out what drifts:** counts beside the list they count, third-party menu paths, tested-model lists, and references to retired features.
- **What is experimental stays in `src/experimental/`,** a page each, with everything about it: the rest of the guide is written for what is supported, and neither mentions it nor links there.
- **What has been tried is said on one page,** Requirements, and nowhere else. Only NixOS with KDE Plasma has been used for real, and the guide doesn't promise more; but a remark on a page that something hasn't been tried is true the day it is written and nobody comes back for it. Every other page says what CtrlAssist does, and links there where a reader should know. The Flatpak's and the AppImage's pages, being experimental, keep their own.

## Canonical homes

| Fact | Page |
|---|---|
| The window's pages, driving it by keys or a gamepad, couch mode | GUI & Tray |
| The tray's menu, its notifications and their switches | GUI & Tray |
| A controller's battery: where it shows, its colors, and what a virtual controller says of its own | GUI & Tray, the Pads page; the FAQ answers whether a virtual controller has one |
| What each choice of a profile means: modes, inputs, identities, rumble, gyro, visibility, managed, the default profile, changing a running one | Profiles |
| The Steam Controller: what carries over and what is dropped, when it is hidden and when only grabbed, Steam beside it, lizard mode, identifying and naming it, its back buttons' places | Steam Controller |
| What a profile's audio choices do, the sound device it makes, headphones, haptics | Audio |
| A profile file's keys, naming a controller, the full form, the commands that keep and update profiles, hand edits and `reload` | Configuration Files |
| The worked examples | Recipes |
| What each command does from a terminal | Command Line |
| What the packages and the NixOS module install, and removing them | Installation |
| The pieces, hiding, latency, layouts, and where things are kept | How It Works |
| What it runs on, everything that has and hasn't been tried (systems, desktops, controllers, the recipes, audio), and compatibility between releases | Requirements |
| What runs with privilege, and checking a release (signatures, checksums, SBOMs) | Security & Supply Chain |
| Who it is for, why it was made, and the consoles' own features | FAQ |
| Everything about the Flatpak: where it comes from, what it is allowed, what it needs of the system and what it lacks, the command's longer form, what differs when something is wrong, what has been tried with it | Flatpak, under Experimental |
| Everything about the AppImage: opening it, starting at login, `system install` and `system remove`, a newer release, what it lacks, what differs when something is wrong, what has been tried with it | AppImage, under Experimental |

## Tooling

- **Why mdBook:** it's a single Rust binary in nixpkgs, with no Python toolchain to add. Reconsider it if the guide ever needs versioned or translated docs.
- **A new preprocessor** has to be installed in three places: `flake.nix`, the `docs` job in `.github/workflows/ci.yml`, and `.config/.readthedocs.yaml`. Keep their versions in step.
- **The screenshots are this machine's:** the tool draws with Slint's software renderer and takes the fonts and the icon theme it finds, so two machines don't make the same bytes, and nothing in CI makes or compares them. `just docs-links` fails on a page that links one that isn't there. The accent colors are those Plasma reports under Breeze Dark, in the order of TisVlay's screenshots.
- **The release version partial** comes from the workspace `Cargo.toml`: `just release-bump` regenerates it with the bump, and `just docs-gen-check` fails if it's stale. It assumes `main`'s version equals the latest release, which is untrue from a release PR's merge until that release is published.
