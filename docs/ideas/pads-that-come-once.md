# Pads that come once

A pad made through uinput can be remembered as a new pad each time it is made, and the list of remembered pads fills with ones that are never seen again.

**What was seen.** On the maintainer's machine on 2026-12-28, 27 of the 32 remembered pads were Steam Input's virtual pads (`28de:11ff`, "Microsoft X-Box 360 pad 0"), made by a Steam running inside Moonshine's sandbox, from 8 streaming sessions. Moonshine gives a sandbox a proxy for `/dev/uinput` that writes each pad's `phys` itself, `moonshine/<user>/<session>/uinput<n>`, with `<n>` counting every pad the session makes, and Steam makes its pads again and again: twelve in one session. One was connected at the time, under `/devices/virtual/input`.

**Why they are each new.** A pad that reports no address and no serial number is told apart by its model and where it is plugged in, the kernel's `phys` (`PadId::Port`). For a pad on USB that is its port. For a pad made through uinput it is whatever its maker wrote, here a session's id and a count, which never comes again.

Forgetting one takes a press and asks nothing, which makes the clearing bearable. It doesn't stop the list filling.

**What could be done.**

- **A pad made through uinput has no port:** it is plugged in nowhere, so it is told apart by its model and name alone, as a pad with no `phys` is. Steam Input's pads in every session are then one remembered pad for each name.
- **Not remembered at all:** a pad whose identity can't recur is shown while it is connected and dropped when it goes, unless a profile names it.
- **Not taken in at all:** another program's virtual pad is that program's output, as the daemon's own are its own, and a profile that reads one is reading a pad through someone else's remapping.
- **In Moonshine:** a `phys` that keeps the session, which its udev rule matches on, and reuses a number once its pad is gone. Fewer, but still new each session.
