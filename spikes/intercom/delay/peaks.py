"""Throwaway: the arrivals of a click in a recording, as bursts above a fortieth of the loudest.

Prints each burst's start in ms after the first, and its peak, for each channel."""
import struct, sys, wave
with wave.open(sys.argv[1], "rb") as w:
    ch, rate, n = w.getnchannels(), w.getframerate(), w.getnframes()
    data = struct.unpack("<%dh" % (n * ch), w.readframes(n))
for c in range(ch):
    x = [abs(v) for v in data[c::ch]]
    top = max(x) if x else 0
    if top < 200:
        print(f"channel {c}: quiet, peak {top}"); continue
    floor = sorted(x)[len(x) // 2]
    gate, bursts, i = max(top / 40, floor * 8), [], 0
    while i < len(x):
        if x[i] >= gate:
            j = i
            while j < len(x) and max(x[j:j + 96]) >= gate / 2:  # a burst ends after 2 ms under half the gate
                j += 96
            bursts.append((i, max(x[i:j])))
            i = j
        else:
            i += 1
    if not bursts:
        print(f"channel {c}: peak {top}, noise {floor}: nothing stands out"); continue
    t0 = bursts[0][0]
    print(f"channel {c}: peak {top}, noise {floor}: " + ", ".join(f"+{(s - t0) * 1000 / rate:.1f} ms ({p})" for s, p in bursts[:8]))
