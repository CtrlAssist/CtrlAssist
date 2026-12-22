"""Throwaway: how long after its left channel a recording's right channel first has the click.

The first sample over a quarter of each channel's own peak; prints both peaks, the lag in
ms, and the level the right had before the click, to tell a click from noise."""
import struct, sys, wave
with wave.open(sys.argv[1], "rb") as w:
    rate, n = w.getframerate(), w.getnframes()
    data = struct.unpack("<%dh" % (n * 2), w.readframes(n))
left, right = [abs(v) for v in data[0::2]], [abs(v) for v in data[1::2]]
def onset(x):
    top = max(x) if x else 0
    return (next(i for i, v in enumerate(x) if v > top / 4), top) if top > 100 else (None, top)
(a, pa), (b, pb) = onset(left), onset(right)
if a is None or b is None:
    print(f"left peak {pa}, right peak {pb}: no click in one of them")
else:
    before = max(right[max(0, a - 4800):a] or [0])
    print(f"left at {a / rate * 1000:.1f} ms peak {pa} | right {((b - a) / rate * 1000):+.2f} ms after, peak {pb}, {before} before")
