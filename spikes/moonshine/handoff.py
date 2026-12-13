# A stream's pads handed to the user's daemon by Moonshine, closed to the
# user's own programs, and nothing taken into a stream for its tag alone.
SESSION = "test"
STREAM_OPTIONS = "--session test"
# Each user's Moonshine has a group of that user's own, which the user's
# other programs, the daemon among them, do not.
STREAM_GROUPS = "moonshine moonshine-{uid}"
DESK = "Fixture Fake HID Pad"


def asked(user):
    return f"--remapper /run/user/{USERS[user]}/ctrlassist/moonshine.sock"


def stream_journal(user):
    return re.sub(r"\x1b\[[0-9;]*m", "", machine.succeed(f"journalctl --sync && journalctl -u stream-{user} -o cat"))


def waits(user):
    return [int(found) for found in re.findall(r"waited_us=(\d+)", stream_journal(user))]


def client_pads(seen):
    return {name: nodes_ for name, nodes_ in seen.items() if name.startswith("Moonshine")}


def open_in(seen, kind=None):
    return {node for name, nodes_ in seen.items() for node, state in nodes_ if state == "open" and (kind is None or name.startswith(kind))}


with subtest("a stream's pads are closed to everyone on the host, their own user too"):
    start_controlled_stream("alice", asked("alice"))
    alices = add_pad("alice", 0) + add_pad("alice", 1)
    say("alice's pads on the host", "\n".join(f"{node} {stat(node)} {given_to(node)}" for node in alices))
    for node in alices:
        assert given_to(node) == "group:moonshine-1000", (node, given_to(node))
        assert not can_open("alice", node) and not can_open("bob", node), node

with subtest("with no setup on them, the stream has them"):
    retry(lambda _last: open_in(stream_pads("alice"), "Moonshine") == set(alices))
    say("alice's stream", json.dumps(stream_pads("alice"), indent=1))
    sdl_says("alice", ["added ", "pid=0ce6"])
    say("how long the stream waited for each answer, in microseconds", str(waits("alice")))

with subtest("the daemon takes them as handed, and its virtual pad is named to the stream and closed to its own user"):
    couch = merged("alice", "couch")
    say("alice's setup", json.dumps(couch, indent=1))
    assert all(source["present"] for source in couch["sources"]), couch
    node = couch["sinks"][0]["node"]
    say("its virtual pad", f"{node} {stat(node)} {given_to(node)}")
    assert given_to(node) == "group:moonshine-1000", given_to(node)
    assert not can_open("alice", node) and not can_open("bob", node), node
    retry(lambda _last: list(stream_pads("alice")) == [VIRTUAL])
    seen = stream_pads("alice")
    say("alice's stream with her setup running", json.dumps(seen, indent=1))
    assert (node, "open") in seen[VIRTUAL], seen
    said = sdl_says("alice", ["button ", " down"])
    assert "CtrlAssist" in said, said

with subtest("each other identity is one SDL in the stream takes for what it is"):
    for identity, numbers in (("xbox", "vid=045e"), ("dualsense", "pid=0ce6"), ("steam-controller", "vid=28de")):
        cli("alice", "stop", "couch")
        made = merged("alice", "couch", identity)
        node = made["sinks"][0]["node"]
        assert given_to(node) == "group:moonshine-1000", (identity, node, given_to(node))
        retry(lambda _last: not client_pads(stream_pads("alice")))
        seen = stream_pads("alice")
        say(f"alice's stream with the {identity} identity", json.dumps(seen, indent=1))
        assert any((node, "open") in nodes_ for nodes_ in seen.values()), (node, seen)
        said = sdl_says("alice", ["added ", numbers])
        say(f"SDL in alice's stream with the {identity} identity", said)

with subtest("stopped, the stream has its own pads again"):
    cli("alice", "stop", "couch")
    retry(lambda _last: open_in(stream_pads("alice"), "Moonshine") == set(alices))
    assert not [name for name in stream_pads("alice") if not name.startswith("Moonshine")]

with subtest("a client pad's motion reaches a virtual DualSense, read from the raw node that was handed over"):
    remove_pad("alice", 1)
    retry(lambda _last: not any(pad["id"] == "address:00:11:03:e8:01:00" and pad["connected"] for pad in known("alice")))
    alices = add_pad("alice", 0 + 1, gyro=True) + [node for node in alices if can_open("root", node)]
    retry(lambda _last: sum(pad["connected"] for pad in known("alice") if pad["id"].startswith("address:00:11:03:e8:")) == 2)
    put_profile("alice", "motion", ['mode = "priority"', 'primary = "00:11:03:e8:01:00"', 'assist = "00:11:03:e8:00:00"', 'identity = "dualsense"'])
    cli("alice", "start", "motion")
    phase_is("alice", "motion", "running")
    machine.succeed("udevadm settle")
    sink = setups("alice")["motion"]["sinks"][0]["node"]
    hid = machine.succeed(f"readlink -f /sys/class/input/{sink.split('/')[-1]}/device/device").strip()
    sensors = "/dev/input/" + machine.succeed(
        f"for d in {hid}/input/input*; do if grep -q 'Motion Sensors$' $d/name; then ls $d | grep '^event'; fi; done"
    ).strip()
    machine.succeed(f"systemd-run --unit motion-read /run/current-system/sw/bin/stdbuf -oL /run/current-system/sw/bin/evtest {sensors}")
    machine.wait_until_succeeds("journalctl --sync && journalctl -u motion-read -o cat | grep -E '\\(ABS_R[XYZ]\\), value -?[1-9]'", timeout=40)
    say("the virtual DualSense's sensors", machine.succeed("journalctl -u motion-read -o cat | grep -E 'ABS_R[XYZ]' | tail -4"))
    machine.succeed("systemctl stop motion-read")
    cli("alice", "stop", "motion")

with subtest("a pad another user makes with a stream's tag is not taken into that stream"):
    forged = start_pad("bob", 5, unit="pad-forged", tag="moonshine/1000/test/")
    say("the pad bob made, on the host", "\n".join(f"{node} {stat(node)} {given_to(node)}" for node in forged))
    fresh_view("alice")
    seen = fresh_view("alice")
    assert not set(forged) & set(seen), (forged, seen)

with subtest("a profile that starts by itself has a pad before the stream's applications ever do"):
    put_profile("bob", "den", ['mode = "unicast"', 'pad = "00:11:03:e9:00:00"', "managed = true"])
    start_controlled_stream("bob", asked("bob"))
    bobs = add_pad("bob", 0)
    phase_is("bob", "den", "running")
    machine.succeed("udevadm settle")
    den = setups("bob")["den"]
    assert all(source["present"] for source in den["sources"]), den
    theirs = [sink["node"] for sink in den["sinks"]]
    retry(lambda _last: set(stream_pads("bob")) == {VIRTUAL})
    journal = stream_journal("bob")
    added = re.findall(r'Added a device node to the sandbox. node="([^"]+)"', journal)
    assert not set(added) & set(bobs), (added, bobs)
    say("how long bob's stream waited for its answer, in microseconds", str(waits("bob")))

with subtest("a second user streaming at once has their own pads and virtual pad alone"):
    for node in bobs + theirs:
        assert given_to(node) == "group:moonshine-1001", (node, given_to(node))
        assert not can_open("alice", node) and not can_open("bob", node), node
    seen_by_bob = stream_pads("bob")
    seen_by_alice = stream_pads("alice")
    say("bob's stream", json.dumps(seen_by_bob, indent=1))
    say("alice's stream, with bob streaming", json.dumps(seen_by_alice, indent=1))
    assert set(theirs) <= open_in(seen_by_bob), (theirs, seen_by_bob)
    in_alices = {node for nodes_ in seen_by_alice.values() for node, _state in nodes_}
    in_bobs = {node for nodes_ in seen_by_bob.values() for node, _state in nodes_}
    assert not in_alices & set(bobs + theirs), seen_by_alice
    assert not in_bobs & set(alices), seen_by_bob

with subtest("a daemon killed mid-stream leaves the stream its own pads, and is handed them again when it is back"):
    machine.succeed(as_user("bob", "systemctl --user kill -s KILL ctrlassist-daemon.service"))
    retry(lambda _last: "The remapper has gone" in stream_journal("bob"))
    retry(lambda _last: open_in(stream_pads("bob"), "Moonshine") == set(bobs))
    daemon_is_up("bob")
    retry(lambda _last: stream_journal("bob").count("Connected to the remapper") >= 2)
    phase_is("bob", "den", "running")
    retry(lambda _last: all(source["present"] for source in setups("bob")["den"]["sources"]))
    retry(lambda _last: set(stream_pads("bob")) == {VIRTUAL})
    say("bob's stream with his daemon back", json.dumps(stream_pads("bob"), indent=1))
