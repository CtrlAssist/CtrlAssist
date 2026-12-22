"""Throwaway: writes of the codec's register by the factory's test command (`80 06 80`), in
the one form in print, dualsense-ts's guess: two bytes of address, the high first, then the
value. The maintainer's word of 2026-12-22, "a few more forms, then end". Each group of
writes is from a pad just restarted; a click is heard before and after it through the
headset's microphone in its earcups, the pad restarted after and checked to be as started.

Args: groups of writes, each a word, its writes parted by `;`, each write its bytes in hex
joined by commas: `00,19,00,00` or `00,13,00,5f;00,2a,00,00`."""
import fcntl, os, sys, time
import rig, regread

for group in sys.argv[1:]:
    found = rig.restart()
    before = rig.measure(found)
    if not rig.fresh(before):
        sys.exit(f"not as started before {group}: {rig.text(before)}")
    fd = os.open(rig.raw_node(), os.O_RDWR)
    for write in group.split(";"):
        report = bytearray(64); report[0:3] = b"\x80\x06\x80"
        body = bytes(int(b, 16) for b in write.split(","))
        report[3:3 + len(body)] = body
        fcntl.ioctl(fd, 0xC0004806 | (64 << 16), report)
        began = time.monotonic(); answer = regread.status(fd)
        while time.monotonic() - began < 0.2 and not (answer[1] == 6 and answer[2] == 0x80):   # no answer is expected; a fifth of a second to see one
            answer = regread.status(fd)
        print(f"wrote {write}: status {answer[:10].hex(' ')}")
    read = regread.ask(fd, 0x81, body[:2])
    os.close(fd)
    after = rig.measure(found)
    print(f"  click before: {rig.text(before)}")
    print(f"  click after : {rig.text(after)} | read of that address: {read[4:8].hex(' ')} | tester {rig.tester()}")
    found = rig.restart()
    again = rig.measure(found)
    ok = rig.fresh(again, before)
    print(f"  after a restart: {rig.text(again)} | as started: {ok}")
    if not ok:
        sys.exit("the pad isn't as started after a restart: nothing more is sent")
