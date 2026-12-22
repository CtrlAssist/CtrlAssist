"""Throwaway: whether a DualSense's playback delay changes when what the host sends it
stalls for a moment mid-stream.

Two clicks are played to the pad by aplay straight to its device, PipeWire's nodes for it
suspended; between them aplay is stopped for the time given, so its buffer runs out and
the stream to the pad breaks, and then let go on. Each click is timed where it crosses the
USB wire (usbmon, the pad's packets only) and where it leaves the pad's jack (the
motherboard's line input, recorded). The second click's wire-to-jack time less the
first's is how much the pad's own delay changed; the two clocks only have to agree over
the seconds between.

Args: the stall in ms (0 for none), then optionally `drop` to send the second click by a
new aplay, the first one ended."""
import os, signal, struct, subprocess, sys, time, wave
import rig

RATE, SCRATCH = 48000, os.environ["SCRATCH"]
stall, fresh = int(sys.argv[1]), sys.argv[2:3] == ["drop"]
def clicks(path, at):
    frames = [0] * int(RATE * (max(at) + 1.5))
    for start in at:
        for i in range(48):
            frames[int(start * RATE) + i] = 24000 if (i // 6) % 2 == 0 else -24000
    if os.environ.get("TONE") and len(at) > 2:  # a quiet tone between the second click and the last, to hear a break in
        import math
        for i in range(int((at[1] + 0.5) * RATE), int((at[-1] - 0.5) * RATE)):
            frames[i] = int(3000 * math.sin(2 * math.pi * 1000 * i / RATE))
    with wave.open(path, "wb") as w:
        w.setnchannels(4); w.setsampwidth(2); w.setframerate(RATE)
        w.writeframes(b"".join(struct.pack("<hhhh", s, s, 0, 0) for s in frames))
one, two = os.path.join(SCRATCH, "one.wav"), os.path.join(SCRATCH, "two.wav")
AT = [float(t) for t in os.environ.get("CLICKS", "1,5").split(",")]  # the first before the stall, at 3 s
clicks(one, [1.0] if fresh else AT); clicks(two, [1.0])
pcap, take = os.path.join(SCRATCH, "stall.pcap"), os.path.join(SCRATCH, "stall.wav")
dev, card = int(rig.devnum()), rig.card()
rig.settle()
cap = subprocess.Popen(["tcpdump", "-i", "usbmon1", "-s", "0", "-w", pcap], stderr=subprocess.DEVNULL)
rec = subprocess.Popen(["pw-record", "--target", "alsa_input.pci-0000_00_1f.3.analog-stereo", "--rate", str(RATE), "--channels", "2", take], stderr=subprocess.DEVNULL)
time.sleep(1.0)
play = lambda f: subprocess.Popen(["aplay", "-q", "-D", f"hw:{card},0", "--buffer-size=1024", f], stderr=subprocess.PIPE)
a = play(one)
if fresh:
    a.wait(); time.sleep(stall / 1000); a = play(two)
elif stall:
    time.sleep(3.0); a.send_signal(signal.SIGSTOP); time.sleep(stall / 1000); a.send_signal(signal.SIGCONT)
said = a.communicate()[1].decode().strip().replace("\n", " ")[:80]
time.sleep(0.5)
rec.send_signal(signal.SIGINT); rec.wait(); cap.send_signal(signal.SIGINT); cap.wait()

# The wire: each out packet's first channel, with the time its transfer completed.
data = open(pcap, "rb").read(); os.remove(pcap)
at, sub, wire, loud = 24, {}, [], []
while at + 16 <= len(data):
    caplen = struct.unpack("<I", data[at + 8:at + 12])[0]
    pkt = data[at + 16:at + 16 + caplen]; at += 16 + caplen
    if len(pkt) < 64 or pkt[11] != dev or pkt[9] != 0 or pkt[10] & 0x80:
        continue  # another device's, not isochronous, or inbound: not looked at
    urb, kind = struct.unpack("<QB", pkt[:9]); sec, usec = struct.unpack("<qi", pkt[16:28])
    ndesc = struct.unpack("<I", pkt[60:64])[0]
    if kind == ord("S"):
        sub[urb] = ([struct.unpack("<iII", pkt[64 + 16 * i:76 + 16 * i]) for i in range(ndesc)], pkt[64 + 16 * ndesc:])
    elif kind == ord("C") and urb in sub:
        descs, body = sub.pop(urb)
        for i, (_, off, length) in enumerate(descs):
            n = length // 8
            first = struct.unpack("<%dh" % (n * 4), body[off:off + n * 8])[0::4] if n else ()
            end = sec + usec / 1e6 - (len(descs) - 1 - i) * 0.001
            wire.append(end)
            for j, v in enumerate(first):
                if abs(v) > 12000:
                    loud.append(end - (n - 1 - j) / RATE)
def firsts(times, apart=1.0):
    out = []
    for t in times:
        if not out or t - out[-1] > apart:
            out.append(t)
    return out
sent = firsts(loud)
gaps = [round((b - a) * 1000) for a, b in zip(wire, wire[1:]) if b - a > 0.003]
with wave.open(take, "rb") as w:
    n = w.getnframes(); left = [abs(v) for v in struct.unpack("<%dh" % (n * 2), w.readframes(n))[0::2]]
top = max(left)
heard = firsts([i / RATE for i, v in enumerate(left) if v > top / 4])
print(f"stall {stall} ms{' by a new stream' if fresh else ''}: clicks on the wire {len(sent)}, at the jack {len(heard)}; breaks in the packets {gaps}; aplay: {said or 'nothing said'}")
if len(sent) == len(heard) and len(sent) > 1:
    print("  the pad's delay after, less before: " + ", ".join(f"{((h - heard[0]) - (s - sent[0])) * 1000:+.2f} ms at {s - sent[0] + 1:.0f} s" for s, h in zip(sent[1:], heard[1:])))
if os.environ.get("TONE") and len(heard) > 2:
    block = RATE // 100
    span = left[int((heard[1] + 1.0) * RATE):int((heard[-1] - 1.0) * RATE)]
    levels = [sum(span[i:i + block]) / block for i in range(0, len(span) - block, block)]
    usual = sorted(levels)[len(levels) // 2]
    low = [round(i / 100, 2) for i, v in enumerate(levels) if v < usual * 0.9]
    print(f"  the tone at the jack for {len(levels) / 100:.0f} s, usual level {usual:.0f}, least {min(levels):.0f}, most {max(levels):.0f}; blocks a tenth under: {len(low)} {low[:8]}")
