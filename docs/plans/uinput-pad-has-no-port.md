# A pad made through uinput has no port

## State

Built, on 2026-12-28. Held open for the look under Owed.

## Goal

A pad another program makes through uinput is one remembered pad, however often it is made. Today each is remembered as new where its maker writes something different into its `phys` each time, and the list of remembered pads fills with pads that never come again: on the maintainer's machine on 2026-12-28, 27 of 32, Steam Input's virtual pads from a Steam inside Moonshine's sandbox, whose uinput proxy writes `moonshine/<user>/<session>/uinput<n>`.

## Decided

Each on 2026-12-28, by the maintainer.

1. **A pad made through uinput has no port.** It is plugged in nowhere: its `phys` is whatever its maker wrote, not a place. With no address and no serial number it is known by its model and name, as a pad with no `phys` is (`model:28de:11ff:Microsoft X-Box 360 pad 0`), the same in every session, so a profile can name it and go on working.
2. **It is one made through uinput by where the kernel has it,** under `/sys/devices/virtual/input`, read the same way whether the pad is found by udev or opened. A pad made through uhid is left as it is: it sits under its HID device, and the ones met so far report an address.
3. **The `phys` is still read,** for the markers of the daemon's own virtual pads and the tests' fakes.
4. **No migration.** Rows remembered under their old ids stay until they are forgotten, a press each now that forgetting asks nothing.
5. **Moonshine's own pads for a client's are unaffected:** they are made through uhid and report an address. They are what a profile reads in a stream, with the profile's virtual pads going on to Steam Input.
6. **Into 0.6.0,** ahead of the tag.

## Steps

1. The device crate: the identifiers say whether the pad was made through uinput, filled in at both places they are read, and `id()` gives such a pad no port. Verified by unit tests of `id()`, and by the book's test that two such pads with different `phys` are one remembered pad.
2. The architecture's words on a pad's id, the idea's doc retired into it, and this plan retired.

## Owed

- A look on the maintainer's machine: a Moonshine session with Steam in it adds no row to the remembered pads beyond one for each name.

## Deviations

- **The plan stays after the build,** where its steps had it retire, for the look it owes. The idea's doc is retired: the architecture's Identification has what it said.
- **A pad another program makes through uinput with a `phys` of its own,** as another remapper might, was `port:` and is `model:` now too. A profile that named one by its full id names it by its model id instead.
