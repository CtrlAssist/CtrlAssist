"""Throwaway: a recording's loudness each quarter second, and the lag at which it most repeats itself."""
import struct, sys, wave
with wave.open(sys.argv[1], "rb") as w:
    ch, rate, n = w.getnchannels(), w.getframerate(), w.getnframes()
    d = struct.unpack("<%dh" % (n * ch), w.readframes(n))
for c in range(ch):
    x = d[c::ch]
    print(f"channel {c}: mean each quarter second", [sum(abs(v) for v in x[s:s + rate // 4]) // (rate // 4) for s in range(0, len(x) - rate // 4 + 1, rate // 4)])
    loud = max(range(0, len(x) - rate, rate // 4), key=lambda s: sum(abs(v) for v in x[s:s + rate // 4]))
    seg = x[loud:loud + rate // 2][::4]            # 12 kHz, half a second
    zero = sum(v * v for v in seg) or 1
    best = sorted(((sum(a * b for a, b in zip(seg, seg[lag:])) / zero, lag) for lag in range(12, 3000)), reverse=True)[:1]
    print(f"  repeats itself most at {best[0][1] / 12:.1f} ms ({best[0][0]:.2f} of itself)")
