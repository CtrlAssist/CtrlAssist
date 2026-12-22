"""Throwaway: when a click crossed the USB wire to a DualSense and when it came back, from
a capture of the pad's bus by usbmon (a pcap of linktype 220, as tcpdump writes).

Only the pad's packets are read, by its device number, and nothing of them is kept but
the two times. An isochronous transfer carries a packet a millisecond or a microframe;
its completion is stamped by the kernel, so a packet's own time is reckoned back from it
by the packets after it. Out, the click is the first loud sample of the first two of
the four channels; in, the first loud sample of the left of two.

Args: the pcap, the pad's device number."""
import struct, sys

path, pad = sys.argv[1], int(sys.argv[2])
data = open(path, "rb").read()
magic = struct.unpack("<I", data[:4])[0]
nano = magic == 0xA1B23C4D
assert magic in (0xA1B2C3D4, 0xA1B23C4D), hex(magic)
assert struct.unpack("<I", data[20:24])[0] == 220, "not usbmon's mmapped header"

at, submitted, events = 24, {}, []
while at + 16 <= len(data):
    _, _, caplen, _ = struct.unpack("<IIII", data[at:at + 16])
    pkt = data[at + 16:at + 16 + caplen]
    at += 16 + caplen
    if len(pkt) < 64:
        continue
    urb, kind, xfer, ep, dev = struct.unpack("<QBBBB", pkt[:12])
    if dev != pad or xfer != 0:
        continue  # another device's, or not isochronous: not looked at
    sec, usec = struct.unpack("<qi", pkt[16:28])
    datalen = struct.unpack("<I", pkt[36:40])[0]
    interval, _, _, ndesc = struct.unpack("<iiII", pkt[48:64])
    descs = [struct.unpack("<iII", pkt[64 + 16 * i:76 + 16 * i]) for i in range(ndesc)]
    body = pkt[64 + 16 * ndesc:]
    stamp = sec + usec / 1e6
    if kind == ord("S") and not ep & 0x80:
        submitted[urb] = (descs, body, stamp)
    elif kind == ord("C"):
        if ep & 0x80:
            events.append(("in", ep, stamp, interval, descs, body, None))
        elif urb in submitted:
            d, b, s = submitted.pop(urb)
            events.append(("out", ep, stamp, interval, d, b, s))

def packets(direction, width):
    """Each packet's samples of the first channel, with the time its last frame crossed."""
    for kind, ep, stamp, interval, descs, body, sub in events:
        if kind != direction:
            continue
        # A full-speed interval is in frames of a millisecond; a high-speed one in microframes.
        step = 0.001 if interval >= 1 and len(descs) and descs[0][2] > 100 else 0.000125 * max(interval, 1)
        for i, (_, offset, length) in enumerate(descs):
            raw = body[offset:offset + length]
            n = len(raw) // (2 * width)
            if n:
                first = struct.unpack("<%dh" % (n * width), raw[:n * width * 2])[0::width]
                yield stamp - (len(descs) - 1 - i) * step, first, ep, sub, len(descs), step

def click(direction, width):
    got = list(packets(direction, width))
    if not got:
        return None
    top = max((max(abs(v) for v in f) for _, f, *_ in got), default=0)
    for when, first, ep, sub, n, step in got:
        for i, v in enumerate(first):
            if abs(v) > top / 4 and top > 500:
                # The packet ends at `when`; this sample is that many frames before its end.
                return dict(time=when - (len(first) - 1 - i) / 48000, peak=top, ep=ep, urb=n, step=step,
                            queued=None if sub is None else when - sub, packets=len(got))
    return dict(time=None, peak=top, packets=len(got))

out, back = click("out", 4), click("in", 2)
print("out:", out)
print("in: ", back)
if out and back and out.get("time") and back.get("time"):
    print(f"the click came back on the wire {(back['time'] - out['time']) * 1000:.2f} ms after it went out")
