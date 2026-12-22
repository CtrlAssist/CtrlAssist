"""Throwaway: a DualSense's feature report 0x21, "set audio control" by the controllers
wiki: a target (1 the speaker, 3 the microphone, others unknown), a volume, two bytes more.

With no argument it is read (a GET, which changes nothing) and printed. With `set` and up
to four hex bytes it is written, the rest nothing. USB only."""
import fcntl, os, sys
import rig
fd = os.open(rig.raw_node(), os.O_RDWR)
if sys.argv[1:2] == ["set"]:
    report = bytearray(5)
    report[0] = 0x21
    body = bytes(int(b, 16) for b in sys.argv[2:6])
    report[1:1 + len(body)] = body
    fcntl.ioctl(fd, 0xC0004806 | (len(report) << 16), report)      # HIDIOCSFEATURE
    print("set", bytes(report).hex(" "))
for size in (5, 64):
    answer = bytearray(size)
    answer[0] = 0x21
    try:
        n = fcntl.ioctl(fd, 0xC0004807 | (len(answer) << 16), answer)  # HIDIOCGFEATURE
        print(f"get, {size} asked, {n} given:", bytes(answer[:max(n, 0)]).hex(" "))
    except OSError as error:
        print(f"get, {size} asked: no answer:", error)
os.close(fd)
