"""Throwaway: in a recording of one click, how long after the left channel's the right channel's comes."""
import struct, sys, wave
with wave.open(sys.argv[1], "rb") as w:
    n = w.getnframes(); d = struct.unpack("<%dh" % (n * 2), w.readframes(n))
on = []
for c in (0, 1):
    x = [abs(v) for v in d[c::2]]; top = max(x)
    on.append(next(i for i, v in enumerate(x) if v > top / 4) if top > 200 else None)
print("  right after left by", "nothing to compare" if None in on else f"{(on[1] - on[0]) / 48:+.1f} ms")
