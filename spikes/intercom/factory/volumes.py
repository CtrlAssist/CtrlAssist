"""Throwaway: a DualSense on USB given its headphones' and its microphone's volume by its
ordinary output report, and nothing else. Args: the raw node, the headphones' (0 to 7f, hex)
and the microphone's (0 to 40, hex)."""
import os, sys
report = bytearray(48)
report[0] = 0x02
report[1] = 0x10 | 0x40          # the headphones' volume and the microphone's
report[5], report[7] = int(sys.argv[2], 16), int(sys.argv[3], 16)
fd = os.open(sys.argv[1], os.O_WRONLY); os.write(fd, bytes(report)); os.close(fd)
