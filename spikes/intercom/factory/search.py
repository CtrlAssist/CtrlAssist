"""Throwaway: every place of the factory's audio path selector with every value, a place at a time.

A nothing in a place leaves it as it was, and nothing but reconnecting the pad puts its
table back, so each place is swept whole: for each value (1 to 255) the path is sent with
that place alone set, a click is played to the pad and its capture recorded, and what was
heard is written down. A place holds one value, so within a place nothing builds up. At a
place's end the values that heard the pad as it was at rest are listed, the lowest of them
is sent to leave the place so, and the pad is checked to be at rest before the next place.

Stops if the pad refuses a report, if no value of a place hears the pad at rest (it then
wants reconnecting), or if its capture holds something loud that wasn't played, the tone
being switched off first.

Args: the raw node, the capture node's name, the playback node's name, the results file,
the first place and the last (0 to 19). Only the path selector (06 04) and the tone's off
(06 02 00) are ever sent."""
import fcntl, os, struct, subprocess, sys, time, wave

node, source, sink, results, first, last = sys.argv[1], sys.argv[2], sys.argv[3], sys.argv[4], int(sys.argv[5]), int(sys.argv[6])
here = os.path.dirname(os.path.abspath(__file__))
RATE = 48000
TO = int(os.environ.get("TO", "255"))  # a lower last value, for a short trial
VALUES = [int(v, 16) for v in os.environ["VALUES"].split()] if os.environ.get("VALUES") else list(range(1, TO + 1))  # or only these

def feature(body):
    report = bytearray(64)
    report[0] = 0x80
    report[1:1 + len(body)] = body
    fd = os.open(node, os.O_RDWR)
    try:
        fcntl.ioctl(fd, 0xC0004806 | (64 << 16), report)
    finally:
        os.close(fd)

def click_file():
    path = os.path.join(here, "short.wav")
    frames = [0] * (RATE * 6 // 10)
    for i in range(48):
        frames[RATE // 5 + i] = 24000 if (i // 6) % 2 == 0 else -24000
    with wave.open(path, "wb") as w:
        w.setnchannels(2); w.setsampwidth(2); w.setframerate(RATE)
        w.writeframes(b"".join(struct.pack("<hh", s, s) for s in frames))
    return path

CLICK = click_file()

def measure():
    take = os.path.join(here, "try.wav")
    rec = subprocess.Popen(["pw-record", "--target", source, "--rate", str(RATE), "--channels", "2", take], stderr=subprocess.DEVNULL)
    time.sleep(0.25)
    subprocess.run(["pw-play", "--target", sink, CLICK], stderr=subprocess.DEVNULL)
    time.sleep(0.1)
    rec.send_signal(2)
    rec.wait()
    with wave.open(take, "rb") as w:
        n = w.getnframes()
        data = struct.unpack("<%dh" % (n * 2), w.readframes(n))
    heard = []
    for c in (0, 1):
        x = [abs(v) for v in data[c::2]]
        if not x:
            heard.append(dict(kind="none", peak=0, onset=None, again=[], mean=0)); continue
        peak, mean = max(x), sum(x) // len(x)
        zeros = sum(1 for v in x if v == 0) * 100 // len(x)
        kind = "copy" if peak > 20000 and zeros > 90 else "mic" if peak > 300 else "zero" if zeros > 98 else "quiet"
        onset, again = None, []
        if peak > 300:
            onset = next(i for i, v in enumerate(x) if v > peak / 4)
            floor = sorted(x)[len(x) // 2]
            gate, i = max(peak / 20, floor * 8, 20), onset + 480   # from 10 ms after, past the click's own ringing
            while i < len(x) and len(again) < 4:
                if x[i] >= gate:
                    again.append(round((i - onset) * 1000 / RATE, 1))
                    i += 480
                else:
                    i += 1
        heard.append(dict(kind=kind, peak=peak, onset=onset, again=again, mean=mean))
    left, right = heard
    lag = None if left["onset"] is None or right["onset"] is None else round((right["onset"] - left["onset"]) * 1000 / RATE, 1)
    return dict(left=left, right=right, lag=lag)

def text(m):
    part = lambda h: f"{h['kind']} {h['peak']}" + (f" again {h['again']}" if h["again"] else "")
    return f"left {part(m['left'])} | right {part(m['right'])} | right after left {m['lag']}"

def at_rest(m, rest):
    for side in ("left", "right"):
        h, r = m[side], rest[side]
        if h["kind"] != r["kind"] or h["again"] != r["again"] or not 0.75 < h["peak"] / max(r["peak"], 1) < 1.33:
            return False
    return m["lag"] is not None and rest["lag"] is not None and abs(m["lag"] - rest["lag"]) <= 0.5

out = open(results, "a")
def say(line):
    out.write(line + "\n"); out.flush()

def stop(why):
    say(f"# STOPPED: {why}"); sys.exit(1)

rest, again = measure(), measure()
say(f"# {time.strftime('%F %T')} places {first} to {last}, {len(VALUES)} values from {VALUES[0]:02x} to {VALUES[-1]:02x}; at rest: {text(rest)}")
if rest["left"]["kind"] != "mic" or rest["right"]["kind"] != "mic" or not at_rest(again, rest):
    stop(f"the pad isn't steadily its microphone at rest: {text(again)}")
for place in range(first, last + 1):
    resting = []
    for value in VALUES:
        path = bytes(value if at == place else 0 for at in range(20))
        try:
            feature(b"\x06\x04" + path)
        except OSError as error:
            stop(f"place {place} value {value:02x} refused: {error}")
        heard = measure()
        same = at_rest(heard, rest)
        if same:
            resting.append(value)
        say(f"{place}\t0x{value:02x}\t{'rest' if same else 'OTHER'}\t{text(heard)}")
        if max(heard["left"]["mean"], heard["right"]["mean"]) > 3000 and heard["left"]["kind"] != "copy" and heard["right"]["kind"] != "copy":
            try:
                feature(b"\x06\x02\x00\x01\x00")
            except OSError:
                pass
            stop(f"place {place} value {value:02x}: something loud in the capture that wasn't played")
    if not resting:
        stop(f"no value of place {place} hears the pad at rest: it wants reconnecting before any more")
    feature(b"\x06\x04" + bytes(resting[0] if at == place else 0 for at in range(20)))
    check = measure()
    shown = " ".join(f"{v:02x}" for v in resting) if len(resting) < 40 else f"{len(resting)} of them, the lowest {resting[0]:02x}"
    say(f"# place {place}: at rest with {shown}; left at {resting[0]:02x}: {text(check)}")
    if not at_rest(check, rest):
        stop(f"place {place} left at {resting[0]:02x} isn't at rest after all: it wants reconnecting")
say(f"# {time.strftime('%F %T')} done")
