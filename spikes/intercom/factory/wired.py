"""Throwaway: tries of the factory's audio path selector with the pad's jack wired to a card.

A splitter in the pad's jack: its headphones to a motherboard card's line input, and that
card's line output to its microphone. So nothing goes by the air: a click played to the pad
is heard, if it reaches an ear, by the line input's left or right; a click played from the
line output goes into the pad's microphone, and is heard by the pad's capture, and by the
line input if the pad plays its microphone to an ear. Each try is from a pad restarted by
command (rig.restart). The click into the microphone is only played with WIRED_MIC=1: a pad
restarted by command was found not to take the line output for a microphone in its jack
(its `Headset Mic Jack` off, and no source hearing it), where one plugged in by hand did.

Reads tries as tries.py does (a name, a tab, paths parted by `;`) and writes for each what
the four channels heard of each click, with the tester's reading. Takes up where a results
file ends. Stops if the pad doesn't come back from a restart, isn't as just started after
two, or the tester reads a current or a voltage far from the day's.

Args: the tries' file, the results file."""
import os, struct, subprocess, sys, time, wave
import rig

PC_IN = "alsa_input.pci-0000_00_1f.3.analog-stereo"
PC_OUT = "alsa_output.pci-0000_00_1f.3.analog-stereo"

def heard(name):
    with wave.open(name, "rb") as w:
        n = w.getnframes()
        data = struct.unpack("<%dh" % (n * 2), w.readframes(n))
    out = []
    for c in (0, 1):
        x = [abs(v) for v in data[c::2]]
        x = x[4800:]  # past the start of a stream, which pops on a line input
        if not x:
            out.append(("none", 0, None)); continue
        peak = max(x)
        zeros = sum(1 for v in x if v == 0) * 100 // len(x)
        kind = "copy" if peak > 20000 and zeros > 90 else "heard" if peak > 150 else "zero" if zeros > 98 else "quiet"
        onset = next(i for i, v in enumerate(x) if v > peak / 4) if peak > 150 else None
        out.append((kind, peak, onset))
    return out

def click(found, to):
    """One click played to `to`, and what the line input and the pad's capture each heard."""
    ears, capture = os.path.join(rig.HERE, "ears.wav"), os.path.join(rig.HERE, "capture.wav")
    recs = [subprocess.Popen(["pw-record", "--target", target, "--rate", "48000", "--channels", "2", name], stderr=subprocess.DEVNULL)
            for target, name in ((PC_IN, ears), (found["source"][1], capture))]
    time.sleep(0.3)
    subprocess.run(["pw-play", "--target", to, rig.CLICK], stderr=subprocess.DEVNULL)
    time.sleep(0.1)
    for rec in recs:
        rec.send_signal(2)
    for rec in recs:
        rec.wait()
    return heard(ears), heard(capture)

MIC = os.environ.get("WIRED_MIC") == "1"  # the second click, into the microphone: only where the pad has found one in its jack

def probe(found):
    played = click(found, found["sink"][1])
    spoken = click(found, PC_OUT) if MIC else ([("unasked", 0, None)] * 2,) * 2
    return dict(played_ears=played[0], played_capture=played[1], spoken_ears=spoken[0], spoken_capture=spoken[1])

def part(pair):
    lag = "" if pair[0][2] is None or pair[1][2] is None else f" lag {(pair[1][2] - pair[0][2]) / 48:+.1f}"
    return " ".join(f"{kind} {peak}" for kind, peak, _ in pair) + lag

def text(m):
    return (f"played: ears {part(m['played_ears'])}; capture {part(m['played_capture'])} | "
            f"into the microphone: ears {part(m['spoken_ears'])}; capture {part(m['spoken_capture'])}")

def near(a, b):
    return 0.6 < a / max(b, 1) < 1.6

def fresh(m, rest=None):
    """As a pad just started: what is played in both ears and not captured, the microphone captured in both and in no ear."""
    ok = all(k == "heard" for k, _, _ in m["played_ears"]) and all(k != "copy" for k, _, _ in m["played_capture"])
    keys = ["played_ears"]
    if MIC:
        ok = ok and all(k == "heard" for k, _, _ in m["spoken_capture"]) and all(k != "heard" for k, _, _ in m["spoken_ears"])
        keys.append("spoken_capture")
    if ok and rest:
        ok = all(near(m[key][c][1], rest[key][c][1]) for key in keys for c in (0, 1))
    return ok

if __name__ == "__main__":
    tries = [line.rstrip("\n").split("\t") for line in open(sys.argv[1]) if line.strip() and not line.startswith("#")]
    try:
        done = {line.split("\t")[0] for line in open(sys.argv[2]) if not line.startswith("#")}
    except FileNotFoundError:
        done = set()
    out = open(sys.argv[2], "a")
    def say(line):
        out.write(line + "\n"); out.flush()
    def started(rest):
        for _ in (1, 2):
            found = rig.restart()
            m = probe(found)
            if fresh(m, rest):
                return found, m
        raise rig.Stop(f"the pad isn't as just started after two restarts: {text(m)}")
    try:
        found, rest = started(None)
        say(f"# {time.strftime('%F %T')} {len(tries)} tries, {len(done)} done before; just started: {text(rest)}; tester {rig.tester()}")
        for name, paths in tries:
            if name in done:
                continue
            found = rig.restart()
            for p in paths.split(";"):
                rig.send_path(rig.path(p))
                time.sleep(0.05)
            m = probe(found)
            reading = rig.tester()
            say(f"{name}\t{paths}\t{'as started' if fresh(m, rest) else 'OTHER'}\t{text(m)}\t{reading}")
            if reading and not (4600 < reading[0] < 5400 and 30 < abs(reading[1]) < 400):
                raise rig.Stop(f"{name}: the tester reads {reading[0]} mV and {reading[1]} mA")
            if len(done) % 1 == 0 and (tries.index([name, paths]) + 1) % 25 == 0:
                started(rest)  # every 25 tries, that a restart still leaves the pad as it started
        rig.restart()
        say(f"# {time.strftime('%F %T')} done")
    except rig.Stop as why:
        say(f"# STOPPED: {why}")
        sys.exit(1)
