"""Throwaway: a minute of a quiet 1 kHz tone played to a DualSense at a quantum of 64 and
read back from its capture by wire, to see whether the sound breaks up.

`40` in the ninth place makes the left capture channel a copy of what is played, so a gap
either way shows without a microphone. Counts the 10 ms blocks of the capture that fall
under half the tone's usual level, and prints PipeWire's error counts for the pad's nodes."""
import math, os, struct, subprocess, time, wave
import rig
RATE, SECONDS = 48000, 60
tone = os.path.join(rig.HERE, "tone.wav")
with wave.open(tone, "wb") as w:
    w.setnchannels(2); w.setsampwidth(2); w.setframerate(RATE)
    w.writeframes(b"".join(struct.pack("<hh", s, s) for s in (int(3277 * math.sin(2 * math.pi * 1000 * i / RATE)) for i in range(RATE * SECONDS))))
found = rig.restart()
rig.send_path(rig.path("00,00,00,00,00,00,00,00,40"))
take = os.path.join(rig.HERE, "dropouts.wav")
rec = subprocess.Popen(["pw-record", "--latency", "64", "--target", found["source"][1], "--rate", str(RATE), "--channels", "2", take], stderr=subprocess.DEVNULL)
while not rig.recording():
    pass
play = subprocess.Popen(["pw-play", "--latency", "64", "--target", found["sink"][1], tone], stderr=subprocess.DEVNULL)
time.sleep(SECONDS / 2)
top = subprocess.run(["pw-top", "-b", "-n", "2"], capture_output=True, text=True).stdout
play.wait(); rec.send_signal(2); rec.wait()
print("pw-top, mid-run (QUANT RATE WAIT BUSY W/Q B/Q ERR):")
for line in top.splitlines()[len(top.splitlines()) // 2:]:
    if "DualSense" in line or "pw-" in line:
        print("  " + " ".join(line.split()[:10])[:150])
with wave.open(take, "rb") as w:
    n = w.getnframes(); left = struct.unpack("<%dh" % (n * 2), w.readframes(n))[0::2]
block = RATE // 100
levels = [sum(abs(v) for v in left[i:i + block]) / block for i in range(0, len(left) - block, block)]
on = [i for i, v in enumerate(levels) if v > max(levels) / 2]
inside = levels[on[0] + 5:on[-1] - 5]
usual = sorted(inside)[len(inside) // 2]
low = [i for i, v in enumerate(inside) if v < usual / 2]
print(f"tone on the capture for {len(inside) / 100:.1f} s, usual level {usual:.0f}, least {min(inside):.0f}, most {max(inside):.0f}; blocks under half: {len(low)}", [f"{i / 100:.2f}s" for i in low[:10]])
rig.restart()
