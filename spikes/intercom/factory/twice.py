"""Throwaway: each second of a recording of guess.py's clicks: how loud its click was,
and whether anything followed it within 450 ms above a thirtieth of it."""
import struct, sys, wave
with wave.open(sys.argv[1], "rb") as w:
    ch, rate, n = w.getnchannels(), w.getframerate(), w.getnframes()
    x = [abs(v) for v in struct.unpack("<%dh" % (n * ch), w.readframes(n))[0::ch]]
top = max(x)
first = next(i for i, v in enumerate(x) if v > top / 3)
usual, odd = [], []
k = 0
while first + k * rate + rate // 2 < len(x):
    at = first + k * rate
    window = x[max(0, at - 240):at + 240]
    peak = max(window)
    after = x[at + 144:at + int(0.45 * rate)]
    floor = sorted(after)[len(after) // 2]
    gate = max(peak / 30, floor * 10, 30)
    later = [(i + 144) * 1000 / rate for i, v in enumerate(after) if v > gate]
    usual.append(peak)
    if peak < top / 4 or later:
        odd.append(f"second {k}: click {peak}" + (f", again at +{later[0]:.1f} ms ({max(after)})" if later else ", and nothing after"))
    k += 1
print(f"{k} clicks, their peaks from {min(usual)} to {max(usual)}")
print("\n".join(odd) if odd else "none was heard twice, and none went missing")
