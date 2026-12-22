"""Throwaway: what the pad's table of routes does to what is played when it is given to the
nineteenth place, measured on the pad's capture with both ears silent (`88` in the fifth and
seventh places), so nothing comes round by the air. A test signal is played, a second of
nothing, four of a 1 kHz tone, half of nothing and six of a sweep from 100 Hz to 20 kHz, all
a tenth of full scale; the capture is recorded and read: the tone's level each half second,
the sweep's level by frequency, and the lag of what came back behind what was played.

Args: a name, then the commands to send, each its bytes in hex joined by commas."""
import math, os, struct, subprocess, sys, time, wave
import numpy as np
import rig

RATE = 48000
def signal():
    t_tone = np.arange(4 * RATE) / RATE
    tone = 0.1 * np.sin(2 * np.pi * 1000 * t_tone)
    T, f0, f1 = 6.0, 100.0, 20000.0
    t = np.arange(int(T * RATE)) / RATE
    k = math.log(f1 / f0)
    sweep = 0.1 * np.sin(2 * np.pi * f0 * T / k * (np.exp(t / T * k) - 1))
    x = np.concatenate([np.zeros(RATE), tone, np.zeros(RATE // 2), sweep, np.zeros(RATE // 2)])
    return x, (T, f0, k)

x, (T, f0, k) = signal()
name = os.path.join(rig.HERE, "mix-signal.wav")
with wave.open(name, "wb") as w:
    w.setnchannels(2); w.setsampwidth(2); w.setframerate(RATE)
    s = (x * 32767).astype("<i2"); w.writeframes(np.column_stack([s, s]).tobytes())

label, commands = sys.argv[1], sys.argv[2:]
found = rig.restart()
for c in commands:
    rig.send_path(rig.path(c))
    rig.measure(found)   # a click played and heard between commands: a moment for the pad, and what the tries did
take = os.path.join(rig.HERE, "mix-take.wav")
rec = subprocess.Popen(["pw-record", "--target", found["source"][1], "--rate", str(RATE), "--channels", "2", take], stderr=subprocess.DEVNULL)
while not rig.recording(): time.sleep(0.02)
subprocess.run(["pw-play", "--target", found["sink"][1], name], stderr=subprocess.DEVNULL)
time.sleep(0.3)   # the take runs on past the signal: the pad gives its capture late
rec.send_signal(2); rec.wait()
with wave.open(take, "rb") as w:
    d = np.frombuffer(w.readframes(w.getnframes()), dtype="<i2").reshape(-1, 2).astype(float) / 32768
print(f"== {label}: {' ; '.join(commands)}")
for ch, side in ((0, "left"), (1, "right")):
    y = d[:, ch]
    peak, rms = np.abs(y).max(), math.sqrt((y ** 2).mean())
    if peak < 0.003:
        print(f"  {side}: quiet, peak {peak * 32768:.0f}"); continue
    n = min(len(x), len(y))
    lag = int(np.argmax(np.abs(np.fft.irfft(np.fft.rfft(y[:n], 2 * n) * np.conj(np.fft.rfft(x[:n], 2 * n)))[:RATE])))
    seg = y[lag:]
    tone = seg[RATE:5 * RATE]
    levels = [20 * math.log10(max(math.sqrt((tone[i:i + RATE // 2] ** 2).mean()), 1e-6) / (0.1 / math.sqrt(2))) for i in range(0, len(tone) - RATE // 2 + 1, RATE // 2)]
    spec = np.abs(np.fft.rfft(tone[RATE:3 * RATE] * np.hanning(2 * RATE)))
    f = np.fft.rfftfreq(2 * RATE, 1 / RATE)
    fund = spec[(f > 950) & (f < 1050)].max()
    rest = math.sqrt((spec[(f > 1100)] ** 2).sum()) / max(fund, 1e-9)
    sw = seg[int(5.5 * RATE):int(11.5 * RATE)]
    marks = [100, 200, 400, 800, 1600, 3200, 5000, 6400, 8000, 10000, 12800, 16000]
    by = []
    for m in marks:
        tm = T * math.log(m / f0) / k
        a = sw[max(0, int((tm - 0.05) * RATE)):int((tm + 0.05) * RATE)]
        by.append(20 * math.log10(max(math.sqrt((a ** 2).mean()) if len(a) else 0, 1e-6) / (0.1 / math.sqrt(2))))
    win = RATE // 100
    env = np.array([math.sqrt((sw[i:i + win] ** 2).mean()) for i in range(0, len(sw) - win, win)])
    envdb = 20 * np.log10(np.maximum(env, 1e-6))
    dips = int(((envdb[1:-1] < envdb[:-2] - 6) & (envdb[1:-1] < envdb[2:] - 6)).sum())
    print(f"  {side}: peak {peak * 32768:.0f}, lag {lag * 1000 / RATE:.1f} ms")
    print(f"    tone each half second, dB against what was played: {' '.join(f'{v:+.0f}' for v in levels)}")
    print(f"    tone's other content against its 1 kHz: {20 * math.log10(max(rest, 1e-9)):+.0f} dB")
    print(f"    sweep, dB at {' '.join(str(m) for m in marks)} Hz:")
    print(f"      {' '.join(f'{v:+.0f}' for v in by)} ; sharp dips in it: {dips}")
print("  tester", rig.tester())
