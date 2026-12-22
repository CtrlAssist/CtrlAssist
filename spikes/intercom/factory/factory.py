"""Throwaway: one of the factory's test commands to a DualSense on USB, and its answer.

Args: the pad's raw node, then the command's bytes in hex after the report's number:
a device, an action, the action's bytes. Sent as feature report 0x80, 64 bytes, the
rest nothing; feature report 0x81 is then read and printed. Only the restart (01 01) and the audio device's
path selector (06 04) and tone (06 02) are let through."""
import fcntl, os, sys
node, body = sys.argv[1], bytes(int(b, 16) for b in sys.argv[2:])
restart = body == b"\x01\x01"  # the system's reset, exactly, as dualshock-tools sends to reboot a pad
if not restart and (body[:2] not in (b"\x06\x04", b"\x06\x02") or len(body) > 22):
    sys.exit("only the audio path selector, the tone, and the restart")
report = bytearray(64)
report[0] = 0x80
report[1:1 + len(body)] = body
fd = os.open(node, os.O_RDWR)
fcntl.ioctl(fd, 0xC0004806 | (len(report) << 16), report)      # HIDIOCSFEATURE
answer = bytearray(64)
answer[0] = 0x81
try:
    fcntl.ioctl(fd, 0xC0004807 | (len(answer) << 16), answer)  # HIDIOCGFEATURE
    print("sent", body.hex(" "), "| answer", bytes(answer[:8]).hex(" "))
except OSError as error:
    print("sent", body.hex(" "), "| no answer:", error)
os.close(fd)
