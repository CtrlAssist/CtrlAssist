"""Throwaway: whether a tone played to a DualSense through PipeWire breaks up, with the
pad's own buffer full or stepped down, by wire and on the USB wire.

The splitter in the pad's jack, its headphones to the motherboard's line input. A silence
is kept playing to the pad so its stream is one stream throughout; with `duplex`,
level-probe's loop runs too at a level of nothing, the pad's capture and playback one
driver's as when the maintainer listened. The pad's playback node is then paused and
started the number of times given, a click is timed from the graph to the jack, a tone
is played for the seconds given, and the click is timed again. Counted: the tone's
10 ms blocks a tenth under its level at the jack, its jumps of phase (a sample against
the one a cycle before; the tone is 960 Hz, 50 samples a cycle, so that a packet of 48 lost or
added shows), the gaps over 3 ms between the pad's packets each way (usbmon,
headers only, the pad's alone), and PipeWire's errors on the pad's nodes.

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
run("pactl", "set-source-port", "alsa_input.pci-0000_00_1f.3.analog-stereo", "analog-input-linein"); run("wpctl", "set-volume", "66", "0.1")
tone = os.path.join(SCRATCH, "tone.wav")
with wave.open(tone, "wb") as w:
    w.setnchannels(2); w.setsampwidth(2); w.setframerate(RATE)
    w.writeframes(b"".join(struct.pack("<hh", s, s) for s in (int(3000 * math.sin(2 * math.pi * 960 * i / RATE)) for i in range(RATE * seconds))))
rig.settle()
keep = subprocess.Popen(["pw-cat", "--playback", "--raw", "--format", "s16", "--rate", "48000", "--channels", "2", "--latency", "64", "--target", sink[1], "/dev/zero"], stderr=subprocess.DEVNULL)
probe = None
if mode == "duplex":
    probe = subprocess.Popen([os.path.join(rig.HERE, "../level-probe/target/debug/level-probe"), "Audio/Sink/Internal", "64"], stdin=subprocess.PIPE, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, env=dict(os.environ, PROBE_SOURCE="DualSense", PROBE_SINK="DualSense"))
    time.sleep(2); probe.stdin.write(b"0\n"); probe.stdin.flush()
time.sleep(1.5)
def leg():
    out = run(os.path.join(rig.HERE, "../delay/leg.sh"), "DualSense", "pci-0000_00_1f", "1", "64").strip().splitlines()[-1]
    return out.split("right ")[-1].split(" ms")[0] if "right" in out else out[:40]
def errors():
    top = run("pw-top", "-b", "-n", "2").splitlines()
    return [line.split()[8] for line in top[len(top) // 2:] if "DualSense" in line and line.split()[0] == "R"]
for _ in range(pairs):
    run("pw-cli", "send-command", str(sink[0]), "Pause", "{}"); run("pw-cli", "send-command", str(sink[0]), "Start", "{}")
time.sleep(0.5)
queued = lambda: run("grep", "-E", "^delay", f"/proc/asound/card{rig.card()}/pcm0p/sub0/status").split(":")[-1].strip()
before, e0, q0 = leg(), errors(), queued()
pcap, take = os.path.join(SCRATCH, "pops.pcap"), os.path.join(SCRATCH, "pops.wav")
cap = subprocess.Popen(["tcpdump", "-i", "usbmon1", "-s", "128", "-w", pcap], stderr=subprocess.DEVNULL)
# The jack is recorded by arecord on the motherboard's card itself, by that card's own clock: as a node of
# the graph it follows another card's clock, and what PipeWire does to keep it in step read as jumps of the tone.
mobo = [n for n in __import__("json").loads(run("pw-dump")) if n.get("info", {}).get("props", {}).get("node.name") == "alsa_input.pci-0000_00_1f.3.analog-stereo"][0]["id"]
state = lambda: [n for n in __import__("json").loads(run("pw-dump")) if n.get("id") == mobo][0]["info"]["state"]
while state() != "suspended":
    run("pw-cli", "send-command", str(mobo), "Suspend", "{}"); time.sleep(0.1)
rec = subprocess.Popen(["arecord", "-q", "-D", "hw:0,0", "-f", "S16_LE", "-c", "2", "-r", str(RATE), take], stderr=subprocess.DEVNULL)
time.sleep(1)
subprocess.run(["pw-play", "--latency", "64", "--target", sink[1], tone], stderr=subprocess.DEVNULL)
time.sleep(0.5)
rec.send_signal(signal.SIGINT); rec.wait(); cap.send_signal(signal.SIGINT); cap.wait()
q1 = queued(); after, e1 = leg(), errors()
keep.terminate()
if probe:
    probe.stdin.write(b"q\n"); probe.stdin.flush(); probe.wait()

dev = int(rig.devnum())
data = open(pcap, "rb").read(); os.remove(pcap)
at, times = 24, {False: [], True: []}
while at + 16 <= len(data):
    caplen = struct.unpack("<I", data[at + 8:at + 12])[0]
    pkt = data[at + 16:at + 16 + caplen]; at += 16 + caplen
    if len(pkt) < 64 or pkt[11] != dev or pkt[9] != 0 or pkt[8] != ord("C"):
        continue  # another device's, not isochronous, or not a completion: not looked at
    sec, usec = struct.unpack("<qi", pkt[16:28])
    times[bool(pkt[10] & 0x80)].append((sec + usec / 1e6, struct.unpack("<I", pkt[60:64])[0]))
# A transfer carries a packet a millisecond, so one completes that many milliseconds after the last; more is a gap.
gaps = {inward: [round((b[0] - a[0]) * 1000, 1) for a, b in zip(t, t[1:]) if b[0] - a[0] > b[1] * 0.001 + 0.003] for inward, t in times.items()}
with wave.open(take, "rb") as w:
    n = w.getnframes(); left = struct.unpack("<%dh" % (n * 2), w.readframes(n))[0::2]
mag = [abs(v) for v in left]
block = RATE // 100
levels = [sum(mag[i:i + block]) / block for i in range(0, len(mag) - block, block)]
usual = sorted(levels)[len(levels) // 2]
on = [i for i, v in enumerate(levels) if v > usual / 2]
span = range((on[0] + 20) * block, (on[-1] - 20) * block)
low = sum(1 for i in range(on[0] + 20, on[-1] - 20) if levels[i] < usual * 0.9)
peak = usual * math.pi / 2
jumps, last = [], -RATE
for i in span:
    if abs(left[i] - left[i - 50]) > peak * 0.35 and i - last > RATE // 20:
        jumps.append(round((i - span[0]) / RATE, 2)); last = i
print(f"{mode}, {pairs} pairs, {seconds} s: click {before} ms before, {after} after | at the jack: {low} blocks low, {len(jumps)} jumps {jumps[:10]} | packet gaps out {len(gaps[False])} {gaps[False][:6]}, in {len(gaps[True])} {gaps[True][:6]} | errors {e0} -> {e1} | frames waiting {q0} -> {q1}")
