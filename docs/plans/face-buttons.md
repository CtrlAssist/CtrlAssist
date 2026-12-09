# Face buttons by position for every pad family

## State

- **Status:** planned; nothing built.
- **Next action:** the plan's review, then step 1.
- **Owed on hardware:** the check under [On hardware](#on-hardware), by the maintainer, before the plan retires.

## Goal

A pad state holds the four face buttons by where they sit: `SOUTH`, `EAST`, `NORTH`, `WEST`. Today that is true of a PlayStation or Nintendo pad and false of an Xbox one, whose X and Y land crossed. So an assist on a DualSense presses the wrong one of the two for a player on an Xbox pad, an Xbox pad's X arrives at a virtual DualSense as triangle, and `switch = "north"` fires on an Xbox pad's X, which is its west button.

After this, north is the upper face button on every pad a profile can name, and a game is sent what the pad in the player's hands would have sent it.

## What was found

A code review found it on 2026-12-08, by reading. The maintainer reproduced it on hardware on 2026-12-09: "I can reproduce the Xbox X/Y buttons feel flipped as compared to DualSense square/triangle just now using the Generic identity".

**The kernel names two key codes two ways each.** `include/uapi/linux/input-event-codes.h`: `BTN_NORTH` is `0x133` and `BTN_X` is defined as `BTN_NORTH`; `BTN_WEST` is `0x134` and `BTN_Y` is defined as `BTN_WEST`. A driver that reports by position sends `0x133` for its upper button. A driver that reports by label sends `0x133` for the button marked X, which on an Xbox pad is the left one.

**The workspace reads and writes both codes one way.**

- `crates/ctrlassist-device/src/layout.rs:207-208` maps `0x133` to `gamepad::NORTH` and `0x134` to `gamepad::WEST` for every pad `Mapping::kernel` is used for. Its module doc (`:3-5`) and `docs/architecture.md:232` both say "face buttons by position".
- `crates/ctrlassist-device/src/pad.rs:302-308` uses `Mapping::kernel` for every pad whose driver is in `GAMEPAD_DRIVERS` (`:162-172`, `xpad` and `playstation` alike) and for every pad with no database line. The driver's name is asked only to decide whether the database is looked at.
- `crates/ctrlassist-device/src/sink.rs:154-155` writes `NORTH` as `0x133` and `WEST` as `0x134` on both uinput identities.
- The rest of the crate is by position and right: `database.rs:107-108` maps the database's `x` to `WEST` and `y` to `NORTH`, and `dualsense.rs:312-315` writes `WEST` as the square bit and `NORTH` as the triangle bit.
- The bundled database agrees with the kernel sources: `data/gamecontrollerdb.txt:356` (Xbox Series under xpad) binds `x:b2,y:b3`, and `:500` (a DualSense under hid-playstation, the same four codes) binds `x:b3,y:b2`. Button 2 is `0x133` on both.

**What each driver sends,** read on 2026-12-09 in the sources named:

| Driver | `0x133` is | `0x134` is | Read in |
|---|---|---|---|
| `xpad` | X (west) | Y (north) | Linux master `b83b037f` (2026-12-08), `drivers/input/joystick/xpad.c`: `xpad_common_btn` is `BTN_A, BTN_B, BTN_X, BTN_Y`, and each report handler reports `BTN_X` and `BTN_Y` from the pad's X and Y bits |
| `playstation` | triangle (north) | square (west) | the same tree, `drivers/hid/hid-playstation.c`: `BTN_WEST` from `DS_BUTTONS0_SQUARE`, `BTN_NORTH` from `DS_BUTTONS0_TRIANGLE`, for the DualSense and the DualShock 4 |
| `sony` | triangle (north) | square (west) | the same tree, `drivers/hid/hid-sony.c`: the Sixaxis, DualShock 4 and instrument key maps |
| `nintendo` | X (north) | Y (west) | the same tree, `drivers/hid/hid-nintendo.c`: the Pro Controller's, the right Joy-Con's and the SNES pad's tables give `BTN_NORTH` to X and `BTN_WEST` to Y, which is where they sit on those pads. Its N64 and Genesis tables use the codes for buttons with no such place |
| `hid-steam` | X (west) | Y (north) | the same tree, `drivers/hid/hid-steam.c`: `BTN_X` and `BTN_Y` from the pads' X and Y bits, for the Steam Controller and the Deck |
| `xpadneo` | X (west) | Y (north) | xpadneo master `853c3b80` (2026-12-07), `hid-xpadneo/src/xpadneo/mappings.c`: usage 3 to `BTN_X`, usage 4 to `BTN_Y` |
| `xone-gip-gamepad` | X (west) | Y (north) | xone, dlundqvist's `80d3cfa5` (2026-12-07) and medusalix's `3484f603` (2025-12-21), `driver/gamepad.c`: `BTN_X` and `BTN_Y` from `GIP_GP_BTN_X` and `GIP_GP_BTN_Y` |
| `microsoft` | not verified | not verified | `drivers/hid/hid-microsoft.c` maps no pad buttons; the HID core numbers them from the pad's own report descriptor (`hid-input.c`, button usage *n* to `BTN_GAMEPAD + n - 1`), which differs by firmware. The database's lines for an Xbox Series pad on Bluetooth (`:734-741`, `x:b3,y:b4` on a pad that has `BTN_C`) put X on `0x133` and Y on `0x134`: by label. For the older firmwares (`:714`, `:716`) the lines can't say which codes the pad has |
| `steam-deck` | not verified | not verified | No driver of that name is in the kernel tree read; the Deck's pad is bound by `hid-steam` there. It came into the list with the database (`3181bdc`) |

**What games do with a pad they have no mapping for.** SDL's Linux joystick code, read on 2026-12-09 on `main` at `30736048` (2026-12-08) and on `release-2.32.x` at `2e5b9a86` (2026-06-11), `src/joystick/linux/SDL_sysjoystick.c`, `LINUX_JoystickGetGamepadMapping`: "Xbox controllers use BTN_X and BTN_Y, and PS4 controllers use BTN_WEST and BTN_NORTH". A pad whose vendor is Sony's has its `x` taken from `BTN_WEST` and its `y` from `BTN_NORTH`; every other pad has `x` from `BTN_X` (`0x133`) and `y` from `BTN_Y` (`0x134`). It goes by the vendor number, not the driver. Both uinput identities are read this way or by a database line that says the same (`:726`, the Xbox identity's own numbers: `x:b2,y:b3`).

**What that does today.** `X` and `Y` below are the Xbox labels a game shows, west and north.

| Pad | Identity | Today | Right |
|---|---|---|---|
| Xbox, X pressed | Generic or Xbox | X | X |
| Xbox, X pressed | DualSense | triangle | square |
| DualSense, square pressed | Generic or Xbox | Y | X |
| DualSense, square pressed | DualSense | square | square |
| Switch Pro, Y (west) pressed | Generic or Xbox | Y | X |

The Xbox pad into a uinput identity is right only because the two errors cancel. `switch = "north"` and `assist-gyro = "north"` fire today on an Xbox pad's X.

**No test can see it.** `layout.rs:412` checks that a code lands on the control of the same name. `tests/it/virtual_pad.rs:164` presses `NORTH` and `WEST` together and reads them back through the same table. `crates/ctrlassist/tests/it/recipes.rs:173-191` presses `0x134` on a fake pad and reads `WEST` from the virtual pads, through the same table both ways.

## Decisions

Two words are used for the two things, and no others: a pad or a virtual pad reports the two codes **by position** (`0x133` is its north button) or **by label** (`0x133` is its X, the west button of an Xbox pad).

1. **The pad state is by position everywhere,** as the database's reader and the virtual DualSense already have it. Nothing in the core, the protocol or a profile changes: `north` is the upper face button.

2. **By label is converted at both edges, in one commit.** Reading a pad that reports by label puts `0x133` on `WEST` and `0x134` on `NORTH`; writing a uinput virtual pad puts `WEST` on `0x133` and `NORTH` on `0x134`. One without the other crosses an Xbox pad into an Xbox identity, which is right today.

3. **One type knows the two conventions.** `Convention` in `layout.rs`, `ByPosition` or `ByLabel`, gives the key code of the north and of the west button. `Mapping::kernel` takes one; the uinput sink's table is built from one. No other place holds `0x133` or `0x134` beside a control. *Reason:* the bug was two tables that each looked right alone.

4. **A gamepad driver states its convention where it is listed.** The list of drivers that present the gamepad layout (`GAMEPAD_DRIVERS`, now in `pad.rs`) becomes a table in `layout.rs` of driver and convention, so a driver can't be added without saying which. `pad.rs` asks for the driver once and gets both answers from it: whether the database is looked at, and how the two codes are read.

   | By position | By label |
   |---|---|
   | `playstation`, `sony`, `nintendo` | `xpad`, `xpadneo`, `xone-gip-gamepad`, `hid-steam`, `microsoft` (not verified), `steam-deck` (not verified) |

   `microsoft` is by label because the firmwares the database can speak for are. `steam-deck` is by label because the Deck's buttons are labeled as an Xbox pad's and its driver in the tree read reports by label. Both would be read by label if they were struck from the list, too, by the next decision.

5. **A pad no listed driver presents, with no database line, is read by label.** That is a pad under `hid-generic` nobody has mapped, and every pad made through uinput, which has no driver: another program's virtual pad, and the daemon's own. *Reasons:* it is what SDL does with such a pad, so a game sent the pad through CtrlAssist gets what it would have got reading the pad itself; the uinput pads other programs make are Xbox pads by label; and the daemon's uinput virtual pads then read back as written with no rule of their own.

6. **The rule goes by the driver alone,** not by the vendor number as SDL's does. A pad with Sony's vendor that neither Sony driver has bound and no database line describes is read by label, where SDL would read it by position. *Reason:* the driver is what sends the codes; a vendor number is a pad's claim. The database has lines for Sony's pads under other drivers, so the case is thin.

7. **Both uinput identities write by label.** The Xbox identity carries an Xbox pad's numbers and games read it by its database line, by label. The generic one has numbers no database knows, and SDL's fallback reads it by label. The virtual DualSense is unchanged: it writes a report, by position, and the kernel's driver turns that into codes.

8. **Fake pads stand for the conventions through the rule itself.** A `FakePad` is made through uinput and has no driver, so it is a pad by label. A `FakeDualSense` is bound by the kernel's PlayStation driver, so it is a pad by position. No code that ships asks whether a pad is a test's.

9. **The commit is `feat(device)!`.** A profile on 0.5.0 that names `north` or `west` for a switch or the gyro button means the other button of an Xbox pad afterwards, and `Mapping::kernel`, public in a published crate, takes another argument. The contributing guide wants anything the profile format's meaning rests on to be a `feat` or breaking; the history marks a change to what an accepted profile does with `!` and a `Breaking:` paragraph (`959eb7a`). Below 1.0 both bump the minor version; the mark is for the changelog.

10. **No setting keeps the old reading, and nothing migrates a profile.** The old reading was wrong for every pad but one pairing.

11. **The guide says it once,** where a button is named (`guide/configuration.md`): face buttons are named by where they sit, with what `north` and `west` are on an Xbox, a PlayStation and a Nintendo controller. No recipe and no built-in profile names either button: the recipes' switches are `swap` and the Mode button, and `assist-gyro` is `none` unless written.

No timeout, bound or grace period is added.

## For review

Each is decided above; the alternative is here for a veto.

- **An unlisted pad with no database line: by label** (decision 5). *Alternative:* by position, as the kernel's `Documentation/input/gamepad.rst` asks of drivers, with the by-label drivers listed. Then the daemon's uinput virtual pads, which write by label, would read back crossed unless the reader knew them by their marker, and every round trip in the tests would need that branch.
- **By the driver alone** (decision 6). *Alternative:* SDL's rule exactly, a Sony vendor number read by position whatever the driver.
- **`microsoft` by label, and still on the list.** *Alternative:* strike it from the list, so that an Xbox pad on Bluetooth without xpadneo is looked up in the database, which has lines by firmware for it. That changes more than the two buttons and wants a pad of each firmware.
- **`steam-deck` kept, by label.** *Alternative:* strike it, no driver of that name having been found. Reading is the same either way; only whether the database is asked differs.
- **The generic identity by label** (decision 7). *Alternative:* by position, as the kernel's document asks. SDL would then show a DualSense's square as Y, which is the bug.
- **`feat(device)!`** (decision 9). *Alternative:* a plain `feat`, the profile format itself being unchanged.
- **`north` and `west` stay the only names.** *Alternative:* `x`, `y`, `triangle` and `square` as further names in a profile, which would mean a label and so another button by pad.

## Steps

1. **The rule, at both edges, with tests that fail for a swap.** `feat(device)!`.
   - `layout.rs`: `Convention`, the table of gamepad drivers, `Mapping::kernel` taking a convention. `pad.rs`: the driver asked once, for a pad opened with a database or without. `sink.rs`: the uinput table's two codes from `Convention::ByLabel`. The module docs of `layout.rs` and `sink.rs`.
   - Unit tests in `layout.rs`: each of `0x133` and `0x134` pressed alone, under each convention, lands on the one control; every listed driver's convention; an unlisted driver's.
   - Device tests (`tests/it/virtual_pad.rs`): for each identity, `NORTH` alone and `WEST` alone written, and the raw key code read from the virtual pad's event node as a game reads it: `0x134` and `0x133` on the generic and Xbox identities, `0x133` and `0x134` from the kernel's driver on a virtual DualSense. A `FakePad` sending `0x133` alone reads as `WEST`; a `FakeDualSense` holding `WEST` alone reads as `WEST`. The round-trip test presses the two apart.
   - `crates/ctrlassist/tests/it/recipes.rs`: the fence's button is named for what a fake pad now means by it.
   - Verified by `cargo nextest run -p ctrlassist-device -p ctrlassist-test -p ctrlassist`, and by reverting either edge alone and seeing the new tests fail.
2. **The developer docs.** `docs/architecture.md`: the Layout paragraph, what a uinput virtual pad writes, a row for the two conventions in what the platform does. `docs/testing.md`: which convention each fake pad stands for. `docs/concerns/identity-unverified-input.md`: what is now known of the two buttons, and what is still unplayed. Verified by the docs gate.
3. **The guide.** `guide/configuration.md` where buttons are named; `guide/profiles.md` under Identity, that a button keeps its place across identities and its label may differ. Verified by the docs gate, `just docs-build` and `just docs-links`.
4. **The whole gate,** `prek run -a`, and this plan's State with the check on hardware written out.

### On hardware

To be filled in at step 4.

## Open questions

- **Which codes an Xbox pad on Bluetooth sends under `hid-microsoft`,** by firmware. Wants the pad; see For review.
- **Whether any driver named `steam-deck` exists** in a kernel a Deck ships.
- **Drivers off the list that have gamepads:** `hid-nvidia-shield`, `hid-google-stadiaff`, Logitech's. Their pads go to the database first and are read by label without a line, as SDL reads them; whether each should be listed was not looked at.

## Deviations

None yet.
