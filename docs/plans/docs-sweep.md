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
| Gaps in the code | Filed as concerns or ideas, not fixed here, so every commit but the last is docs-only. Three small fixes outside the docs go in that last commit, with every gate run (area 8). |
| Unchecked items | What an agent couldn't check from the code is listed under Not checked, and is left alone unless the maintainer says otherwise. |

## Answered by the maintainer

Asked and answered on 2026-12-19, a plan at a time.

**The sweep's own questions:**

- **The hiding mechanism from a terminal:** the guide says the tray shows it, and the missing output of `status` and `setups` is filed as an idea.
- **`.claude/CLAUDE.md` is trimmed:** the architecture's Crates table is brought up to date and CLAUDE.md's tree keeps its paths with a shorter line each; the CI and tests bullets, the Translations section and the release bullet each shrink to what a session must not get wrong, plus a link.
- **`.claude/slint.md` and the wrapping rule are both left alone:** the file says why it is wrapped.
- **Audio for a pad that isn't a DualSense:** the guide keeps to what has been tried, and adds a clause that another controller with a sound card of its own may work and hasn't been tried.
- **The two stale comments and the core crate's README:** one last commit, with every gate run.

**The plans:**

| Plan | Answer |
|---|---|
| `tui.md` | Kept: the terminal interface isn't settled or much used yet. Only its State is brought up to date. Its For review list waits for another day, its unbuilt items stay in it, and nothing of it is added to the architecture, where it would go stale. |
| `face-buttons.md` | Kept until its hardware table is played; nothing has been played since 2026-12-09. Its vetoes and open questions stay in it, for another day. |
| `review.md` | Retired, its closing list rehomed as below. |
| `steam-controller.md` | Kept, waiting on a real pad. Its State is brought up to date. The architecture's contradictions are fixed and the identity gets its row in the Virtual pads table, but no section is written until a pad has confirmed the design. |
| `gui.md` | Retired, with no new architecture section: every decision in it was found to have a durable home already (the architecture's tray, control plane and live-view sections, `docs/gui/`, `docs/kde/`, `diagnostics.md`, `i18n.md`, and the module docs). Its For review choices are accepted as built. |
| `pad-audio.md` | Kept: the microphone's step is unmerged. Its State is brought up to date, and says the spike branch is kept until the kernel-rumble patch is sent and the microphone's way round the kernel is decided. |
| `evdev-upstream.md` | Kept. Read on GitHub on 2026-12-19: all seven pull requests are open and unanswered by the maintainer; another contributor commented on #183 on 2026-12-11, preferring it to their own #172. |

**The review plan's "Left for the maintainer", each answered:**

- **Accepted as built,** and dropped: the graph's caps (64 nodes, 32 virtual pads); the hiding service's caps; sixteen readings at once in the daemon; an unreadable `default.toml` left alone and written over by a client's save; a profile file over 64 KiB left out with a warning; a second launch against a window that doesn't answer ending with an error; the row of a setup whose profile is gone; where focus first lands on Settings with no tray; a pad's writer threads at ordinary priority; the DualSense descriptor's check being stricter than the kernel's; the wait of up to 30 s on a hung maker's effect upload, which is the kernel's own limit; a changed socket unit left to the next boot; a third re-bind on a NixOS switch.
- **Filed as concerns:** the input thread's resync after dropped events waiting on a node another program's request holds; the few milliseconds in which the node of a pad plugged in while hidden is open; the tray saying held and running again for a re-bind the daemon itself asked.
- **To check:** whether the hiding service's cap of connections is one short for a pad hidden again while its old connection is still being read (area 8).

**The review plan's other lines:** nothing under "Not verified anywhere" has been tried since, so each is filed, split by what it needs. "Not reviewed by anyone but its author" is dropped: what merged since went through pull requests. The line for TisVlay (its `preremove.sh` takes only a count of 1 for an rpm upgrade, still true on 2026-12-19) becomes a concern in TisVlay's own tree, left uncommitted there for the maintainer.

**The GUI plan's looks:** the LIVE group with a DualSense in hand, a help bubble and the one-column layout on a TV have been seen. Still owed: the pseudo-language pictures, and a real Steam Controller in the LIVE group.

## 1. User guide (`docs/book/`, `README.md`)

Users read these, so they go first.

Stale:

- [x] **`guide/cli.md` § Which command does what the tray does** and **`reference/how-it-works.md` § Hiding:** neither `status` nor `setups` shows the hiding mechanism (`cli/src/status.rs`, `setups.rs`; the `Setup` payload has no such field). The guide says the tray shows it; the Command Line table's row goes.
- [x] **SC `getting-started/installation.md` § What gets installed:** the boot setting also loads `hid-steam` (`packaging/modules-load/ctrlassist.conf`).
- [x] **SC `experimental/flatpak.md` § Adding the rule and the modules by hand:** the `modprobe` line lacks `hid-steam`, the trigger lacks hidraw, and "two things a package sets up" lacks the Steam Controller's raw-node grant. Follow `postinstall.sh`.
- [x] **SC `reference/security-supply-chain.md` § What runs with privilege:** the raw-node grant also covers a Steam Controller on its cable (`72-ctrlassist-hide.rules`), so "no other kind of device" is wrong. *(check whether the service opens it unhidden)*
- [x] **SC `reference/faq.md` § Which controllers are supported?:** a Steam Controller's extras are carried too; name it or link its page. *(check)*
- [x] **`guide/gui-tray.md` § The menu:** a profile's menu also has Gyro, Speaker, Microphone, and Outputs for a demux (`tray/src/menu.rs`). **§ Profiles:** the AUDIO card is missing, and PROFILE in PRESET's place for a full-form profile (`profiles_pane.slint`).
- [x] **`guide/profiles.md` § Audio:** "for a DualSense on a USB cable" contradicts the Audio page (Bluetooth) and the field's help. Cut to a clause and a link to Audio.
- [x] **`guide/audio.md` intro:** it keeps to the DualSense, and adds a clause that another controller with a sound card of its own may work and has not been tried. The window's help for Speaker says "and any other pad with a sound card of its own", and the daemon goes by the USB device, not the model.
- [x] **`guide/profiles.md` § The default profile** and Quick Start's "the first entry": the window lists running profiles first (`gui-app/src/profiles.rs`), so `default` is first only in the tray. *(check)*
- [x] **`guide/configuration.md` § The full form:** "every key the form has in use" is untrue of the example (no `switch`, `gyro`, `[switch.<name>]`, `[audio.<name>]`, `hide`, `managed`); and the `switch` bullet lacks the table form.
- [x] **`operations/troubleshooting.md`:** two places say to stop and start the profile once the hiding service is back; the daemon hides grabbed pads by itself when the service appears (`daemon/src/hiding.rs`). *(check the socket watch end to end before dropping the step)*
- [x] **`operations/troubleshooting.md` § "runs release …":** the quoted words aren't what is printed (`status` says "this command (X)", every other client "this client (X)"). Quote only "can't talk to".
- [x] **`README.md` § Screenshots:** `pads_pane_virtual.png` shows the virtual Steam Controller, not a DualSense (`screenshots.rs`).
- [x] **`docs/book/README.md`:** "the table of words on the introduction" was removed in `4260130`; "untrue now, before 0.5.0's first release" is past, `v0.5.0` being tagged; the canonical-homes table has no row for Recipes.

Repeated (the home is named; the other copies become a clause and a link):

- [x] **Changing a running profile,** in four places. Home: Profiles, with the file-level detail on Configuration Files. Cut the two GUI & Tray copies.
- [x] **"Not set up",** twice on Profiles. Keep it under Inputs.
- [x] **Where things are kept.** The canonical-homes table names two homes (Configuration Files, How It Works). Home: How It Works § What is kept where, which also gains `tray.toml`; the table's row is fixed.
- [x] **Hand-copied versions:** Linux 7.3 on the Steam Controller page and glibc 2.39 on Installation. Home: Requirements.
- [x] **`guide/cli.md` § For scripts:** which commands take `--json` and `status --json`'s exit status are in the generated reference. Keep the `reason` values, which it lacks.
- [x] **Smaller copies:** real-time "up to priority 10" (home: Installation); a Steam Controller hidden only on its cable (home: Steam Controller); what the hiding service runs as (home: Security); how pads are read (home: How It Works); "it waits for that same one" (keep one); "tens of microseconds" in the FAQ (link). *(each is a judgment: a clause may be the right amount already)*
- [x] **`guide/recipes.md`:** a tested-model list on a page that isn't a home for what has been tried. Move it to Requirements or drop the models.

Terms and rules:

- [x] **Quick Start § If a controller disconnects:** "pad", twice, where the guide says controller.
- [x] **`README.md` § Architecture:** "Hider" in the table and the diagram; the term is hiding service.
- [x] **Command-line equivalents outside the table or a `<details>`:** Profiles (two), How It Works, Troubleshooting (three).
- [x] **Counts beside their list:** Configuration § Presets ("five"), GUI & Tray ("four pages", "three dots"), Profiles § Mode ("three… two").
- [x] **Labels:** Audio's "the **Audio** card" is **AUDIO**; GUI & Tray's bold "**Profiles** come first" isn't a label.

Done, each checked against the code first. Decided on the way:

- **The hiding service coming back** was confirmed: the daemon watches for its socket (`daemon/src/hider_socket.rs`) and hides what it had grabbed, so both stop-and-start steps are gone.
- **`README.md`'s "Hider" is left:** its table and chart name each part by one word, and the chart says "hiding service" under it.
- **Configuration's § Where profiles live is gone,** every sentence of it being in § Editing the files by hand above it; the path stays there, where it is needed.
- **The tried controllers moved to Requirements,** which had not named them, and Recipes links there.
- **Left as they are:** Quick Start's "the first entry", true on a first run with nothing running; the terminal interface's sample screen with its release number, an illustration; Troubleshooting's commands, a terminal being the fix there; and, of the smaller copies, a Steam Controller hidden only on its cable, what the hiding service runs as, how controllers are read and the FAQ's latency, each already a clause beside a link.

## 2. `docs/architecture.md`

Stale:

- [x] **SC § Hiding** ("A Steam Controller pad is never hidden"), **§ The hiding service's protocol** (the keyboard-or-pointer refusal, with no exception) and **§ A Steam Controller's kernel driver** (last bullet): the service hides one on its cable (`hider/src/pad.rs`, `is_steam_controller`), as two other sections of the file already say.
- [x] **SC § The rule and its markers / § The hiding service's protocol:** the raw-node grant reads as PlayStation-only in three places; and the Terms row "raw node" leaves out the DualShock 4.
- [x] **SC § Motion and the touchpad:** "Only a virtual DualSense carries them" is contradicted two paragraphs on. **§ Virtual pads:** the identity table has no Steam Controller row.
- [x] **§ Control plane, the key table:** the daemon row lacks `hider_version`, `audio`, `config`; the pad row `closed`, `identify`, `bus`; the setup row `stale` and the audio routes (`protocol/src/payload.rs`).
- [x] **§ What the daemon stores:** "with a schema version" contradicts § Profiles and the code (`DEFAULT_TOML`).
- [x] **§ Profiles:** named switches and the `[switch.<name>]` and `[audio.<name>]` tables are never named.
- [x] **§ Crates:** the rows for the daemon (the tray and the window link it too), the window's UI crate (the tray owns a gettext domain of its own), the test crate (bench, SDL probe), the SDK (a pad's mirror) and the device crate (`steam/`).
- [x] **§ The core model:** the list of what building a graph rejects lacks a demux's 16 outputs and the audio-node checks. *(check)*
- [x] **§ Control plane:** the window has no `--config-dir`; with no directory it refuses outright. *(check)*

Repeated, within the file:

- [x] **The anchor rules,** in § The hiding service's protocol and § A pad's anchor. Home: the latter.
- [x] **libinput and a hidden pad's touchpad,** recorded twice under What the platform does and once as design. Home: the hiding-mechanisms bullet.
- [x] **A stop's lane rules,** in full for the tray and again for the window. One statement of the SDK's lanes. *(check)*
- [x] **The neutral calibration's counts,** three times. Home: the calibration bullet.
- [x] **§ Errors, logging and testing:** restates conventions.md and testing.md without linking either. *(check)*

Terms:

- [x] **§ Terms, "node":** audio nodes are nodes too; the file also says node for a kernel device node and a PipeWire node.
- [x] "greyed" is "grayed"; "controller" for a pad in § Motion and the touchpad and § A Steam Controller's kernel driver. *(check: the first may be Sony's name for the feature)*

Done, each checked against the code first. Decided on the way:

- **A Steam Controller behind a Puck or on Bluetooth is still refused** by the hiding service (`STEAM_CABLE` in `hider/src/pad.rs`), so § Hiding says hidden only on its cable, and the refusal's sentences name that one exception.
- **The setup's start number has the same "from a daemon too old to say"** as the two wire fields of area 8, and joins their concern.
- **Left as they are:** the lanes' rules, told for the tray and again for the window, each with what only that client asks; the neutral calibration's counts, each telling in service of another point; and "the assist controller's motion sensor", which is PlayStation's own feature in its own word.
- **Trimmed, not moved:** the protocol's bullet keeps "a re-bind is known by its request" and points to the anchor's section for the rest; the third telling of what libinput does points to the first.

## 3. Developer docs (`docs/build.md`, `testing.md`, `diagnostics.md`, `docs/gui/`, `docs/kde/`, `.claude/slint.md`)

- [x] **`build.md` § Lint policy:** "Every gate recipe" sets `CARGO_BUILD_WARNINGS=deny`; only `clippy`, `doc` and `test-ci` do. Say so, in the doc and in the justfile's comment (a comment only; no recipe changes).
- [x] **`build.md` § Dependencies:** zenoh doesn't bring "every exception"; most license exceptions are Slint's.
- [x] **`build.md` § CI table:** the `ci` row's Lint step runs more hooks than "formatting and docs"; the `flatpak` row's triggers lack `cargo-about.nix`. *(check)*
- [x] **`testing.md` § Fake pads:** no rows for `FakeDualSense` and `FakeBluetoothDualSense`; and the second Steam Controller paragraph repeats the first on `lizard_mode`, the `steam_pad` reader and the three-second interval.
- [x] **SC `testing.md` § Virtual machine checks, `hider` row:** "only for a pad of the PlayStation driver".
- [x] **`testing.md`:** the `gui` row omits a subtest; § Hardware checks names two of four `bench*` recipes; § The tray's translations says two tests of three. *(check)*
- [x] **`diagnostics.md` § Where each field comes from:** `daemon.audio` has no row.
- [x] **`docs/gui/contextual-help.md` § Where the "i"s are:** the AUDIO card's is missing, and PROFILE as PRESET's other title.
- [x] **`docs/kde/gui-application-activation.md`:** source pointers are paths on the maintainer's machine; name the upstream repository and a commit. *(check)*
- [x] **`.claude/slint.md`:** two links to Slint's `master` with line anchors, where the rest pin a commit. *(check)*

Done, each checked against the code first. Decided on the way:

- **The warnings policy is fixed in words only:** build.md and the justfile's comment name the three recipes that deny, and that clippy runs rustc's lints over every target; no recipe changes.
- **`.claude/slint.md` is left whole,** its links to Slint's `master` among it: it is kept as TisVlay's is, to be diffed against it, and the maintainer leaves it alone.
- **`contextual-help.md` names AUDIO** and not PROFILE: a card's "i" is empty for a profile written by hand.

## 4. Packaging and `.github/`

- [x] **SC `packaging/README.md` § What a package installs** and the `postremove.sh` bullet: `hid-steam` among the modules; the Steam Controller's raw node in the grant and in what removal takes back.
- [x] **`packaging/README.md`:** "the user guide's Installation page" covers the Flatpak no longer (`7491ef9`); point to Experimental › Flatpak. "a profile's controllers are grabbed" is pads.
- [x] **`packaging/README.md` § Releasing:** no step names approving the Nix cache push (`release.yml`'s `nix-cache` job). *(check)*
- [x] **`packaging/nix/README.md`:** Contents lacks `evdev-tests.nix` and says one udev rule of two; the VM-check list lacks `hider-old-kernel`.
- [x] **`.github/CONTRIBUTING.md` § Setup:** the VM checks don't "run them all", running no cargo tests; and the fakes need uhid as well as uinput. *(check)*
- [x] **`.github/SECURITY.md` § Supported versions** and the bug report form's "How is it installed?": no Flatpak. *(check: or say it is out of scope, being experimental)*

Done, each checked against the files first. Decided on the way:

- **`SECURITY.md` is left as it is,** and the bug report form gains a Flatpak option. Whether the experimental Flatpak is among the supported versions is the maintainer's to say, not a fact to correct; a report from one still has to be able to say so.
- **Steam's own rule is no longer named in the contributing guide** as arranging the fakes' access: it gives uinput and not uhid, which most fakes need.

## 5. `.claude/CLAUDE.md` and facts repeated across the developer docs

The homes:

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

- [x] Each copy outside its home becomes a clause and a link, in CLAUDE.md, build.md § Gates (the Flatpak paragraph), packaging/README.md § Licenses, slint.md and CONTRIBUTING.md.
- [x] **CLAUDE.md § Current structure:** `udev/` also gives the seat user a Steam Controller's raw node; docgen also writes the release version; the tree leaves out `.config/`, `.cargo/` and `.github/`. *(check)*
- [x] **CLAUDE.md § References:** "The GUI plan holds the settings window's decisions" stays true while that plan stays.

Done. `.claude/CLAUDE.md` went from about 2,160 words to 1,630. Decided on the way:

- **The tree gained the root's files and `.config/`, `.cargo/` and `.github/`,** and lost what each crate holds, which the Crates table has.
- **Left as they are:** build.md § CI's bullet on the translation templates, which is CI's own fact and says more than i18n.md does of it; the packaging README's one clause on what `just deny` fails on; and slint.md, with the wrapping rule beside it, by the maintainer's answer.
- **The line about the GUI plan** goes with that plan, in area 7.

## 6. Concerns and ideas

Of 46 concerns, 40 stand; of 45 ideas, 41 stand.

Retire:

- [x] **`concerns/cli-closed-pipe-untested.md`:** covered by `status_as_json_without_a_socket_ends_quietly_when_its_reader_has_gone` (#109). Delete, with its index line.
- [x] **`ideas/gui.md`:** shipped in 0.5.0. Delete with the GUI plan (area 7), and its index line.

Rewrite:

- [x] **SC `ideas/virtual-steam-controller.md`:** shipped (`426dbba`). Kept under its name, cut down to the two ideas not built ("Either player's touch", "Typing and pointing from the virtual pad"), with its index line reworded.
- [x] **SC `ideas/steam-controller-extras-to-games.md`:** what remains is reaching the extras through the other identities.
- [x] **`ideas/relative-controls.md`:** gyro and touchpad shipped; retitle and re-index as a mouse and a keyboard.
- [x] **`concerns/identity-unverified-input.md`:** the face buttons were played on 2026-12-09 (`3cb6a15`); the Mitigation points at retired plans' steps; LEDs through a uhid pad are no longer untested. *(check)*
- [x] **`concerns/hardware-checks-owed.md`:** identify now buzzes, blinks and plays a tone, and was seen and heard on a DualSense; an Xbox pad is what is left. It says no other concern tracks owed checks; it should say the plans in flight hold their own. *(check)*
- [x] **SC `concerns/steam-raw-node-grant.md` § Closes when:** the decision it waits on was made and built (`6bbd7bab88`); say what closing waits on now.
- [x] **`concerns/rewrite-decisions-unreviewed.md` § Pads:** "`identify` buzzes the first" is "identifies the first".
- [x] **`concerns/slint-unstable-winit-030.md`:** two hard-wrapped paragraphs; and its Risk argues about `slint = "1.17"`, two minors behind the pin.
- [x] **Cross-links:** `hardware-checks-owed.md`, `identity-unverified-input.md` and `motion-unplayed.md` close on the same play sessions; the third links neither.
- [x] **Terms:** "controller" for a pad in `concerns/steam-controller-haptics.md`, `ideas/restart-warning.md` and `ideas/show-who-has-the-motion.md`.

Done but for `ideas/gui.md`, which goes with its plan in area 7. Decided on the way:

- **The two Steam Controller ideas link each other no longer:** the one is what the identity leaves undone, the other what another identity could carry.
- **`identity-unverified-input.md` keeps gyro and the touchpad as untested through a uhid pad,** `motion-unplayed.md` being the concern that says what playing them takes; the three concerns that close on the same sittings now name each other.
- **"People who share a controller" is left** in `ideas/show-who-has-the-motion.md`: it is a study's subject, not a pad of ours.

## 7. Plans

States brought up to `origin/main`, the plans staying:

- [x] **`tui.md` § State:** merged as #77 (2026-12-10), so CI has run it; kept while the interface settles.
- [x] **`face-buttons.md` § State:** it retires once the hardware table is played.
- [x] **`steam-controller.md` § State:** #63 and #64 merged. Built; held open by the sitting with a real pad, which gains the look at a real Steam Controller in the window's LIVE group, from the GUI plan.
- [x] **`pad-audio.md` § State:** the Bluetooth steps merged as #126 (2026-12-17); the microphone's step is on `feat/pad-microphone-bluetooth`. The spike branch is kept until the kernel-rumble patch is sent and the microphone's way round the kernel is decided; the stale commit id goes.
- [x] **`evdev-upstream.md` § State:** the comment on #183, and the date it was last read.
- [x] **`plans/README.md` § Active plans:** each line follows its State.

Retire `gui.md`:

- [x] **Its leftovers, checked first.** Each is checked against today's code and against the ideas and concerns there already are, and the list of what is still true and unfiled is shown to the maintainer before anything is written: no Reset all for a profile's fields; a field's own sentence shown nowhere (`ideas/choice-descriptions.md` may cover it); the two things the guide says of the window that the window doesn't do; the two labels with no room in a longer language; no command that prints a pad's state (the watch idea may cover it); the window following a pad while minimized.
- [x] **The pseudo-language look** goes to `concerns/hardware-checks-owed.md`.
- [x] **`.claude/CLAUDE.md` § References:** "The GUI plan holds the settings window's decisions" points to `docs/gui/` and the architecture's sections instead.
- [x] Delete the plan and `ideas/gui.md`, with their index lines.

Retire `review.md`:

- [x] **Three concerns** from its "Left for the maintainer": the resync's wait on another program's request; the gap before a pad plugged in while hidden is hidden; the tray's words for the daemon's own re-bind. Each read in the code first, so the concern describes what is there today.
- [x] **"Not verified anywhere", split by what it needs,** after checking which concerns cover a part already. What wants a pad in hand goes to `concerns/hardware-checks-owed.md`: a pad on a wireless receiver, the receiver's pad switched off between the request and udev running it, a USB pad that comes back on another port while hidden. What wants another system goes to a new concern: systemd before 262, SELinux, the removal script and the Arch upgrade script on a built package, `just verify-release` against a signed release, a notification's body on a server that reads markup.
- [x] **Inbound references re-pointed** (`grep -rn 'docs/plans/review'`), the plan deleted, its index line removed.
- [x] **For TisVlay:** a concern in its tree (`~/ws/lgtv/orlgtv/docs/concerns/`) for `preremove.sh`'s count, left uncommitted for the maintainer.

The States, the index and the review plan's retirement are done; the GUI plan's followed once the maintainer had read its leftovers, all four of which are filed: two ideas, a bullet in the translation follow-ups and a sentence in the watch idea. Decided on the way:

- **The guide was wrong about the window, as the GUI plan had noted and left:** a change made in the window is taken up by a running profile at once, as from the tray, and **Update…** is for a profile changed some other way; a controller that is away or busy can be picked in the window and not in the tray, the profile waiting for one that is away and refused a start with one another running profile has. GUI & Tray and Profiles now say so (`apply` in `gui-app/src/profiles.rs`).
- **The GUI plan's leftovers, checked.** Still true and unfiled: no Reset all for a profile's fields; "Settings" and "Has control" having no room in a longer language; the window following a pad while minimized or covered. Covered already: a field's or a choice's own sentence, by `ideas/choice-descriptions.md`. Partly covered: a command that prints a pad's state, which `ideas/cli-watch.md` would hold and doesn't name.
- **The tray's words for the daemon's own re-bind were confirmed by reading,** not seen: a setup with a pad away is held, and the tray speaks on each change of phase.
- **For TisVlay,** `docs/concerns/preremove-rpm-upgrade-count.md` and its index line are written in that checkout, on `main`, uncommitted.

## 8. Gaps in the code

Filed, not fixed:

- [x] **Wire fields kept optional for an older daemon:** `Daemon::config` (`protocol/src/payload.rs`, "Empty from a daemon that doesn't say") and `Updated.start` (`protocol/src/rpc.rs`, "0 from a daemon too old to say"), against the rule of no compatibility with what came before. One concern for both.
- [x] **The hiding mechanism from a terminal:** an idea, for `status` or `setups` to say what the tray's status line says.
- [x] **The hiding service's connection cap:** the daemon's own list of its connections (architecture § The control side) counts one more kind than the cap's arithmetic (`hider/src/connections.rs`) allows for. Read `daemon/src/hiding.rs` first, and file a concern only if it holds.

The three are filed or settled. Decided on the way:

- **The setup's start number joins the two fields:** `concerns/wire-fields-for-an-older-daemon.md` names three, and says why the rpc's `Info` isn't one of them.
- **The connection cap holds, and no concern is filed.** A hide waits for its pad to be shown again before it connects (`wait_for`, then `connect`, in `daemon/src/hiding.rs`), so a pad holds one connection at a time, hidden or being shown, and the daemon's count is its pads and two more: well inside the service's 40 for sixteen pads.

Fixed, in one last commit. The gates run for it were build, clippy, doc and the tests of the two crates touched, the core and the protocol, which make no pads: a browser that could take a fake pad was open, and the maintainer chose not to run the tests that make them. CI runs the whole suite.

- [x] **`Identity::DualSense`'s doc comment** (`protocol/src/profile.rs`) says the identity is "made from one that has been connected"; its descriptor ships.
- [x] **SC `packaging/systemd/ctrlassist-hider.service`'s comment** leaves out the Steam Controller's raw node.
- [x] **`crates/ctrlassist-core/README.md`'s module list** lacks `ids`; the README is a doctest.

## Not checked

Left alone unless the maintainer asks:

- **The long plan bodies** (gui, review, pad-audio, steam-controller) beyond their State, Steps, Deviations and the sections other docs link to.
- **`testing.md`'s `daemon`, `device` and `hider` VM-check rows,** clause by clause against each `test-*.nix`; only subtest titles were compared.
- **`docs/gui/remote-navigation.md`'s behavior,** and the guide's key table against `keys.rs` and `nav.rs`: every name exists, what they do wasn't traced.
- **The tray:** its menu's row order in the architecture, and how it keeps quiet about its own commands.
- **What the platform does:** kernel, SDL, Steam, KDE and Chromium sightings, in the architecture, the guide and the concerns, were taken as written.
- **Dated and outside facts:** the runner's kernel, the dev shell's mdbook against the pins, cargo-deny's lag, the Slint issue cited in slint.md, nfpm's behavior, the real-time measurement table.

## State

Every area is done, on `docs/touchup2`, 2026-12-19: a commit an area, two for the plans, and then one agent's review of the whole and a commit of what it found. Next action: the maintainer's read of the draft pull request. This plan retires in the last commit before that is marked ready; its decisions are in the docs it changed, and its record is this file's history.

The retired review plan's earlier State entries were then read one by one (2026-12-19). Nearly every remark in them was decided in a later entry, fixed, filed already, or about code since gone. Three were still true with no home, and each is filed as the maintainer chose: the hiding service's tests failing where the checkout's path is long, as a concern; two looks at the window, in the checks owed; and two runs of the suite at once, in `testing.md`. Three low findings of the hiding service left "with reasons in the agent's report" are dropped: a second joystick node is hidden as itself since, pads hidden on one connection are bounded by the pads that exist, and Bluetooth's HID transport was seen on a real pad. The microphone's line in pad-audio.md's State is left to its own branch.

## Deviations

- **Fewer plans retire than first proposed.** The first draft had face-buttons, review and tui retire and steam-controller and gui stay. The maintainer keeps tui and face-buttons, the one not settled and the other not played, and retires gui, whose decisions were then found to be in durable docs already.
- **The guide says what has been tried on one page.** Its rule was "say what has been tried, and on what", on whichever page the thing is described; the maintainer, reading the draft, found such remarks go stale where they sit. Requirements § What has been tried is now their one home, the other pages say what CtrlAssist does and link there, and the Flatpak's page, being experimental, keeps its own. The Audio page no longer mentions other controllers with a sound card.
- **No architecture section for the Steam Controller identity,** which the first draft proposed: only the contradictions are fixed and the table's row added, the design waiting on a real pad.
- **Three small fixes outside the docs are made here,** in a commit of their own, where the first draft filed every gap in the code as a concern.
- **The terminal interface isn't added to the architecture's Processes,** as the sweep proposed: the maintainer adds nothing of it there until it has settled.
- **The review found thirteen things the sweep itself got wrong,** fixed in a commit of their own. The ones that mattered: the guide said a profile waits for a controller another running profile has, where its start is refused; the concern on the resync named a second program where the daemon's own update of a pad's effect holds the node; a sentence kept in testing.md described a wait the Steam Controller's test no longer makes; and CLAUDE.md's shortened line had the commit hook the only check of both templates, where CI checks the tray's. It also found a comment in the protocol crate that said the hiding service doesn't take a Steam Controller, fixed with them.
