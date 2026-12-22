"""Throwaway: sends a DualSense on USB one factory test command to its audio device (6) and
prints what its status report (feature 0x81) answers. For finding the form of the codec's
register read (action 0x81), which no source read gives. Sends nothing but what is asked:

    regread.py 81 00 fe      the audio device, action 0x81, then the bytes 00 fe

Refuses any action but 0x81, the read, and 0x03, the codec's firmware information."""
import fcntl, os, sys, time
import rig

def status(fd):
    buf = bytearray(64); buf[0] = 0x81
    fcntl.ioctl(fd, 0xC0004807 | (64 << 16), buf)
    return bytes(buf)

def ask(fd, action, params, bound=1.0):
    """One command and its answer; `bound` is the tester's own second for a command that never answers."""
    report = bytearray(64); report[0:3] = bytes((0x80, 0x06, action)); report[3:3 + len(params)] = params
    before = status(fd)
    fcntl.ioctl(fd, 0xC0004806 | (64 << 16), report)
    began = time.monotonic(); last = None
    while time.monotonic() - began < bound:
        last = status(fd)
        if last[1] == 6 and last[2] == action and last[3] in (2, 3) and last != before:
            return last
    return last

if __name__ == "__main__":
    action = int(sys.argv[1], 16)
    if action not in (0x81, 0x03):
        sys.exit("only the read (81) and the codec's information (03)")
    fd = os.open(rig.raw_node(), os.O_RDWR)
    answer = ask(fd, action, bytes(int(b, 16) for b in sys.argv[2:]))
    os.close(fd)
    print(answer[:24].hex(" "))
