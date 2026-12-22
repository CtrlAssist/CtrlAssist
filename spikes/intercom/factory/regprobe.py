"""Throwaway: one write of the codec's register by the factory's test command, all its bytes
nothing (`80 06 80` and zeros), the maintainer's word of 2026-12-22, to see whether the pad
takes a write at all where its read answers a placeholder. Prints the status report after,
the read's answer after, and a click heard before and after; restarts the pad at the end."""
import fcntl, os, time
import rig, regread

found = rig.restart()
before = rig.measure(found)
print("click before:", rig.text(before))
fd = os.open(rig.raw_node(), os.O_RDWR)
print("read before :", regread.ask(fd, 0x81, b"")[:12].hex(" "))
report = bytearray(64); report[0:3] = b"\x80\x06\x80"
fcntl.ioctl(fd, 0xC0004806 | (64 << 16), report)
began = time.monotonic(); seen = []
while time.monotonic() - began < 1.0:   # the tester's own bound for an answer
    s = regread.status(fd)
    if not seen or seen[-1] != s:
        seen.append(s)
for s in seen:
    print("status after the write:", s[:16].hex(" "))
print("read after  :", regread.ask(fd, 0x81, b"")[:12].hex(" "))
print("info after  :", regread.ask(fd, 0x03, b"")[:26].hex(" "))
os.close(fd)
after = rig.measure(found)
print("click after :", rig.text(after), "| tester", rig.tester())
found = rig.restart()
again = rig.measure(found)
print("after a restart:", rig.text(again), "| fresh:", rig.fresh(again, before), "| tester", rig.tester())
