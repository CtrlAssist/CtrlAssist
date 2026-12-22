"""Throwaway: a DualSense on USB given its headphones' volume alone by its ordinary output
report (0 to 7f, hex), and then a second and a half of its capture's loudness, to see a ring."""
import os, struct, subprocess, sys, time, wave
import rig
report = bytearray(48)
report[0], report[1], report[5] = 0x02, 0x10, int(sys.argv[1], 16)
fd = os.open(rig.raw_node(), os.O_WRONLY); os.write(fd, bytes(report)); os.close(fd)
found = rig.nodes()
take = os.path.join(rig.HERE, "ring.wav")
rec = subprocess.Popen(["pw-record", "--target", found["source"][1], "--rate", "48000", "--channels", "2", take], stderr=subprocess.DEVNULL)
time.sleep(1.5); rec.send_signal(2); rec.wait()
with wave.open(take, "rb") as w:
    n = w.getnframes(); x = [abs(v) for v in struct.unpack("<%dh" % (n * 2), w.readframes(n))[0::2]]
print(f"headphones {sys.argv[1]}: capture mean {sum(x) // max(len(x), 1)}, peak {max(x) if x else 0}", "RINGING" if x and sum(x) // len(x) > 2500 else "")
