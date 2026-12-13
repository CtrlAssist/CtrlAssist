# A short session name: a HID device's `phys` holds 63 bytes, and the tag, the
# daemon's marker and a DualSense's own ending must all fit in it.
SESSION = "test"
STREAM_OPTIONS = "--session test"

def asked(user):
    """Has the user's stream ask the user's own daemon which of its pads a setup has."""
    return f"--remapper /run/user/{USERS[user]}/ctrlassist/moonshine.sock"


def stream_journal(user):
    # Without the colors its lines are written in.
    return re.sub(r"\x1b\[[0-9;]*m", "", machine.succeed(f"journalctl --sync && journalctl -u stream-{user} -o cat"))


def waits(user):
    """How long the user's stream waited for each answer about a pad, in microseconds."""
    return [int(found) for found in re.findall(r"waited_us=(\d+)", stream_journal(user))]


def client_pads(seen):
    return {name: nodes_ for name, nodes_ in seen.items() if name.startswith("Moonshine")}


with subtest("a stream's pads are its user's alone to open"):
    start_stream("alice", asked("alice"))
    alices = start_pad("alice", 0) + start_pad("alice", 1)
    for node in alices:
        assert stat(node) == "alice:moonshine 600", (node, stat(node))
        assert can_open("alice", node) and not can_open("bob", node), node

with subtest("with no setup on them, the stream has them"):
    seen = stream_pads("alice")
    say("alice's stream", json.dumps(seen, indent=1))
    opened = {node for nodes_ in client_pads(seen).values() for node, state in nodes_ if state == "open"}
    assert opened == set(alices), (opened, alices)
    said = sdl_says("alice", ["added ", "pid=0ce6"])
    say("SDL in alice's stream", said)
    say("how long the stream waited for each answer, in microseconds", str(waits("alice")))

with subtest("a setup started takes them out of the stream and puts its virtual pad in"):
    couch = merged("alice", "couch")
    node = couch["sinks"][0]["node"]
    assert stat(node) == "alice:moonshine 600", stat(node)
    assert not can_open("bob", node)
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
        assert stat(node) == "alice:moonshine 600", (identity, node, stat(node))
        retry(lambda _last: not client_pads(stream_pads("alice")))
        seen = stream_pads("alice")
        say(f"alice's stream with the {identity} identity", json.dumps(seen, indent=1))
        assert any((node, "open") in nodes_ for nodes_ in seen.values()), (node, seen)
        said = sdl_says("alice", ["added ", numbers])
        say(f"SDL in alice's stream with the {identity} identity", said)

with subtest("stopped, the stream has its own pads again"):
    cli("alice", "stop", "couch")
    retry(lambda _last: len(client_pads(stream_pads("alice"))) > 0)
    seen = stream_pads("alice")
    say("alice's stream with her setup stopped", json.dumps(seen, indent=1))
    opened = {node for nodes_ in client_pads(seen).values() for node, state in nodes_ if state == "open"}
    assert opened == set(alices), (opened, alices)
    assert not [name for name in seen if not name.startswith("Moonshine")], seen

with subtest("a profile that starts by itself has a pad before the stream's applications ever do"):
    # bob's first pad, by the address Moonshine gives it: kept before it has ever connected.
    put_profile("bob", "den", ['mode = "unicast"', 'pad = "00:11:03:e9:00:00"', "managed = true"])
    start_stream("bob", asked("bob"))
    bobs = start_pad("bob", 0)
    phase_is("bob", "den", "running")
    machine.succeed("udevadm settle")
    den = setups("bob")["den"]
    theirs = den["sinks"][0]["node"]
    retry(lambda _last: list(stream_pads("bob")) == [VIRTUAL])
    journal = stream_journal("bob")
    say("bob's stream's journal", journal)
    added = re.findall(r'Added a device node to the sandbox. node="([^"]+)"', journal)
    assert not set(added) & set(bobs), (added, bobs)
    assert "Held a client pad's node back" in journal, journal
    say("how long bob's stream waited for its answer, in microseconds", str(waits("bob")))

with subtest("a second user streaming at once has their own pads and virtual pad alone"):
    for node in bobs + [theirs]:
        assert stat(node) == "bob:moonshine 600", (node, stat(node))
        assert not can_open("alice", node), node
    for node in alices:
        assert not can_open("bob", node), node
    assert stat("/dev/moonshine-uinput-1000-" + SESSION) == "alice:moonshine 600"
    assert stat("/dev/moonshine-uinput-1001-" + SESSION) == "bob:moonshine 600"
    seen_by_bob = stream_pads("bob")
    seen_by_alice = stream_pads("alice")
    say("bob's stream", json.dumps(seen_by_bob, indent=1))
    say("alice's stream, with bob streaming", json.dumps(seen_by_alice, indent=1))
    assert (theirs, "open") in seen_by_bob[VIRTUAL], seen_by_bob
    in_alices = {node for nodes_ in seen_by_alice.values() for node, _state in nodes_}
    assert not in_alices & set(bobs + [theirs]), seen_by_alice
    in_bobs = {node for nodes_ in seen_by_bob.values() for node, _state in nodes_}
    assert not in_bobs & set(alices), seen_by_bob

with subtest("a daemon killed mid-stream leaves the stream its own pads, and takes them again when it is back"):
    machine.succeed(as_user("bob", "systemctl --user kill -s KILL ctrlassist-daemon.service"))
    retry(lambda _last: "The remapper has gone" in stream_journal("bob"))
    retry(lambda _last: len(client_pads(stream_pads("bob"))) > 0)
    say("bob's stream with his daemon killed", json.dumps(stream_pads("bob"), indent=1))
    daemon_is_up("bob")
    retry(lambda _last: stream_journal("bob").count("Connected to the remapper") >= 2)
    say("bob's setups with his daemon back", json.dumps(setups("bob"), indent=1))
    say("bob's stream with his daemon back", json.dumps(stream_pads("bob"), indent=1))
    say("bob's stream's journal", stream_journal("bob"))
