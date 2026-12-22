"""Throwaway: what the tries from a pad just restarted share.

A DualSense on USB is restarted by the system's reset among the factory's test commands
(feature report 0x80, `01 01`, what dualshock-tools sends to reboot a pad), which was seen
on 2026-12-21 to put its table of audio routes back as unplugging it does. The pad's raw
node, its sound card and its PipeWire nodes are waited for, the card turned up and the
desktop's volumes for it set to their full. Needs amixer, wpctl, pw-dump, pw-play and
pw-record on the path, and the kernel's `powerz` driver for a tester in the pad's cable."""
import fcntl, glob, json, os, struct, subprocess, time, wave

HERE = os.path.dirname(os.path.abspath(__file__))
RATE = 48000

class Stop(Exception):
    pass

def raw_node():
    for path in glob.glob("/sys/class/hidraw/*"):
        try:
            if "0CE6" in open(path + "/device/uevent").read():
                return "/dev/" + os.path.basename(path)
        except OSError:
            pass
    return None

def card():
    for line in open("/proc/asound/cards"):
        if "USB-Audio" in line and "DualSense" in line:
            return line.split()[0]
    return None

def nodes():
    try:
        dump = json.loads(subprocess.run(["pw-dump"], capture_output=True, text=True).stdout)
    except ValueError:
        return {}
    found = {}
    for item in dump:
        props = (item.get("info") or {}).get("props") or {}
        name = props.get("node.name", "")
        if item.get("type") == "PipeWire:Interface:Node" and "DualSense" in name and name.startswith("alsa_"):
            # The serial tells a node from the one before it: PipeWire gives an id out again.
            found["source" if name.startswith("alsa_input") else "sink"] = (item["id"], name, props.get("object.serial"))
    return found

def tester():
    for path in glob.glob("/sys/class/hwmon/hwmon*"):
        try:
            if open(path + "/name").read().strip() == "powerz":
                return int(open(path + "/in0_input").read()), int(open(path + "/curr1_input").read())
        except OSError:
            pass
    return None

def feature(body):
    report = bytearray(64)
    report[0] = 0x80
    report[1:1 + len(body)] = body
    fd = os.open(raw_node(), os.O_RDWR)
    try:
        fcntl.ioctl(fd, 0xC0004806 | (64 << 16), report)
    finally:
        os.close(fd)

def path(text):
    """A path from `04,00,06`: its bytes in hex, the rest nothing."""
    body = bytes(int(b, 16) for b in text.split(","))
    if len(body) > 20:
        raise ValueError(text)
    return body + bytes(20 - len(body))

def send_path(body):
    feature(b"\x06\x04" + body)

def tone_off():
    feature(b"\x06\x02\x00\x01\x00")

def devnum():
    for path in glob.glob("/sys/bus/usb/devices/*/idProduct"):
        try:
            if open(path).read().strip() == "0ce6":
                return open(os.path.dirname(path) + "/devnum").read().strip()
        except OSError:
            pass
    return None

def ready(old=frozenset()):
    """Waits for the pad's raw node, card and PipeWire nodes (others than `old`), and sets its volumes. A minute at most."""
    began = time.monotonic()
    until = began + 60
    while time.monotonic() < until:
        if card() and raw_node() is None and time.monotonic() - began > 15:
            raise Stop("the pad came back without its controller interface: it wants unplugging, and nothing more is sent")
        found = nodes()
        if raw_node() and card() and len(found) == 2 and not {node[2] for node in found.values()} & old:
            # No pause to settle: the pad is waited for to find its headset, whose microphone it
            # takes some 0.6 s after it is back, and each volume is set and read back until it holds.
            jacks = subprocess.run(["amixer", "-c", card(), "cget", "iface=CARD,name=Headset Mic Jack"], capture_output=True, text=True).stdout
            if "values=on" not in jacks:
                time.sleep(0.02); continue
            subprocess.run(["amixer", "-c", card(), "cset", "numid=4", "100"], capture_output=True)
            if "values=100" not in subprocess.run(["amixer", "-c", card(), "cget", "numid=4"], capture_output=True, text=True).stdout:
                time.sleep(0.05); continue
            held = True
            for ident, _, _ in found.values():
                subprocess.run(["wpctl", "set-volume", str(ident), "1.0"], capture_output=True)
                held = held and "1.00" in subprocess.run(["wpctl", "get-volume", str(ident)], capture_output=True, text=True).stdout
            if held:
                live(found)
                return found
        time.sleep(0.05)
    raise Stop("the pad didn't come back within a minute")

def live(found):
    """Reads the pad's capture as it comes until a sample of it isn't nothing: the pad gives
    exact silence for a moment after it finds a headset's microphone."""
    rec = subprocess.Popen(["pw-record", "--target", found["source"][1], "--rate", str(RATE), "--channels", "2", "--latency", "10ms", "--raw", "-"],
                           stdout=subprocess.PIPE, stderr=subprocess.DEVNULL)
    try:
        while True:
            block = rec.stdout.read(960)
            if not block:
                raise Stop("the pad's capture ended as it was read")
            if any(block):
                return
    finally:
        rec.send_signal(2); rec.stdout.close(); rec.wait()

def settle():
    """Waits for PipeWire to have closed the pad's card: no request to its sound interfaces
    in flight when it is restarted. A restart sent as a recording ended left the pad on the
    bus without its controller interface on 2026-12-21, answering nothing until unplugged."""
    until = time.monotonic() + 30
    while time.monotonic() < until:
        try:
            dump = json.loads(subprocess.run(["pw-dump"], capture_output=True, text=True).stdout)
        except ValueError:
            dump = []
        pad = [item for item in dump
               if item.get("type") == "PipeWire:Interface:Node" and "DualSense" in ((item.get("info") or {}).get("props") or {}).get("node.name", "")]
        if all((item.get("info") or {}).get("state") == "suspended" for item in pad):
            return
        for item in pad:  # told to close now, where PipeWire would wait out its idle seconds first
            if (item.get("info") or {}).get("state") == "idle":
                subprocess.run(["pw-cli", "send-command", str(item["id"]), "Suspend", "{}"], capture_output=True)
        time.sleep(0.02)
    raise Stop("the pad's card was still open after half a minute")

def restart():
    settle()
    was, old = devnum(), frozenset(node[2] for node in nodes().values())
    if raw_node():
        try:
            feature(b"\x01\x01")
        except OSError:
            pass  # the pad goes mid-answer
    until = time.monotonic() + 20
    while time.monotonic() < until and devnum() in (was, None):
        time.sleep(0.05)
    if devnum() in (was, None):
        raise Stop("the pad didn't restart")
    return ready(old)

def click_file():
    name = os.path.join(HERE, "short.wav")
    frames = [0] * (RATE * 6 // 10)
    for i in range(48):
        frames[RATE // 5 + i] = 24000 if (i // 6) % 2 == 0 else -24000
    with wave.open(name, "wb") as w:
        w.setnchannels(2); w.setsampwidth(2); w.setframerate(RATE)
        w.writeframes(b"".join(struct.pack("<hh", s, s) for s in frames))
    return name

CLICK = click_file()

def recording():
    try:
        dump = json.loads(subprocess.run(["pw-dump"], capture_output=True, text=True).stdout)
    except ValueError:
        return False
    return any(item.get("type") == "PipeWire:Interface:Node" and (item.get("info") or {}).get("state") == "running"
               and ((item.get("info") or {}).get("props") or {}).get("application.name") == "pw-record" for item in dump)

def measure(found):
    take = os.path.join(HERE, "try.wav")
    rec = subprocess.Popen(["pw-record", "--target", found["source"][1], "--rate", str(RATE), "--channels", "2", take], stderr=subprocess.DEVNULL)
    while not recording():  # the recorder is in the graph and running before the click is played
        time.sleep(0.02)
    subprocess.run(["pw-play", "--target", found["sink"][1], CLICK], stderr=subprocess.DEVNULL)
    time.sleep(0.1)  # the take runs on past the click file by this much: the pad gives its microphone some 110 ms late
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
            gate, i = max(peak / 20, floor * 8, 20), onset + 384   # from 8 ms after, past the click's own ringing
            while i < len(x) and len(again) < 4:
                if x[i] >= gate and max(x[i - 72:i - 24]) < gate / 2:  # an arrival, not a tail still dying away
                    again.append(round((i - onset) * 1000 / RATE, 1))
                    i += 384
                else:
                    i += 1
        heard.append(dict(kind=kind, peak=peak, onset=onset, again=again, mean=mean))
    left, right = heard
    lag = None if left["onset"] is None or right["onset"] is None else round((right["onset"] - left["onset"]) * 1000 / RATE, 1)
    return dict(left=left, right=right, lag=lag)

def text(m):
    part = lambda h: f"{h['kind']} {h['peak']}" + (f" again {h['again']}" if h["again"] else "")
    return f"left {part(m['left'])} | right {part(m['right'])} | right after left {m['lag']}"

def fresh(m, rest=None):
    """Whether a click was heard as a pad just started hears it: its microphone in both channels, together, once."""
    for side in ("left", "right"):
        h = m[side]
        if h["kind"] != "mic" or h["again"]:
            return False
        if rest and not 0.75 < h["peak"] / max(rest[side]["peak"], 1) < 1.33:
            return False
    return m["lag"] is not None and abs(m["lag"]) <= 0.5

def loud(m):
    """Something loud over the whole take, or a click that keeps coming round: a ring."""
    if "copy" in (m["left"]["kind"], m["right"]["kind"]):
        return False
    return (max(m["left"]["mean"], m["right"]["mean"]) > 1500 or max(len(m["left"]["again"]), len(m["right"]["again"])) >= 4
            or max(m["left"]["peak"], m["right"]["peak"]) > 9000)  # the click itself is heard at some 3300 in the earcups
