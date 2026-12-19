# Docs sweep

Bring the docs back in line with the code. Four read-only agent sweeps (2026-12-19) checked the user guide, the architecture, the other developer docs, and the plans, concerns and ideas against the code. They found stale claims, facts repeated across pages, items that have shipped, and plan States that lag what merged. Every relative link and anchor in all four slices resolves, every `just` recipe and prek hook the docs name exists, and both tracker indexes match their files, so nothing below is a broken link.

Each item names the file and the fix. Items quote the stale text's subject, since line numbers drift. Verify each item against the code before changing it: the sweeps read the code, but didn't run it. An item marked *(check)* is one its agent called likely, not certain.

The largest single cause is the Steam Controller: the hiding service hiding one on its cable (`6bbd7bab88`), its raw node handed out beside a PlayStation pad's, `hid-steam` loaded at boot, and the virtual Steam Controller (`426dbba`) each landed without every doc that describes the area following. Those items are marked **SC** so they can be read together.

## Decisions

| Topic | Decision |
|---|---|
| Process | This plan is the checklist. Commit it, the maintainer reviews it, the fixes go one commit per area, then one agent review at the end. Merge commit. |
| Shipped or moot items | Delete them (git history is the archive), after moving any lasting rationale to its durable doc. Rewrite items whose gap still exists, in today's terms. |
| Duplicates | One home per fact; other copies become a clause and a link. |
| Gaps in the code | Filed as concerns, not fixed here, so every commit is docs-only (area 8). |
| Unchecked items | What an agent couldn't check from the code is listed under Not checked, and is left alone unless the maintainer says otherwise. |

## Questions for the maintainer

Each changes what an area does. The answer proposed is the one the plan assumes until told otherwise.

1. **The hiding mechanism from a terminal.** The guide says `ctrlassist status` and `ctrlassist setups` show the hiding mechanism and real-time state; neither prints them, in text or JSON. Proposed: the guide says the tray shows them, and the missing output is filed as an idea. The other answer is a line in `status`, which is a feature and not this sweep's.
2. **Which plans retire here.** face-buttons, review and tui are finished, and what holds each open has a durable home (owed hardware rows in `hardware-checks-owed.md`, the maintainer's vetoes in `rewrite-decisions-unreviewed.md`). Proposed: retire all three here (area 7). steam-controller and gui are also built, but their decisions have no durable home yet. Proposed: the Steam Controller's identity gets its architecture section here, since the architecture is stale on it anyway (area 2), and the plan stays until the sitting with a real pad; the settings window's architecture section is its own piece of work, filed as an idea, and the GUI plan stays.
3. **The `spike/pad-audio` branch.** pad-audio.md says to delete it once the Bluetooth steps are built, which they are (#126). The kernel-rumble concern points at that branch for the programs behind its tables, and its patch isn't sent. Proposed: the plan says the branch is kept until the patch is sent.
4. **How far to trim `.claude/CLAUDE.md`.** It restates what other docs own: each crate's contents (against the architecture's Crates table, which it says it defers to, and the two have drifted), the test skip conditions, what a draft runs, the Flatpak's build, the translations' check, the release flow, the dev daemon's files. Proposed: the Crates table is brought up to date and CLAUDE.md's tree keeps its paths with a shorter line each; the four CI and tests bullets, the Translations section and the release bullet each shrink to what a session must not get wrong, plus the link. Say if any of those should stay whole.
5. **`.claude/slint.md` is hard-wrapped,** and says why at its top (so it can be diffed against TisVlay's). Proposed: CLAUDE.md's wrapping rule names the exception.
6. **Audio for a pad that isn't a DualSense.** The guide's Audio page says audio works with a DualSense and other pads take part "in everything else"; the window's help for Speaker says "and any other pad with a sound card of its own", and the daemon goes by the USB device, not the model. Which is right for the guide: say it, or keep the guide to what has been tried?
7. **Two stale comments in code** (`Identity::DualSense`'s doc comment says the identity is "made from one that has been connected"; `ctrlassist-hider.service`'s comment leaves out the Steam Controller's raw node), and `crates/ctrlassist-core/README.md`'s module list lacks `ids`, which is a doctest. None is docs-only to the gates. Proposed: one commit for the three at the end, with every gate run. The other answer is one concern for them.
8. **`evdev-upstream.md`.** Its State says the seven pull requests on emberian/evdev are unanswered; checking that means reading GitHub. Proposed: I look with `gh`, and if nothing has changed the plan stays as it is.

## 1. User guide (`docs/book/`, `README.md`)

Users read these, so they go first.

Stale:

- [ ] **`guide/cli.md` § Which command does what the tray does** and **`reference/how-it-works.md` § Hiding:** neither `status` nor `setups` shows the hiding mechanism (`cli/src/status.rs`, `setups.rs`; the `Setup` payload has no such field). Per question 1.
- [ ] **SC `getting-started/installation.md` § What gets installed:** the boot setting also loads `hid-steam` (`packaging/modules-load/ctrlassist.conf`).
- [ ] **SC `experimental/flatpak.md` § Adding the rule and the modules by hand:** the `modprobe` line lacks `hid-steam`, the trigger lacks hidraw, and "two things a package sets up" lacks the Steam Controller's raw-node grant. Follow `postinstall.sh`.
- [ ] **SC `reference/security-supply-chain.md` § What runs with privilege:** the raw-node grant also covers a Steam Controller on its cable (`72-ctrlassist-hide.rules`), so "no other kind of device" is wrong. *(check whether the service opens it unhidden)*
- [ ] **SC `reference/faq.md` § Which controllers are supported?:** a Steam Controller's extras are carried too; name it or link its page. *(check)*
- [ ] **`guide/gui-tray.md` § The menu:** a profile's menu also has Gyro, Speaker, Microphone, and Outputs for a demux (`tray/src/menu.rs`). **§ Profiles:** the AUDIO card is missing, and PROFILE in PRESET's place for a full-form profile (`profiles_pane.slint`).
- [ ] **`guide/profiles.md` § Audio:** "for a DualSense on a USB cable" contradicts the Audio page (Bluetooth) and the field's help. Cut to a clause and a link to Audio.
- [ ] **`guide/audio.md` intro:** per question 6.
- [ ] **`guide/profiles.md` § The default profile** and Quick Start's "the first entry": the window lists running profiles first (`gui-app/src/profiles.rs`), so `default` is first only in the tray. *(check)*
- [ ] **`guide/configuration.md` § The full form:** "every key the form has in use" is untrue of the example (no `switch`, `gyro`, `[switch.<name>]`, `[audio.<name>]`, `hide`, `managed`); and the `switch` bullet lacks the table form.
- [ ] **`operations/troubleshooting.md`:** two places say to stop and start the profile once the hiding service is back; the daemon hides grabbed pads by itself when the service appears (`daemon/src/hiding.rs`). *(check the socket watch end to end before dropping the step)*
- [ ] **`operations/troubleshooting.md` § "runs release …":** the quoted words aren't what is printed (`status` says "this command (X)", every other client "this client (X)"). Quote only "can't talk to".
- [ ] **`README.md` § Screenshots:** `pads_pane_virtual.png` shows the virtual Steam Controller, not a DualSense (`screenshots.rs`).
- [ ] **`docs/book/README.md`:** "the table of words on the introduction" was removed in `4260130`; "untrue now, before 0.5.0's first release" is past, `v0.5.0` being tagged; the canonical-homes table has no row for Recipes.

Repeated (the home is named; the other copies become a clause and a link):

- [ ] **Changing a running profile,** in four places. Home: Profiles, with the file-level detail on Configuration Files. Cut the two GUI & Tray copies.
- [ ] **"Not set up",** twice on Profiles. Keep it under Inputs.
- [ ] **Where things are kept.** The canonical-homes table names two homes (Configuration Files, How It Works). Home: How It Works § What is kept where, which also gains `tray.toml`; the table's row is fixed.
- [ ] **Hand-copied versions:** Linux 7.3 on the Steam Controller page and glibc 2.39 on Installation. Home: Requirements.
- [ ] **`guide/cli.md` § For scripts:** which commands take `--json` and `status --json`'s exit status are in the generated reference. Keep the `reason` values, which it lacks.
- [ ] **Smaller copies:** real-time "up to priority 10" (home: Installation); a Steam Controller hidden only on its cable (home: Steam Controller); what the hiding service runs as (home: Security); how pads are read (home: How It Works); "it waits for that same one" (keep one); "tens of microseconds" in the FAQ (link). *(each is a judgment: a clause may be the right amount already)*
- [ ] **`guide/recipes.md`:** a tested-model list on a page that isn't a home for what has been tried. Move it to Requirements or drop the models.

Terms and rules:

- [ ] **Quick Start § If a controller disconnects:** "pad", twice, where the guide says controller.
- [ ] **`README.md` § Architecture:** "Hider" in the table and the diagram; the term is hiding service.
- [ ] **Command-line equivalents outside the table or a `<details>`:** Profiles (two), How It Works, Troubleshooting (three).
- [ ] **Counts beside their list:** Configuration § Presets ("five"), GUI & Tray ("four pages", "three dots"), Profiles § Mode ("three… two").
- [ ] **Labels:** Audio's "the **Audio** card" is **AUDIO**; GUI & Tray's bold "**Profiles** come first" isn't a label.

## 2. `docs/architecture.md`

Stale:

- [ ] **SC § Hiding** ("A Steam Controller pad is never hidden"), **§ The hiding service's protocol** (the keyboard-or-pointer refusal, with no exception) and **§ A Steam Controller's kernel driver** (last bullet): the service hides one on its cable (`hider/src/pad.rs`, `is_steam_controller`), as two other sections of the file already say.
- [ ] **SC § The rule and its markers / § The hiding service's protocol:** the raw-node grant reads as PlayStation-only in three places; and the Terms row "raw node" leaves out the DualShock 4.
- [ ] **SC § Motion and the touchpad:** "Only a virtual DualSense carries them" is contradicted two paragraphs on. **§ Virtual pads:** the identity table has no Steam Controller row.
- [ ] **SC A section for the Steam Controller identity,** as there is for the PlayStation one, from steam-controller.md's § The identity's stages, § The trial with Steam and § Decided on review (the serials Steam accepts, the firmware time, the quiet pad). Also the rationale from `ideas/virtual-steam-controller.md`. Per question 2.
- [ ] **§ Control plane, the key table:** the daemon row lacks `hider_version`, `audio`, `config`; the pad row `closed`, `identify`, `bus`; the setup row `stale` and the audio routes (`protocol/src/payload.rs`).
- [ ] **§ What the daemon stores:** "with a schema version" contradicts § Profiles and the code (`DEFAULT_TOML`).
- [ ] **§ Profiles:** named switches and the `[switch.<name>]` and `[audio.<name>]` tables are never named.
- [ ] **§ Crates:** the rows for the daemon (the tray and the window link it too), the window's UI crate (the tray owns a gettext domain of its own), the test crate (bench, SDL probe), the SDK (a pad's mirror) and the device crate (`steam/`). Per question 4.
- [ ] **§ Processes:** the terminal interface is a client and a verb of the binary; add it to the row, the sentence and the chart. *(check: it may be meant as part of the CLI)*
- [ ] **§ The core model:** the list of what building a graph rejects lacks a demux's 16 outputs and the audio-node checks. *(check)*
- [ ] **§ Control plane:** the window has no `--config-dir`; with no directory it refuses outright. *(check)*

Repeated, within the file:

- [ ] **The anchor rules,** in § The hiding service's protocol and § A pad's anchor. Home: the latter.
- [ ] **libinput and a hidden pad's touchpad,** recorded twice under What the platform does and once as design. Home: the hiding-mechanisms bullet.
- [ ] **A stop's lane rules,** in full for the tray and again for the window. One statement of the SDK's lanes. *(check)*
- [ ] **The neutral calibration's counts,** three times. Home: the calibration bullet.
- [ ] **§ Errors, logging and testing:** restates conventions.md and testing.md without linking either. *(check)*

Terms:

- [ ] **§ Terms, "node":** audio nodes are nodes too; the file also says node for a kernel device node and a PipeWire node.
- [ ] "greyed" is "grayed"; "controller" for a pad in § Motion and the touchpad and § A Steam Controller's kernel driver. *(check: the first may be Sony's name for the feature)*

## 3. Developer docs (`docs/build.md`, `testing.md`, `diagnostics.md`, `docs/gui/`, `docs/kde/`, `.claude/slint.md`)

- [ ] **`build.md` § Lint policy:** "Every gate recipe" sets `CARGO_BUILD_WARNINGS=deny`; only `clippy`, `doc` and `test-ci` do. Say so, in the doc and in the justfile's comment (a comment only; no recipe changes).
- [ ] **`build.md` § Dependencies:** zenoh doesn't bring "every exception"; most license exceptions are Slint's.
- [ ] **`build.md` § CI table:** the `ci` row's Lint step runs more hooks than "formatting and docs"; the `flatpak` row's triggers lack `cargo-about.nix`. *(check)*
- [ ] **`testing.md` § Fake pads:** no rows for `FakeDualSense` and `FakeBluetoothDualSense`; and the second Steam Controller paragraph repeats the first on `lizard_mode`, the `steam_pad` reader and the three-second interval.
- [ ] **SC `testing.md` § Virtual machine checks, `hider` row:** "only for a pad of the PlayStation driver".
- [ ] **`testing.md`:** the `gui` row omits a subtest; § Hardware checks names two of four `bench*` recipes; § The tray's translations says two tests of three. *(check)*
- [ ] **`diagnostics.md` § Where each field comes from:** `daemon.audio` has no row.
- [ ] **`docs/gui/contextual-help.md` § Where the "i"s are:** the AUDIO card's is missing, and PROFILE as PRESET's other title.
- [ ] **`docs/kde/gui-application-activation.md`:** source pointers are paths on the maintainer's machine; name the upstream repository and a commit. *(check)*
- [ ] **`.claude/slint.md`:** two links to Slint's `master` with line anchors, where the rest pin a commit. *(check)*

## 4. Packaging and `.github/`

- [ ] **SC `packaging/README.md` § What a package installs** and the `postremove.sh` bullet: `hid-steam` among the modules; the Steam Controller's raw node in the grant and in what removal takes back.
- [ ] **`packaging/README.md`:** "the user guide's Installation page" covers the Flatpak no longer (`7491ef9`); point to Experimental › Flatpak. "a profile's controllers are grabbed" is pads.
- [ ] **`packaging/README.md` § Releasing:** no step names approving the Nix cache push (`release.yml`'s `nix-cache` job). *(check)*
- [ ] **`packaging/nix/README.md`:** Contents lacks `evdev-tests.nix` and says one udev rule of two; the VM-check list lacks `hider-old-kernel`.
- [ ] **`.github/CONTRIBUTING.md` § Setup:** the VM checks don't "run them all", running no cargo tests; and the fakes need uhid as well as uinput. *(check)*
- [ ] **`.github/SECURITY.md` § Supported versions** and the bug report form's "How is it installed?": no Flatpak. *(check: or say it is out of scope, being experimental)*

## 5. `.claude/CLAUDE.md` and facts repeated across the developer docs

Per question 4. The homes:

| Fact | Home |
|---|---|
| What each crate holds | architecture.md § Crates |
| Test skip conditions | testing.md § Fake pads |
| What a draft pull request runs | build.md § CI |
| How the Flatpak is built | packaging/README.md § Flatpak |
| The templates not being checked in CI, the pseudo recipes, the tray's `unsafe` main | i18n.md |
| The release flow | packaging/README.md § Releasing |
| What `just deny` checks | build.md |
| Element ids compiled into the window | testing.md |
| The docs-only prek command; the dev daemon's files | CONTRIBUTING.md |

- [ ] Each copy outside its home becomes a clause and a link, in CLAUDE.md, build.md § Gates (the Flatpak paragraph), packaging/README.md § Licenses, slint.md and CONTRIBUTING.md.
- [ ] **CLAUDE.md § Current structure:** `udev/` also gives the seat user a Steam Controller's raw node; docgen also writes the release version; the tree leaves out `.config/`, `.cargo/` and `.github/`. *(check)*
- [ ] **CLAUDE.md § Working rules:** the wrapping rule names slint.md's exception. Per question 5.
- [ ] **CLAUDE.md § References:** "The GUI plan holds the settings window's decisions" stays true while that plan stays.

## 6. Concerns and ideas

Of 46 concerns, 40 stand; of 45 ideas, 41 stand.

Retire:

- [ ] **`concerns/cli-closed-pipe-untested.md`:** covered by `status_as_json_without_a_socket_ends_quietly_when_its_reader_has_gone` (#109). Delete, with its index line.
- [ ] **`ideas/gui.md`:** shipped in 0.5.0. Delete, with its index line.
- [ ] **SC `ideas/virtual-steam-controller.md`:** shipped (`426dbba`). Its rationale moves to the architecture (area 2); its two leftover ideas ("Either player's touch", "Typing and pointing from the virtual pad") get a file each.

Rewrite:

- [ ] **SC `ideas/steam-controller-extras-to-games.md`:** what remains is reaching the extras through the other identities.
- [ ] **`ideas/relative-controls.md`:** gyro and touchpad shipped; retitle and re-index as a mouse and a keyboard.
- [ ] **`concerns/identity-unverified-input.md`:** the face buttons were played on 2026-12-09 (`3cb6a15`); the Mitigation points at retired plans' steps; LEDs through a uhid pad are no longer untested. *(check)*
- [ ] **`concerns/hardware-checks-owed.md`:** identify now buzzes, blinks and plays a tone, and was seen and heard on a DualSense; an Xbox pad is what is left. It also says no other concern or plan tracks owed checks, which is untrue until the plans' rows move in (area 7). *(check)*
- [ ] **SC `concerns/steam-raw-node-grant.md` § Closes when:** the decision it waits on was made and built (`6bbd7bab88`); say what closing waits on now.
- [ ] **`concerns/rewrite-decisions-unreviewed.md` § Pads:** "`identify` buzzes the first" is "identifies the first".
- [ ] **`concerns/slint-unstable-winit-030.md`:** two hard-wrapped paragraphs; and its Risk argues about `slint = "1.17"`, two minors behind the pin.
- [ ] **Cross-links:** `hardware-checks-owed.md`, `identity-unverified-input.md` and `motion-unplayed.md` close on the same play sessions; the third links neither.
- [ ] **Terms:** "controller" for a pad in `concerns/steam-controller-haptics.md`, `ideas/restart-warning.md` and `ideas/show-who-has-the-motion.md`.

## 7. Plans

States that lag `origin/main`:

- [ ] **`gui.md` § State:** step 14 merged as #103 (2026-12-11). All steps are merged; the looks owed on a screen hold it open. Drop the Branch line.
- [ ] **`steam-controller.md` § State:** #63 and #64 merged. Built; held open by the sitting with a real pad.
- [ ] **`pad-audio.md` § State:** the Bluetooth steps merged as #126 (2026-12-17); the microphone's step is on `feat/pad-microphone-bluetooth`. The spike branch per question 3.
- [ ] **`plans/README.md` § Active plans:** the three lines follow their States.

Retire, per question 2 and the convention in `plans/README.md`:

- [ ] **`tui.md`:** merged as #77. What is left (the maintainer's use with real pads) goes to `hardware-checks-owed.md`.
- [ ] **`face-buttons.md`:** its findings are in the architecture already. Owed rows go to `hardware-checks-owed.md`, For review to `rewrite-decisions-unreviewed.md`, the open question (an Xbox pad on Bluetooth under `hid-microsoft`) to a concern.
- [ ] **`review.md`:** "Left for the maintainer by the fix batches" moves into `rewrite-decisions-unreviewed.md`; its "Not verified anywhere" items are filed as concerns where they aren't already.
- [ ] After each: inbound references re-pointed, and the index line removed.
- [ ] **`ideas/`:** a new idea for the settings window's architecture section, which the GUI plan's retirement waits on.

## 8. Gaps in the code, filed as concerns

- [ ] **Wire fields kept optional for an older daemon:** `Daemon::config` (`protocol/src/payload.rs`, "Empty from a daemon that doesn't say") and `Updated.start` (`protocol/src/rpc.rs`, "0 from a daemon too old to say"), against the rule of no compatibility with what came before. One concern for both.
- [ ] **The hiding mechanism from a terminal:** per question 1, an idea.
- [ ] **The hiding service's connection cap:** the daemon's own list of its connections (architecture § The control side) counts one more kind than the cap's arithmetic (`hider/src/connections.rs`) allows for. Unverified: read `daemon/src/hiding.rs` first, and file a concern only if it holds.
- [ ] **The stale comments and the core's README:** per question 7.

## Not checked

Left alone unless the maintainer asks:

- **The long plan bodies** (gui, review, pad-audio, steam-controller) beyond their State, Steps, Deviations and the sections other docs link to.
- **`testing.md`'s `daemon`, `device` and `hider` VM-check rows,** clause by clause against each `test-*.nix`; only subtest titles were compared.
- **`docs/gui/remote-navigation.md`'s behavior,** and the guide's key table against `keys.rs` and `nav.rs`: every name exists, what they do wasn't traced.
- **The tray:** its menu's row order in the architecture, and how it keeps quiet about its own commands.
- **What the platform does:** kernel, SDL, Steam, KDE and Chromium sightings, in the architecture, the guide and the concerns, were taken as written.
- **Dated and outside facts:** the runner's kernel, the dev shell's mdbook against the pins, cargo-deny's lag, the Slint issue cited in slint.md, nfpm's behavior, the real-time measurement table.

## State

Plan written and committed on `docs/touchup2`, 2026-12-19. Nothing is fixed yet. Next action: the maintainer's review of this plan and answers to its questions.

## Deviations

None yet.
