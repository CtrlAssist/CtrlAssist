"""Throwaway: breaks in a tone played to a DualSense through PipeWire, read from the USB
packets themselves, so that no second card's clock is in it.

`40` in the ninth place makes the pad's left capture channel a copy of what it plays,
taken after its own buffer. A 960 Hz tone (50 samples a cycle, so that a packet of 48
lost or added shows) is played for the seconds given while usbmon captures the pad's bus;
only the pad's isochronous packets are read and the file is removed. In what went out and
in what came back, each sample is set against the one a cycle before: a jump is a break.
What went out is the host's doing alone; what came back has the pad's in it too. The
lag of the copy behind what went out, at the start and at the end, is the pad's own delay.

With `duplex`, level-probe's loop runs too at a level of nothing, the pad's capture and
playback one driver's. The pad's playback node is paused and started the times given first.

Args: `play` or `duplex`, the pairs, the seconds."""
import math, os, signal, struct, subprocess, sys, time, wave
import rig

RATE, SCRATCH = 48000, os.environ["SCRATCH"]
mode, pairs, seconds = sys.argv[1], int(sys.argv[2]), int(sys.argv[3])
run = lambda *a: subprocess.run(a, capture_output=True, text=True).stdout
found = rig.nodes(); sink, source = found["sink"], found["source"]
subprocess.run(["amixer", "-c", rig.card(), "cset", "numid=4", "100"], capture_output=True)
for node in (sink, source):
    run("wpctl", "set-volume", str(node[0]), "1.0")
tone = os.path.join(SCRATCH, "tone.wav")
with wave.open(tone, "wb") as w:
    w.setnchannels(2); w.setsampwidth(2); w.setframerate(RATE)
    w.writeframes(b"".join(struct.pack("<hh", s, s) for s in (int(8000 * math.sin(2 * math.pi * 960 * i / RATE)) for i in range(RATE * seconds))))
rig.send_path(rig.path("00,00,00,00,00,00,00,00,40"))
rig.settle()
keep = subprocess.Popen(["pw-cat", "--playback", "--raw", "--format", "s16", "--rate", "48000", "--channels", "2", "--latency", "64", "--target", sink[1], "/dev/zero"], stderr=subprocess.DEVNULL)
hold = subprocess.Popen(["pw-cat", "--record", "--raw", "--format", "s16", "--rate", "48000", "--channels", "2", "--latency", "64", "--target", source[1], "/dev/null"], stderr=subprocess.DEVNULL)
probe = None
if mode == "duplex":
    probe = subprocess.Popen([os.path.join(rig.HERE, "../level-probe/target/debug/level-probe"), "Audio/Sink/Internal", "64"], stdin=subprocess.PIPE, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, env=dict(os.environ, PROBE_SOURCE="DualSense", PROBE_SINK="DualSense"))
    time.sleep(2); probe.stdin.write(b"0\n"); probe.stdin.flush()
time.sleep(1.5)
def errors():
    top = run("pw-top", "-b", "-n", "2").splitlines()
    return [line.split()[8] for line in top[len(top) // 2:] if "DualSense" in line and line.split()[0] == "R"]
for _ in range(pairs):
    run("pw-cli", "send-command", str(sink[0]), "Pause", "{}"); run("pw-cli", "send-command", str(sink[0]), "Start", "{}")
time.sleep(0.5)
e0 = errors()
pcap = os.path.join(SCRATCH, "wirepops.pcap")
cap = subprocess.Popen(["tcpdump", "-i", "usbmon1", "-s", "0", "-B", "65536", "-w", pcap], stderr=subprocess.PIPE)
time.sleep(1)
if mode == "bare":
    keep.terminate(); hold.terminate(); keep.wait(); hold.wait(); rig.settle()
    four = os.path.join(SCRATCH, "tone4.wav")
    with wave.open(tone, "rb") as r, wave.open(four, "wb") as w:
        w.setnchannels(4); w.setsampwidth(2); w.setframerate(RATE)
        w.writeframes(b"".join(r.readframes(1) + b"\0\0\0\0" for _ in range(r.getnframes())))
    subprocess.run(["aplay", "-q", "-D", f"hw:{rig.card()},0", "--buffer-size=1024", four], stderr=subprocess.DEVNULL)
else:
    subprocess.run(["pw-play", "--latency", "64", "--target", sink[1], tone], stderr=subprocess.DEVNULL)
time.sleep(0.5)
cap.send_signal(signal.SIGINT); said = cap.communicate()[1].decode()
e1 = errors()
keep.terminate(); hold.terminate()
if probe:
    probe.stdin.write(b"q\n"); probe.stdin.flush(); probe.wait()

dev = int(rig.devnum())
out, back, sub, gaps = [], [], {}, {"out": [], "in": []}
last = {"out": None, "in": None}
with open(pcap, "rb") as f:
    f.read(24)
    while True:
        head = f.read(16)
        if len(head) < 16:
            break
        caplen = struct.unpack("<I", head[8:12])[0]
        pkt = f.read(caplen)
        if len(pkt) < 64 or pkt[11] != dev or pkt[9] != 0:
            continue  # another device's, or not isochronous: not looked at
        urb, kind = struct.unpack("<QB", pkt[:9]); inward = bool(pkt[10] & 0x80)
        sec, usec = struct.unpack("<qi", pkt[16:28]); ndesc = struct.unpack("<I", pkt[60:64])[0]
        descs = [struct.unpack("<iII", pkt[64 + 16 * i:76 + 16 * i]) for i in range(ndesc)]
        body = pkt[64 + 16 * ndesc:]
        if kind == ord("S") and not inward:
            sub[urb] = (descs, body)
        elif kind == ord("C"):
            way = "in" if inward else "out"
            stamp = sec + usec / 1e6
            if last[way] is not None and stamp - last[way] > ndesc * 0.001 + 0.003:
                gaps[way].append(round((stamp - last[way]) * 1000, 1))
            last[way] = stamp
            if inward:
                for _, off, length in descs:
                    n = length // 4
                    back.append((stamp, struct.unpack("<%dh" % (n * 2), body[off:off + n * 4])[0::2]))
            elif urb in sub:
                d, b = sub.pop(urb)
                for _, off, length in d:
                    n = length // 8
                    out.append((stamp, struct.unpack("<%dh" % (n * 4), b[off:off + n * 8])[0::4]))
os.remove(pcap)

def read(chunks):
    """The stream's samples in order, the time each chunk completed, the breaks in the tone and the silences in it."""
    x, when = [], []
    for stamp, samples in chunks:
        when.append((len(x), stamp)); x.extend(samples)
    top = max((abs(v) for v in x), default=0)
    loud = [i for i in range(0, len(x), 480) if max(abs(v) for v in x[i:i + 480] or [0]) > top / 2]
    if not loud:
        return dict(n=len(x), top=top, jumps=[], start=None, end=None)
    a, b = loud[0] + RATE // 2, loud[-1] - RATE // 2
    jumps, prev = [], -RATE
    for i in range(a, b):
        if abs(x[i] - x[i - 50]) > top * 0.3 and i - prev > RATE // 50:
            jumps.append(round((i - a) / RATE, 2)); prev = i
    def slip(i):
        best = min(range(-24, 25), key=lambda k: sum(abs(x[i + 60 + j] - x[i - 60 + j + k]) for j in range(100)))
        return (best + 20) % 50 - 20  # the tone repeats every 50; 120 samples lie between the two windows
    sizes = [slip(int(t * RATE) + a) for t in jumps[:40]]
    def at(i):
        k = max(j for j, (index, _) in enumerate(when) if index <= i)
        index, stamp = when[k]
        size = (when[k + 1][0] if k + 1 < len(when) else len(x)) - index
        return stamp - (size - 1 - (i - index)) / RATE
    edge = lambda rng: next(i for i in rng if abs(x[i]) > top / 4)
    first = edge(range(loud[0], loud[0] + 960)); final = next(i for i in range(min(loud[-1] + 479, len(x) - 1), loud[-1] - 960, -1) if abs(x[i]) > top / 4)
    return dict(n=len(x), top=top, jumps=jumps, start=at(first), end=at(final), sizes=sizes)
o, b = read(out), read(back)
lag = lambda k: "?" if None in (o[k], b[k]) else f"{(b[k] - o[k]) * 1000:.1f}"
dropped = [line for line in said.splitlines() if "dropped by kernel" in line]
print(f"{mode}, {pairs} pairs, {seconds} s: out {len(o['jumps'])} breaks {o['jumps'][:8]}, samples slipped {sorted(set(o.get('sizes', [])))} | back {len(b['jumps'])} breaks {b['jumps'][:8]} | the copy behind what went out {lag('start')} ms at the start, {lag('end')} at the end | gaps out {gaps['out'][:5]}, in {gaps['in'][:5]} | errors {e0} -> {e1} | {dropped[0].strip() if dropped else ''}")
