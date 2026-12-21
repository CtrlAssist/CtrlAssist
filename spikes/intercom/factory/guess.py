"""Throwaway: the factory's audio path selector tried one byte at a time, low values.

Writes clicks.wav, a click each second; sends a path each second, half a second before
its click, with the tone never switched on; and says which path each second had. Run
beside `pw-play clicks.wav` to the pad and a recording of its microphone held against
an earcup: a path from the microphone to the headphones would have a click heard twice.
Args: the pad's raw node, then `write` to only write clicks.wav, or `send`."""
import fcntl, os, struct, sys, time, wave
paths = [bytes(20)] + [bytes([value if at == place else 0 for at in range(20)]) for place in range(20) for value in range(1, 9)]
paths.append(bytes([0, 0, 0, 0, 4, 0, 6, 0] + [0] * 12))  # left as the tester leaves it, for the headphones
if sys.argv[2] == "write":
    rate = 48000
    frames = [0] * (rate * (len(paths) + 1))
    for k in range(len(paths)):
        for i in range(48):
            frames[rate * k + rate // 2 + i] = 24000 if (i // 6) % 2 == 0 else -24000
    with wave.open("clicks.wav", "wb") as w:
        w.setnchannels(2); w.setsampwidth(2); w.setframerate(rate)
        w.writeframes(b"".join(struct.pack("<hh", s, s) for s in frames))
    sys.exit()
fd = os.open(sys.argv[1], os.O_RDWR)
start = time.monotonic()
for k, path in enumerate(paths):
    time.sleep(max(0, start + k - time.monotonic()))
    report = bytearray(64)
    report[0:3] = b"\x80\x06\x04"
    report[3:23] = path
    try:
        fcntl.ioctl(fd, 0xC0004806 | (64 << 16), report)
        print(k, path.hex(" "), flush=True)
    except OSError as error:
        print(k, path.hex(" "), "refused:", error, flush=True)
