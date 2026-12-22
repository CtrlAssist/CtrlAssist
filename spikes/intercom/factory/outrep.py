"""Throwaway: single bits of a DualSense's ordinary output report (0x02, USB) that nobody
names, each from a pad just restarted, to see whether one is a sidetone.

What is played stays in both ears, the table of routes untouched; the headset's microphone
is in its earcups, so a sidetone would be the click again some milliseconds after. A try
writes one report: the flags it names, one bit of one byte, and nothing of rumble, the
triggers' effects, the lights or the two audio controls. The report's bytes as the
community has them: [1] and [2] the flags, [9] the mute light, [10] power saving (the
mutes), [33] to [36] and [41] unnamed, [37] the motors' power, [39] the third flags, of
which bits 0 and 1 are named, [40] the haptics' flags.

Stops as tries.py does. Args: the results file."""
import os, sys, time
import rig

UNNAMED = 0xfc  # the third flags' bits nobody names
tries = [("nothing written", None), ("the path 80 in the fifth place, for comparison", "path")]
for bit in range(2, 8):
    tries.append((f"third flags bit {bit} alone", {39: 1 << bit}))
for byte in (33, 34, 35, 36, 41, 40, 37):
    for bit in range(8):
        tries.append((f"byte {byte} bit {bit}, third flags fc", {39: UNNAMED, byte: 1 << bit}))
for bit in range(2, 8):
    tries.append((f"mute light byte 9 bit {bit}, its flag", {2: 0x01, 9: 1 << bit}))
for bit in range(8):
    tries.append((f"power saving byte 10 bit {bit}, its flag", {2: 0x02, 10: 1 << bit}))
tries.append(("the path 80 in the fifth place, after", "path"))
if os.environ.get("AGAIN"):
    # The haptics' flags have a flag of their own, the second flags' bit 5, which the first run left out.
    tries = [("nothing written", None)]
    for bit in range(8):
        tries.append((f"haptics' flags byte 40 bit {bit}, its flag", {2: 0x20, 40: 1 << bit}))
    for bit in range(8):
        tries.append((f"byte 41 bit {bit}, the haptics' flag and third flags f0", {2: 0x20, 39: 0xf0, 41: 1 << bit}))
    tries.append(("the path 80 in the fifth place, after", "path"))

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
    say(f"# {time.strftime('%F %T')} {len(tries)} tries; just started: {rig.text(rest)}; tester {rig.tester()}")
    first = True
    for name, what in tries:
        if not first:
            found, _ = started(rest)
        first = False
        sent = ""
        if what == "path":
            rig.send_path(rig.path("00,00,00,00,80"))
        elif what:
            report = bytearray(48)
            report[0] = 0x02
            for at, value in what.items():
                report[at] = value
            fd = os.open(rig.raw_node(), os.O_WRONLY); os.write(fd, bytes(report)); os.close(fd)
            sent = bytes(report).hex(" ")
        heard = rig.measure(found)
        reading = rig.tester()
        say(f"{name}\t{sent}\t{rig.text(heard)}\t{reading}")
        if rig.loud(heard):
            rig.restart()
            raise rig.Stop(f"{name}: something loud in the capture that wasn't played")
        if reading and not (4600 < reading[0] < 5400 and 30 < abs(reading[1]) < 400):
            raise rig.Stop(f"{name}: the tester reads {reading[0]} mV and {reading[1]} mA")
    rig.restart()
    say(f"# {time.strftime('%F %T')} done")
except rig.Stop as why:
    say(f"# STOPPED: {why}")
    sys.exit(1)
