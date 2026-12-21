"""Throwaway: writes a DualSense on USB its two audio controls, and nothing else.

Args: the pad's raw node, the audio control (hex), the second audio control (hex).
The report marks only those two, so it sets no rumble, light or volume. The kernel's
driver writes the first again at each change of the jack."""
import os, sys
node, first, second = sys.argv[1], int(sys.argv[2], 16), int(sys.argv[3], 16)
report = bytearray(48)
report[0] = 0x02          # the USB output report
report[1] = 0x80          # the first flags: the audio control
report[2] = 0x80          # the second flags: the second audio control
report[8] = first
report[38] = second
fd = os.open(node, os.O_WRONLY)
os.write(fd, bytes(report))
os.close(fd)
