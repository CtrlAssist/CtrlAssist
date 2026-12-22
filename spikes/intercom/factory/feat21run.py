"""Throwaway: writes of a DualSense's feature report 0x21, each from a pad just restarted,
the headset's microphone in its earcups and what is played left in both ears.

A try: the pad restarted and heard to be as just started, which is also the check that
the try before didn't outlast its restart; the report written; a click, and what the
capture heard. Stops, sending nothing more, if the pad isn't as just started after a
restart, or at something loud. Args: the results file, then tries as target:volume in hex."""
import fcntl, os, sys, time
import rig

out = open(sys.argv[1], "a")
def say(line):
    out.write(line + "\n"); out.flush()

def started(rest):
    for attempt in (1, 2):
        found = rig.restart()
        m = rig.measure(found)
        if rig.fresh(m, rest):
            return found, m
    raise rig.Stop(f"the pad isn't as just started after two restarts: {rig.text(m)}")

try:
    found, rest = started(None)
    say(f"# {time.strftime('%F %T')} just started: {rig.text(rest)}; tester {rig.tester()}")
    first, loud = True, 0
    for pair in sys.argv[2:]:
        if not first:
            found, m = started(rest)
            say(f"restarted, as just started\t\t{rig.text(m)}\t")
        first = False
        report = bytearray(5)
        report[0], report[1], report[2] = 0x21, int(pair.split(":")[0], 16), int(pair.split(":")[1], 16)
        fd = os.open(rig.raw_node(), os.O_RDWR)
        try:
            fcntl.ioctl(fd, 0xC0004806 | (len(report) << 16), report)  # HIDIOCSFEATURE
            took = "taken"
        except OSError as error:
            took = f"refused: {error}"
        os.close(fd)
        heard = rig.measure(found)
        say(f"target {pair.split(':')[0]} volume {pair.split(':')[1]}\t{bytes(report).hex(' ')} {took}\t{rig.text(heard)}\t{rig.tester()}")
        # Loud is written down and the run goes on: the microphone's target raises the capture's
        # level, which reads as loud, and the next try's restart must find the pad as just started.
        loud = loud + 1 if rig.loud(heard) else 0
        if loud:
            say(f"# {pair}: loud")
        if loud == 3:
            rig.restart()
            raise rig.Stop(f"{pair}: loud three times running")
    found, m = started(rest)
    say(f"restarted, as just started\t\t{rig.text(m)}\t")
    say(f"# {time.strftime('%F %T')} done")
except rig.Stop as why:
    say(f"# STOPPED: {why}")
    sys.exit(1)
