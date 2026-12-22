"""Throwaway: tries of the factory's audio path selector, each from a pad just restarted.

Reads tries from a file, a line each: a name, a tab, and the paths to send in order, parted
by `;`, each a path's bytes in hex joined by commas (rig.path). For each: the pad is
restarted and checked to hear a click as a pad just started does, the paths are sent, a
click is played and what the pad's capture heard is written to the results file with the
tester's reading. Tries already in the results file are skipped, so a run can be taken up.

Stops, sending nothing more, if the pad doesn't come back from a restart, if it isn't as
just started after two, if its capture holds something loud that wasn't played, or if the
tester reads a current or a voltage far from the day's.

Args: the tries' file, the results file."""
import sys, time
import rig

tries = [line.rstrip("\n").split("\t") for line in open(sys.argv[1]) if line.strip() and not line.startswith("#")]
try:
    done = {line.split("\t")[0] for line in open(sys.argv[2]) if not line.startswith("#")}
except FileNotFoundError:
    done = set()
out = open(sys.argv[2], "a")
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
    say(f"# {time.strftime('%F %T')} {len(tries)} tries, {len(done)} of them done before; just started: {rig.text(rest)}; tester {rig.tester()}")
    first = True
    for name, paths in tries:
        if name in done:
            continue
        if not first:
            found, _ = started(rest)
        first = False
        for p in paths.split(";"):
            rig.send_path(rig.path(p))
            time.sleep(0.05)
        heard = rig.measure(found)
        reading = rig.tester()
        say(f"{name}\t{paths}\t{rig.text(heard)}\t{reading}")
        if rig.loud(heard):
            try:
                rig.tone_off()
            except OSError:
                pass
            rig.restart()
            raise rig.Stop(f"{name}: something loud in the capture that wasn't played")
        if reading and not (4600 < reading[0] < 5400 and 30 < abs(reading[1]) < 400):
            raise rig.Stop(f"{name}: the tester reads {reading[0]} mV and {reading[1]} mA")
    rig.restart()
    say(f"# {time.strftime('%F %T')} done")
except rig.Stop as why:
    say(f"# STOPPED: {why}")
    sys.exit(1)
