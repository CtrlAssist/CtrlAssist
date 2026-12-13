# What the spikes left unrun, on the fork's Moonshine that asks the daemon
# and gives a session's devices by an ACL.
SESSION = "test"
STREAM_OPTIONS = "--session test"
DESK = "Fixture Fake HID Pad"


def asked(user):
    return f"--remapper /run/user/{USERS[user]}/ctrlassist/moonshine.sock"


def client_pads(seen):
    return {name: nodes_ for name, nodes_ in seen.items() if name.startswith("Moonshine")}


with subtest("a stream's devices are given by an ACL, and udev has nothing to say against it"):
    start_stream("alice", asked("alice"))
    alices = start_pad("alice", 0)
    for node in alices:
        assert stat(node).startswith("root:root "), (node, stat(node))
        assert owner(node) == "alice", (node, owner(node))
        assert can_open("alice", node) and not can_open("bob", node), node
    say("one of them", machine.succeed(f"getfacl -p {alices[0]}"))
    machine.fail("journalctl -b | grep -q 'ownership by non-system accounts'")

with subtest("a setup of a stream's pad and a desk pad: its virtual pad in the stream, the desk pad hidden by the service"):
    machine.succeed("systemd-run --unit pad-desk ctrlassist-fixture fake-hid --pulse 20")
    machine.wait_until_succeeds("ctrlassist-fixture pads | grep -q 'Fixture Fake HID Pad'")
    machine.succeed("udevadm settle")
    retry(lambda _last: any(pad["name"] == DESK and pad["connected"] for pad in known("alice")))
    put_profile("alice", "both", ['mode = "priority"', 'primary = "00:11:03:e8:00:00"', 'assist = "02:00:00:00:00:01"'])
    cli("alice", "start", "both")
    phase_is("alice", "both", "running")
    machine.succeed("udevadm settle")
    both = setups("alice")["both"]
    say("alice's setup", json.dumps(both, indent=1))
    node = both["sinks"][0]["node"]
    assert owner(node) == "alice", (node, owner(node))
    assert not can_open("bob", node)
    pads = {pad["name"]: pad for pad in known("alice") if pad["connected"]}
    say("alice's pads", json.dumps(pads, indent=1))
    assert pads[DESK]["hidden"], pads[DESK]
    desk = [kinds for name, kinds in nodes("alice") if name == DESK]
    say("the desk pad, as alice", str(desk))
    assert desk and desk[0]["event"][1] != "open", desk
    retry(lambda _last: list(stream_pads("alice")) == [VIRTUAL])
    seen = stream_pads("alice")
    say("alice's stream", json.dumps(seen, indent=1))
    assert (node, "open") in seen[VIRTUAL], seen
    said = sdl_says("alice", ["button ", " down"])
    say("SDL in alice's stream", said)
    cli("alice", "stop", "both")
    retry(lambda _last: len(client_pads(stream_pads("alice"))) > 0)

with subtest("a client pad's motion reaches a virtual DualSense in its stream"):
    # A second pad of alice's, turning about one axis.
    # At rest for a while first, so that its turning is a change the reader sees come.
    start_pad("alice", 1, extra="--gyro 0,90,0 --rest 14")
    put_profile("alice", "motion", ['mode = "priority"', 'primary = "00:11:03:e8:01:00"', 'assist = "00:11:03:e8:00:00"', 'identity = "dualsense"'])
    cli("alice", "start", "motion")
    phase_is("alice", "motion", "running")
    machine.succeed("udevadm settle")
    sink = setups("alice")["motion"]["sinks"][0]["node"]
    hid = machine.succeed(f"readlink -f /sys/class/input/{sink.split('/')[-1]}/device/device").strip()
    sensors = "/dev/input/" + machine.succeed(
        f"for d in {hid}/input/input*; do if grep -q 'Motion Sensors$' $d/name; then ls $d | grep '^event'; fi; done"
    ).strip()
    assert owner(sensors) == "alice", (sensors, owner(sensors))
    machine.succeed(f"systemd-run --unit motion-read /run/current-system/sw/bin/stdbuf -oL /run/current-system/sw/bin/evtest {sensors}")
    # The kernel's driver makes the sensors' events of the virtual pad's reports: a turn that isn't zero is the client pad's.
    machine.wait_until_succeeds("journalctl --sync && journalctl -u motion-read -o cat | grep -E '\\(ABS_R[XYZ]\\), value -?[1-9]'", timeout=30)
    say("the virtual DualSense's sensors", machine.succeed("journalctl -u motion-read -o cat | grep -E 'ABS_R[XYZ]' | tail -6"))
    machine.succeed("systemctl stop motion-read")
    say("alice's daemon", daemon_journal("alice")[-1500:])
    cli("alice", "stop", "motion")

with subtest("found: a pad another user makes with a stream's tag is taken into that stream"):
    # bob, who can make a device as anyone at a desk can, gives one alice's tag.
    forged = start_pad("bob", 5, unit="pad-forged", session=None, tag="moonshine/1000/test/")
    say("the pad bob made, on the host", "\n".join(f"{node} {stat(node)} {owner(node)}" for node in forged))
    for node in forged:
        # The rule gives it to the user its tag names, and bob himself can't open it.
        assert owner(node) == "alice", (node, owner(node))
        assert not can_open("bob", node), node
    retry(lambda _last: any(node in {n for nodes_ in stream_pads("alice").values() for n, _s in nodes_} for node in forged))
    seen = stream_pads("alice")
    say("alice's stream, with the pad bob made", json.dumps(seen, indent=1))
    in_alices = {node for nodes_ in seen.values() for node, state in nodes_ if state == "open"}
    assert set(node for node in forged if "/event" in node) <= in_alices, (forged, seen)
    # bob still holds what he made it through, and it presses a button every second.
    said = sdl_says("alice", ["button ", " down"])
    say("SDL in alice's stream", said)
    say("alice's daemon knows", json.dumps([pad["name"] + " " + pad["id"] for pad in known("alice") if pad["connected"]], indent=1))
