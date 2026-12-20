# Face buttons by position for every pad family

## State

- **Status:** built, steps 1 to 4; the whole gate passed on 2026-12-09. Checked by tests, against fake pads and the kernel's PlayStation driver; played once by the maintainer on 2026-12-09: an Xbox pad on USB and a DualSense in one setup with the generic identity, where the Xbox pad's X and Y now match the DualSense's square and triangle on the virtual pad.
- **Next action:** the rest of the check on hardware (the single-pad runs, the Xbox and DualSense identities, and an Xbox pad on Bluetooth), then the vetoes under [For review](#for-review), then retiring the plan.
- **Owed on hardware:** the rows of [On hardware](#on-hardware) not yet played, by the maintainer, before the plan retires. None has been played since 2026-12-09, as of 2026-12-19; the plan is kept until they are, with its vetoes and open questions in it.

## Goal

A pad state holds the four face buttons by where they sit: `SOUTH`, `EAST`, `NORTH`, `WEST`. Today that is true of a PlayStation or Nintendo pad and false of an Xbox one, whose X and Y land crossed. So an assist on a DualSense presses the wrong one of the two for a player on an Xbox pad, an Xbox pad's X arrives at a virtual DualSense as triangle, and `switch = "north"` fires on an Xbox pad's X, which is its west button.

After this, north is the upper face button on every pad a profile can name, and a game is sent what a pad of the virtual pad's identity would send for the button in the same place.

## What was found

A code review found it on 2026-12-08, by reading. The maintainer reproduced it on hardware on 2026-12-09: "I can reproduce the Xbox X/Y buttons feel flipped as compared to DualSense square/triangle just now using the Generic identity".

**The kernel names two key codes two ways each.** `include/uapi/linux/input-event-codes.h`: `BTN_NORTH` is `0x133` and `BTN_X` is defined as `BTN_NORTH`; `BTN_WEST` is `0x134` and `BTN_Y` is defined as `BTN_WEST`. A driver that reports by position sends `0x133` for its upper button. A driver that reports by label sends `0x133` for the button marked X, which on an Xbox pad is the left one. The kernel's `Documentation/input/gamepad.rst` asks drivers for position, "regardless of the labels".

**The workspace reads and writes both codes one way.**

- `crates/ctrlassist-device/src/layout.rs:207-208` maps `0x133` to `gamepad::NORTH` and `0x134` to `gamepad::WEST` for every pad `Mapping::kernel` is used for. Its module doc (`:3-5`) and `docs/architecture.md:232` both say "face buttons by position".
- `crates/ctrlassist-device/src/pad.rs:302-308` uses `Mapping::kernel` for every pad whose driver is in `GAMEPAD_DRIVERS` (`:162-172`, `xpad` and `playstation` alike) and for every pad with no database line. The driver's name is asked only to decide whether the database is looked at, and only when a database is given.
- `crates/ctrlassist-device/src/sink.rs:154-155` writes `NORTH` as `0x133` and `WEST` as `0x134` on both uinput identities.
- The rest of the crate is by position and right: `database.rs:107-108` maps the database's `x` to `WEST` and `y` to `NORTH`, and `dualsense.rs:312-315` writes `WEST` as the square bit and `NORTH` as the triangle bit.
- The bundled database agrees with the kernel sources: `data/gamecontrollerdb.txt:356` (Xbox Series under xpad) binds `x:b2,y:b3`, and `:500` (a DualSense under hid-playstation, the same four codes) binds `x:b3,y:b2`. Button 2 is `0x133` on both.

**What each driver sends,** read on 2026-12-09 in the sources named, and read again by the plan's review, which added the lines:

| Driver | `0x133` is | `0x134` is | Read in |
|---|---|---|---|
| `xpad` | X (west) | Y (north) | Linux master `b83b037f` (2026-12-08), `drivers/input/joystick/xpad.c`: `xpad_common_btn` (`:428`) is `BTN_A, BTN_B, BTN_X, BTN_Y`, and each report handler reports `BTN_X` and `BTN_Y` from the pad's X and Y bits (`:868`, `:930`, `:1115`) |
| `playstation` | triangle (north) | square (west) | the same tree, `drivers/hid/hid-playstation.c`: `BTN_WEST` from `DS_BUTTONS0_SQUARE`, `BTN_NORTH` from `DS_BUTTONS0_TRIANGLE`, for the DualSense and the DualShock 4 (`:564-565`, `:1485-1488`, `:2472-2475`) |
| `sony` | triangle (north) | square (west) | the same tree, `drivers/hid/hid-sony.c`: the Sixaxis, DualShock 4 and instrument key maps (`:402-405`, `:429-432`, `:447-450`) |
| `nintendo` | X (north) | Y (west) | the same tree, `drivers/hid/hid-nintendo.c`: the Pro Controller's, the right Joy-Con's, the SNES pad's, HORI's and the Switch 2 tables give `BTN_NORTH` to X and `BTN_WEST` to Y, which is where they sit on those pads. Its N64 and Genesis tables use the codes for buttons with no such place |
| `hid-steam` | X (west) | Y (north) | the same tree, `drivers/hid/hid-steam.c`: `BTN_X` and `BTN_Y` from the pads' X and Y bits, in all three of its tables: the Steam Controller, the Deck and the newer controller |
| `xpadneo` | X (west) | Y (north) | xpadneo master `853c3b80` (2026-12-07), `hid-xpadneo/src/xpadneo/mappings.c`: usage 3 to `BTN_X`, usage 4 to `BTN_Y` |
| `xone-gip-gamepad` | X (west) | Y (north) | xone, dlundqvist's `80d3cfa5` (2026-12-07), `driver/gamepad.c:421-422`: `BTN_X` and `BTN_Y` from `GIP_GP_BTN_X` and `GIP_GP_BTN_Y`; medusalix's `3484f603` (2025-12-21) read by the plan's first draft only |
| `microsoft` | differs by firmware | differs by firmware | `drivers/hid/hid-microsoft.c` maps no pad buttons; the HID core numbers them from the pad's own report descriptor (`hid-input.c:807-811`, button usage *n* to `0x130 + n - 1`). The database's lines for the newer firmwares (`:710-713`, `:715`, `:722`, `:734-743`: `x:b3,y:b4` on a pad that has `BTN_C`) put X on `0x133` and Y on `0x134`: by label. Its line for an older one (`:714`: `x:b2,y:b3,leftshoulder:b4`, with the guide numbered after the sticks, which the gamepad codes' own order can't give) has the pad's buttons on consecutive codes: X on `0x132`, Y on `0x133`, the left bumper on `0x134`. Neither convention reads that pad |
| `steam-deck` | no such driver | | `hid-steam.c` registers the one name, `hid-steam`, and nothing in the tree read is named `steam-deck`. Valve's own tree was not read. It came into the list with the database (`3181bdc`) |

**What games do with a pad they have no mapping for.** SDL's Linux joystick code, read on 2026-12-09 on `main` at `30736048` (2026-12-08, `src/joystick/linux/SDL_sysjoystick.c:2346-2376`) and on `release-2.32.x` at `2e5b9a86` (2026-06-11, `:2427-2457`), `LINUX_JoystickGetGamepadMapping`: "Xbox controllers use BTN_X and BTN_Y, and PS4 controllers use BTN_WEST and BTN_NORTH". A pad whose vendor is Sony's has its `x` taken from `BTN_WEST` and its `y` from `BTN_NORTH`; every other pad has `x` from `BTN_X` (`0x133`) and `y` from `BTN_Y` (`0x134`). It goes by the vendor number, not the driver. SDL's built-in database has no line for either uinput identity's numbers, so a stock SDL reads both this way; the community database's line for the Xbox identity's numbers (`:726`: `x:b2,y:b3`) says the same. Wine's evdev backend (`00bebd7f`, 2026-12-08, `dlls/winebus.sys/bus_udev.c:1315-1323`) orders a gamepad's buttons `BTN_A, BTN_B, BTN_X, BTN_Y` whatever the vendor: by label. Steam Input was not established.

**What that does today.** `X` and `Y` below are the Xbox labels a game shows, west and north.

| Pad | Identity | Today | Right |
|---|---|---|---|
| Xbox, X pressed | Generic or Xbox | X | X |
| Xbox, X pressed | DualSense | triangle | square |
| DualSense, square pressed | Generic or Xbox | Y | X |
| DualSense, square pressed | DualSense | square | square |
| Switch Pro, Y (west) pressed | Generic or Xbox | Y | X |
| Switch Pro, A (east) pressed | Generic or Xbox | B | B |

The Xbox pad into a uinput identity is right only because the two errors cancel. A node's `switch = "north"` and a preset's `assist-gyro = "north"` fire today on an Xbox pad's X.

**No test can see it.** `layout.rs:412` checks that a code lands on the control of the same name, on a mapping its helper calls an Xbox pad's. `tests/it/virtual_pad.rs:164` presses `NORTH` and `WEST` together and reads them back through the same table. `crates/ctrlassist/tests/it/recipes.rs:173-191` presses `0x134` on a fake pad and reads `WEST` from the virtual pads, through the same table both ways.

## Decisions

Two words are used for the two things, and no others: a pad or a virtual pad reports the two codes **by position** (`0x133` is its north button) or **by label** (`0x133` is its X, the west button of an Xbox pad).

1. **The pad state is by position everywhere,** as the database's reader and the virtual DualSense already have it. Nothing in the core, the protocol or a profile changes: `north` is the upper face button.

2. **By label is converted at both edges, in one commit.** Reading a pad that reports by label puts `0x133` on `WEST` and `0x134` on `NORTH`; writing a uinput virtual pad puts `WEST` on `0x133` and `NORTH` on `0x134`. One without the other crosses an Xbox pad into an Xbox identity, which is right today.

3. **One function holds the codes of the face buttons.** In `layout.rs`, `pub(crate) enum Convention { ByPosition, ByLabel }` with `const fn face(self) -> [(u16, Control); 4]`: each face button's key code beside its control, under that convention. `Mapping::kernel` takes a convention and reads the four from it; the uinput sink writes the four from `Convention::ByLabel.face()`, and its own table keeps the seven other buttons. `0x133` and `0x134` are written nowhere else in shipped code beside a control: the module's `BTN_NORTH` and `BTN_WEST` constants go, and so do the sink's two rows. `Mapping::kernel` becomes `pub(crate)`, its one caller being `pad.rs`; neither `Convention` nor the driver table is exported. *Reason:* the bug was two tables that each looked right alone.

4. **A gamepad driver states its convention where it is listed.** The list of drivers that present the gamepad layout (`GAMEPAD_DRIVERS`, now in `pad.rs`) becomes a table in `layout.rs` of driver and convention, so a driver can't be added without saying which. `pad.rs` asks for the driver once, for a pad opened with a database or without, and gets both answers from it: whether the database is looked at, and how the two codes are read.

   | By position | By label |
   |---|---|
   | `playstation`, `sony`, `nintendo` | `xpad`, `xpadneo`, `xone-gip-gamepad`, `hid-steam` |

   Each row's comment names the driver's source file and the table or function in it that was read, with no commit or date. The table's doc says how a driver gets in: read which of the pad's buttons its driver reports as `BTN_NORTH` or `BTN_X`; a driver nobody has read stays off the list, where its pads go to the database and then to the next decision.

   **`microsoft` and `steam-deck` leave the list.** `steam-deck` names no driver that was found. `microsoft` has no convention of its own: the pad's firmware decides the codes, and for one firmware the database has a line for neither convention is right. Off the list, an Xbox pad on Bluetooth without xpadneo is looked up in the database, which has its lines by firmware, and is read by label if it has none. For the newer firmwares' lines that is the same reading as the kernel layout by label, control for control, as the lines number that pad: `x:b3,y:b4` on a pad with `BTN_C` are `0x133` and `0x134`, the bumpers, sticks' clicks, back, start and guide are the gamepad's own codes, the right stick is on Z and RZ and the triggers on the brake and gas axes, as the kernel layout reads a pad with no RX and RY.

5. **A pad no listed driver presents, with no database line, is read by label.** That is a pad under `hid-generic` nobody has mapped, and every pad made through uinput, which has no driver: another program's virtual pad, and the daemon's own. *Reasons:* it is what SDL and Wine do with such a pad, so a game sent the pad through CtrlAssist gets what it would have got reading the pad itself; the uinput pads other programs make are Xbox pads by label (Steam's has a database line that says so, and resolves the same way); and the daemon's uinput virtual pads then read back as written with no rule of their own. For a pad under `hid-generic` neither convention is known to be right, its codes being numbered from its own report descriptor: doing as a game would is the only ground there is.

6. **The rule goes by the driver alone,** not by the vendor number as SDL's does. A pad with Sony's vendor that neither Sony driver has bound and no database line describes is read by label, where SDL would read it by position: another program's uinput copy of a Sony pad with numbers the database lacks, or a Sony pad when udev can't say what its driver is. *Reason:* the driver is what sends the codes; a vendor number is a pad's claim. The database has lines for Sony's pads, and a pad is looked up by any version on its bus when its own has no line, so the case is thin.

7. **Both uinput identities write by label.** The Xbox identity carries an Xbox pad's numbers and games read it by label, by SDL's fallback or the community database's line. The generic one has numbers no database knows, and SDL's fallback and Wine read it by label. The virtual DualSense is unchanged: it writes a report, by position, and the kernel's driver turns that into codes.

8. **Fake pads stand for the conventions through the rule itself.** A `FakePad` is made through uinput and has no driver, so it is a pad by label. A virtual DualSense, the daemon's or a `FakeDualSense`, is bound by the kernel's PlayStation driver, so it is a pad by position. No code that ships asks whether a pad is a test's. `FakePad` gains `x` and `y`, which press the buttons the kernel's header calls `BTN_X` and `BTN_Y`, by number. The test crate has no helper that presses a pad's button by its control and makes no use of `Convention`: either would put the table under test on both sides of a test again.

9. **The commit is `feat(device)!`.** A profile on 0.5.0 that names `north` or `west` means the other button of an Xbox pad afterwards, in each place a profile names a button: a preset's `assist-gyro`, a node's `switch`, a `[switch.<name>]` table's `button`, and a mux's `gyro = { button = … }`; and the tray's Gyro menu, which offers North and West. The contributing guide wants anything the profile format's meaning rests on to be a `feat` or breaking; the history marks a change to what an accepted profile does with `!` and a `Breaking:` paragraph (`959eb7a`). Below 1.0 both bump the minor version; the mark is for the changelog. The `Breaking:` paragraph says two things: what `north` and `west` name on a pad that reports by label, and what a game is now sent for each pad family and identity, with a word to undo a rebinding made in a game or in Steam to work around the old crossing.

10. **No setting keeps the old reading, and nothing migrates a profile.** The old reading was wrong for every pad but one pairing, and no profile says whether its author meant the button's name or its place.

11. **The guide says it once,** where a button is named (`guide/configuration.md`, at `assist-gyro`): face buttons are named by where they sit, with a table of what each of the four is on an Xbox, a PlayStation and a Nintendo controller. The full form's `switch` line links to it. No recipe and no built-in profile names either button: the recipes' switches are `swap` and the Mode button, and `assist-gyro` is `none` unless written.

12. **South and east are untouched.** Every listed driver and the database have them by position, so a Nintendo pad's A, on the right, is the Xbox identity's B. A game that shows Nintendo's labels in Nintendo's places gets that from an identity of that kind, which there isn't; none is added, and neither is a setting to swap them.

No timeout, bound or grace period is added.

## For review

Each is decided above; the alternative is here for a veto.

- **An unlisted pad with no database line: by label** (decision 5). *Alternative:* by position, as the kernel's `Documentation/input/gamepad.rst` asks of drivers, with the by-label drivers listed. Then the daemon's uinput virtual pads, which write by label, would read back crossed unless the reader knew them by their marker, and every round trip in the tests would need that branch.
- **By the driver alone** (decision 6). *Alternative:* SDL's rule exactly, a Sony vendor number read by position whatever the driver.
- **`microsoft` struck from the list** (decision 4). The review was split. *For striking,* the design and correctness lenses: by label is shown wrong for the older firmware of line `:714`, whose Y, on `0x133`, reads right today by accident and would read as west, with no way for a user to mend it, a listed driver's pads never reaching the database or the user's own file. *For keeping it, by label,* the maintainability lens: the list then changes by one driver less, and the unknown firmwares go to a concern that closes when a pad of each is read. Struck is taken as the choice that makes no pad worse than today that can be shown: the newer firmwares read the same either way (decision 4), and the older one's line reads it right where today's reading has its X on a spare and its left bumper on west. *What striking risks:* a pad of a firmware with no line of its own is given a line of another version of the same model, and the two shapes differ for the `02fd` and `02e0` models; SDL does the same with such a pad. Wants a pad on Bluetooth under `hid-microsoft` to confirm.
- **`steam-deck` struck.** *Alternative:* kept, by label, in case a kernel a Deck ships names its driver so. Reading is the same either way; only whether the database is asked differs.
- **The generic identity by label** (decision 7). *Alternative:* by position, as the kernel's document asks. SDL would then show a DualSense's square as Y, which is the bug.
- **`feat(device)!`** (decision 9). *Alternative:* a plain `feat`, the profile format itself being unchanged.
- **`north` and `west` stay the only names.** *Alternative:* `x`, `y`, `triangle` and `square` as further names in a profile, which would mean a label and so another button by pad.
- **A listed driver's pads never reach the database, the user's own file included,** as today. *Alternative:* a line in the user's own file wins even for a listed driver, so a wrong row in the table can be mended without a release. Not built: it is a change to the lookup, beyond the two buttons.
- **The tray's Gyro menu keeps its bare names,** North and West. *Alternative:* a hint beside each, as "North (Y, triangle)". Not built.
- **South and east as the drivers give them** (decision 12). *Alternative:* a Nintendo pad's A and B swapped on the way to an Xbox identity, so that a game's prompt matches the label under the thumb and not the place.

## Steps

1. **The rule, at both edges, with tests that fail for a swap.** `feat(device)!`.
   - `layout.rs`: `Convention` and its `face`, the table of gamepad drivers with its doc, `Mapping::kernel` taking a convention and `pub(crate)`. `pad.rs`: the driver asked once, for a pad opened with a database or without; its comments. `sink.rs`: the four face buttons from `Convention::ByLabel.face()`. The module docs of `layout.rs` and `sink.rs`, and the doc comments on `Pad::from_fd` and `with_database`.
   - Unit tests in `layout.rs`, with the codes written as numbers and not taken from `Convention`: each of `0x133` and `0x134` pressed alone, under each convention, lands on the one control; no driver is listed twice; an unlisted driver and no driver are read by label and looked up. The helper that stands for an Xbox pad's driver is by label, and the test of named positions expects what that gives.
   - A witness for the table, from the bundled database, which was written by people holding the pads: for a line whose driver is known (`:356` under xpad, `:500` under hid-playstation), the database's reading of a pad with that line's key codes and the kernel layout's under that driver's convention put `0x133` and `0x134` on the same controls. The other drivers' rows rest on the sources read and on hardware.
   - Device tests (`tests/it/virtual_pad.rs`): for each uinput identity, `NORTH` alone and `WEST` alone written, and the raw key code read from the virtual pad's event node as a game reads it: `0x134` and `0x133`. On a virtual DualSense, each written alone reads back alone through the kernel's driver, and the raw code is `0x133` for `NORTH` and `0x134` for `WEST`. A `FakePad` pressing X alone reads as `WEST` and Y alone as `NORTH`, opened with the bundled database and without. The round-trip test presses the two apart.
   - `crates/ctrlassist/tests/it/recipes.rs`: the fence presses a fake pad's X, which is its west button, so the fence stays West.
   - Verified by `cargo nextest run -p ctrlassist-device -p ctrlassist-test -p ctrlassist`; by reverting either edge alone and seeing the new tests fail; and by `grep -rnE '0x13[34]|BTN_(NORTH|WEST|X|Y)' crates --include='*.rs'` finding only `Convention::face`, tests, and lists of a pad's key codes.
2. **The developer docs.** `docs/architecture.md`: a Terms row for the two words; the Layout paragraph, which states the rule once, with the drivers and the default; what a uinput virtual pad writes, under Virtual pads; under What the platform does, what each driver was read to send and what SDL and Wine do with an unmapped pad, with the sources. `docs/testing.md`: which convention each fake pad stands for. `docs/concerns/identity-unverified-input.md`: one sentence on what is now known of the two buttons. Verified by the docs gate.
3. **The guide.** `guide/configuration.md` where buttons are named, with the table of decision 11 and the link from the full form's `switch`; `guide/profiles.md` under Identity, that a button keeps its place across identities and its label may differ. Verified by the docs gate, `just docs-build` and `just docs-links`.
4. **The whole gate,** `prek run -a`, and this plan's State.

When the plan retires, what each driver sends and what games do are already in the architecture (step 2); the open questions below go to a concern each, or to `docs/ideas/`, as the maintainer chooses.

### On hardware

Two minutes, with an Xbox pad on USB and a DualSense, the daemon stopped or the pads not in a running setup. `udevadm info --attribute-walk <node> | grep DRIVERS` says which driver has each: `xpad` and `playstation` are what the check is for. Watch the virtual pad in a tester that shows SDL's names for the buttons (Steam's controller test, or `sdl2-jstest --gamecontroller`), and its raw codes with `evtest` if a result is unexpected.

| Run | Press | The tester shows | `evtest` on the virtual pad |
|---|---|---|---|
| `just forward-pad <Xbox pad's node>` | X, then Y | X, then Y | `0x133` (`BTN_NORTH`), then `0x134` (`BTN_WEST`) |
| `just forward-pad <DualSense's node>` | square, then triangle | X, then Y | the same |
| `just forward-pad <DualSense's node> --xbox` | square, then triangle | X, then Y | the same |
| a profile of both pads with `identity = "dualsense"`, started | the Xbox pad's X, then Y | square, then triangle | |
| optional: a profile in the full form whose toggle of both pads has `switch = "north"`, started | the Xbox pad's Y, then its X | Y hands over; X is a button like any other | |

The first row is right today too; the others are what changes. Still unplayed after it: a Nintendo pad, a Steam Deck or Steam Controller, an Xbox pad on Bluetooth under `hid-microsoft`, xpadneo or xone.

## Open questions

- **An Xbox pad on Bluetooth under `hid-microsoft`,** now read from the database by firmware: wants the pad; see For review.
- **Whether any driver named `steam-deck` exists** in a kernel a Deck ships.
- **Drivers off the list that have gamepads:** `hid-nvidia-shield`, `hid-google-stadiaff`, Logitech's. Their pads go to the database first, which has lines for NVIDIA's and Google's, and are read by label without one, as SDL reads them. Whether any reports by position and should be listed was not read.
- **`hid-nintendo`'s Switch 2 tables** give `BTN_SOUTH` to A and `BTN_EAST` to B, by the review's reading: south and east by label on those pads, where the older tables have them by position. Outside the two codes of this plan.
- **A PlayStation pad when udev can't name its driver** is looked up in the database, which has the common ones, and read by label without a line: crossed. Thin.

## After the review

Three reviewers read the first draft (`3431154`) on 2026-12-09, one lens each. What changed, and who raised it:

- **`microsoft` struck** (design, correctness; maintainability would keep it): decision 4, the driver table's row, For review. The first draft had it by label and said the older firmwares' lines couldn't say which codes the pad has; line `:714` can, and by label is wrong for it.
- **`steam-deck` struck** (correctness, maintainability): no driver of the name, and a row must name a source.
- **Decision 3 names the function,** not only the type, and takes the two constants and the sink's two rows away (maintainability): a type that "gives the code" left room for a second pairing.
- **`Mapping::kernel` is `pub(crate)`,** and decision 9 no longer rests on a published crate (correctness, maintainability): the workspace publishes nothing.
- **The tests** (maintainability): the test of "every listed driver's convention" restated the table, and is replaced by the witness from the database and a no-duplicates check; unit tests write the codes as numbers; the `FakePad` test runs through both ways of opening a pad; `FakePad::x` and `y`, and no press-by-control helper; the layout tests' Xbox helper and the recipes' fence keep names that are true. The virtual DualSense's read-back, which now rests on the driver being asked without a database, is in the list (correctness).
- **Where a button is named** (design, correctness): decision 9 lists every profile key and the tray's menu, and says what the `Breaking:` paragraph holds, the games' side included.
- **South, east and Nintendo** (design): decision 12, the Goal's last clause, a row in the table of what happens today.
- **Decision 5's reasons** say that for a pad under `hid-generic` neither convention is known right (design), and cite Wine and SDL's built-in database (correctness). Decision 6 names the cases it gets wrong.
- **The driver table's upkeep** (maintainability): comments name a source file and symbol, the doc says how a driver gets in, and step 2 moves what was read into the architecture before the plan is deleted. A Terms row for the two words; more doc comments named in step 1.
- **The hardware check is written now** (design, maintainability).
- **The sources' lines,** the third `hid-steam` table, HORI's and the Switch 2 tables, and SDL's built-in database (correctness).

Not taken:

- **A line in the user's own file winning over a listed driver** (design): a change to the lookup, wider than this plan. Under For review.
- **The driver and convention logged as a pad is opened** (design): the device crate logs nothing and has no logging dependency; `udevadm` says the driver, and the rule from there is one table.
- **A hint beside the tray's North and West** (design): under For review.
- **A concern for the `hid-microsoft` firmwares now** (maintainability): it went with keeping the driver listed. The question is under Open questions until the plan retires.
- **`hid-nvidia-shield` and `hid-google-stadiaff` read before step 1** (design): both have database lines and so don't reach the default; left under Open questions.
- **`just check` as step 1's verification** (maintainability): the narrow tests gate step 1 and the whole gate is step 4, the machine's test lock being shared tonight.

## Deviations

- **Extra buttons pass over the touchpad click's place** (`fix(device)`, before step 1): a second finding of the same review, in `Mapping::kernel`'s arm for a pad's other buttons, which step 1 also edits. It is no part of this plan's rule.
- **Step 1's check by reverting an edge was run in a scratch copy of the tree,** with a build of its own, and not by editing this one. The writer left by position fails the raw-code test and the round trip; the reader's default left by position fails those and the fake pad's test; `xpad` listed by position fails the database's witness; `playstation` listed by label fails that and both virtual DualSense tests.
- **The sink's module doc is unchanged:** what the uinput identities write is said on the table of their face buttons, where it is decided.
