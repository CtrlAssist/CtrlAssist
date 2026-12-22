"""Throwaway: a recording's loudness each half second, and its strongest pitch there."""
import struct, sys, wave
with wave.open(sys.argv[1], "rb") as w:
    ch, rate, n = w.getnchannels(), w.getframerate(), w.getnframes()
    x = struct.unpack("<%dh" % (n * ch), w.readframes(n))[0::ch]
for s in range(0, len(x) - rate // 2 + 1, rate // 2):
    seg = x[s:s + rate // 2]
    mean = sum(abs(v) for v in seg) // len(seg)
    crossings = sum(1 for a, b in zip(seg, seg[1:]) if a < 0 <= b)
    print(f"{s / rate:4.1f} s: mean {mean:5d}, about {crossings * 2} Hz")
