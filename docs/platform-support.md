# Platform support

The oldest of each thing CtrlAssist runs on or builds with, and everything in the tree that is there only for a version older than the newest: what is done on the older one, and where that lives. So that when a floor is raised, what can go is a list to read and not a search.

What a user needs is in [the guide's requirements](book/src/reference/requirements.md); how the least versions were worked out is in [the architecture](architecture.md#minimum-versions) and [build.md](build.md#toolchain). This page indexes them and repeats neither.

## Keeping it

- **A change that does something for an older version adds its row here, in the same commit:** a fallback, a message, a test that skips, a check on another kernel, a concern.
- **A change that raises a floor removes the rows under it,** with what they name, and says so in a breaking commit of its own (`build!:` or `feat!:`).
- **A row names files and functions, not lines.**
- **"To prune" is what is thought removable,** written when the row was, and is read again against the code when the floor moves.

## The floors

| | Floor | Where it is set | Newest run |
|---|---|---|---|
| Kernel | Linux 4.13 | Stated in the guide; nothing checks it | 7.3, the maintainer's machine; 7.0, CI's runner; 6.12 in the `hider-old-kernel` VM check |
| systemd and udev | 248 | Stated in the guide; the packages' dependencies in `crates/ctrlassist-cli/Cargo.toml` | 262, the only one run |
| glibc, for the packages | 2.39 | `glibc_baseline` in the justfile; the packages' dependencies; `package-test`'s containers | Whatever each container has |
| PipeWire | None stated | The packages recommend it and don't require it | 1.6 with WirePlumber 0.5 |
| Rust | 1.95 | `rust-version` in `Cargo.toml`, checked by `just msrv` | The pin in `rust-toolchain.toml` |
| The Flatpak's runtime | A branch of `org.freedesktop.Platform` | The manifest | That branch |

## Kernel

Each row is a kernel something first works on. The floor is 4.13, so every row above it is handling that a higher floor would remove.

| From | What arrived | Before it | Where | To prune |
|---|---|---|---|---|
| 4.13 | Arguments on a synthetic uevent, which the hiding service's re-bind is asked by | Not supported | [Minimum versions](architecture.md#minimum-versions) | The floor itself |
| 6.16 | A Unix socket that refuses descriptors (`SO_PASSRIGHTS` cleared), by which the hiding service takes none from a connection it hasn't admitted | The service starts, says the kernel can't refuse them, and keeps a blocking close off its main thread; a user with no seat can still stop it accepting | `crates/ctrlassist-hider/src/rights.rs`, `connections.rs` and the start in `main.rs`; the setting in `packaging/systemd/ctrlassist-hider.socket`; the `hider-old-kernel` VM check (`packaging/nix/test-hider-old-kernel.nix`), on 6.12; [the concern](concerns/hider-closer-on-older-kernels.md) | The warning, the VM check and the concern. Whether the closer goes too is to be read then. Needs systemd 258 as well |
| 6.18 | The PlayStation driver routes a DualSense's audio by its headset jack on USB, and makes the jack an input device of the pad's | A DualSense on USB plays from its speaker whatever is plugged in. A virtual DualSense is made without waiting for the driver's answer to its first report | `routes_audio` in `crates/ctrlassist-device/src/dualsense.rs`; `has_a_headset_jack` in the device crate's `tests/it/virtual_pad.rs`; the guide's Audio row | `routes_audio` and the test's other branch: every virtual DualSense then waits |
| 6.18, planned | The jack as the pad's sound card says it, which [the intercom](plans/intercom.md) reads through PipeWire to keep voices off a pad's speaker; whether the card's controls came in 6.17 is to be checked | The intercom is off for a pad on USB, and the setup's state says why | Not built | That reason, and what shows it |
| 7.3 | `hid-steam` knows the 2026 Steam Controller | A virtual Steam Controller can't be made, and says the driver isn't loaded or is too old. The tests that need a fake one skip, and CI's runner never runs them | The refusal in `crates/ctrlassist-device/src/sink.rs` and `steam/emulator.rs`; `can_make_steam_pads` in `crates/ctrlassist-test`; `packaging/modules-load/ctrlassist.conf`; the note in `.github/workflows/ci.yml`; [testing.md](testing.md#fake-pads) | The tests' skip and the note in CI. The refusal stays for a driver not loaded |
| 7.5 | The PlayStation driver says when a DualSense's or a DualShock 4's battery moves | Such a pad's level is as old as its last reading, but where a setup reads it by its raw node | The `Battery` event in `crates/ctrlassist-device/src/hotplug.rs`; [the concern](concerns/battery-drivers-that-never-announce.md) | The concern's part about the PlayStation driver. Nothing in code: a Switch pad's and a DualShock 3's drivers never say so on any kernel |

A kernel built without a driver's option is not a version and is not here: [the PlayStation driver without rumble](concerns/playstation-driver-without-rumble.md) is one.

## systemd and udev

| From | What arrived | Before it | Where | To prune |
|---|---|---|---|---|
| 248 | The last of what the hiding service's unit and rule use (`PrivateIPC=`) | Not supported | [Minimum versions](architecture.md#minimum-versions), which lists each setting and its version | The floor itself |
| 258 | A socket unit's setting that has its listener refuse descriptors | The service clears the setting on its listener as it starts, and says the unit's was ignored | The start in `crates/ctrlassist-hider/src/main.rs`; a subtest of the `hider` VM check (`packaging/nix/test-hider.nix`); [the concern](concerns/hider-closer-on-older-kernels.md) | The clearing at start and its subtest, with the kernel's 6.16 row |

Nothing older than 262 has been run: [untried on other systems](concerns/untried-on-other-systems.md).

## glibc

One floor and no handling: the packages are linked by zig against 2.39 and won't load on less. Raising it is `glibc_baseline`, the three dependency lists in `crates/ctrlassist-cli/Cargo.toml` and `package-test`'s container images, as [packaging/README.md](../packaging/README.md) says. The Nix package and the Flatpak build against their own.

## PipeWire

No floor is stated and nothing is done for an older one. A setup without PipeWire, or without the one plugin the daemon's client loads, runs without audio and says so, which is no version's handling. What the audio was built and heard on is in [the architecture](architecture.md#audio).

## The toolchain

`rust-version` is the oldest compiler the workspace builds with and `just msrv` builds with it; [build.md](build.md#toolchain) says what holds it back. Nothing in the tree is written around an older compiler, so raising it prunes nothing but itself.

## The Flatpak's runtime

The manifest names one branch and is rebuilt on the next about once a year ([build.md](build.md)). Nothing handles an older branch.
