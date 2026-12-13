# A short session name: a HID device's `phys` holds 63 bytes, and the tag, the
# daemon's marker and a DualSense's own ending must all fit in it.
SESSION = "test"
STREAM_OPTIONS = "--session test"

WITHHELD = "--withhold-client-pads"

with subtest("a stream's pads are its user's alone to open"):
    start_stream("alice", WITHHELD)
    alices = start_pad("alice", 0) + start_pad("alice", 1)
    say("alice's pads on the host", "\n".join(f"{node} {stat(node)} {tags(node)}" for node in alices))
    for node in alices:
        assert stat(node) == "alice:moonshine 600", (node, stat(node))
        assert "uaccess" not in tags(node), tags(node)
        assert can_open("alice", node) and not can_open("bob", node), node

with subtest("withheld, they are not in the stream"):
    seen = stream_pads("alice")
    say("alice's stream", json.dumps(seen, indent=1))
    assert not seen, seen

with subtest("a setup of them runs, its virtual pad in the stream and its user's alone"):
    couch = merged("alice", "couch")
    say("alice's setup", json.dumps(couch, indent=1))
    node = couch["sinks"][0]["node"]
    say("its virtual pad", f"{node} {stat(node)} {tags(node)}")
    assert stat(node) == "alice:moonshine 600", stat(node)
    assert not can_open("bob", node)
    seen = stream_pads("alice")
    say("alice's stream", json.dumps(seen, indent=1))
    assert list(seen) == [VIRTUAL], seen
    assert (node, "open") in seen[VIRTUAL], seen
    said = sdl_says("alice", ["button ", " down"])
    say("SDL in alice's stream", said)
    assert "added " in said and "CtrlAssist" in said, said

with subtest("each other identity is one SDL in the stream takes for what it is"):
    for identity, numbers in (("xbox", "vid=045e"), ("dualsense", "pid=0ce6"), ("steam-controller", "vid=28de")):
        cli("alice", "stop", "couch")
        made = merged("alice", "couch", identity)
        assert [sink["identity"] for sink in made["sinks"]] == [identity], made
        node = made["sinks"][0]["node"]
        assert stat(node) == "alice:moonshine 600", (identity, node, stat(node))
        seen = stream_pads("alice")
        say(f"alice's stream with the {identity} identity", json.dumps(seen, indent=1))
        assert not [name for name in seen if name.startswith("Moonshine")], seen
        assert any((node, "open") in nodes_ for nodes_ in seen.values()), (node, seen)
        said = sdl_says("alice", ["added ", numbers])
        say(f"SDL in alice's stream with the {identity} identity", said)

with subtest("a second user streaming at once has their own pads and virtual pad alone"):
    start_stream("bob", WITHHELD)
    bobs = start_pad("bob", 0) + start_pad("bob", 1)
    for node in bobs:
        assert stat(node) == "bob:moonshine 600", (node, stat(node))
        assert can_open("bob", node) and not can_open("alice", node), node
    for node in alices:
        assert not can_open("bob", node), node
    say("the uinput stand-ins", machine.succeed("ls -l /dev/moonshine-uinput-*"))
    assert stat("/dev/moonshine-uinput-1000-" + SESSION) == "alice:moonshine 600"
    assert stat("/dev/moonshine-uinput-1001-" + SESSION) == "bob:moonshine 600"
    den = merged("bob", "den")
    theirs = den["sinks"][0]["node"]
    assert stat(theirs) == "bob:moonshine 600", stat(theirs)
    assert not can_open("alice", theirs)
    seen_by_bob = stream_pads("bob")
    seen_by_alice = stream_pads("alice")
    say("bob's stream", json.dumps(seen_by_bob, indent=1))
    say("alice's stream, with bob streaming", json.dumps(seen_by_alice, indent=1))
    assert list(seen_by_bob) == [VIRTUAL] and (theirs, "open") in seen_by_bob[VIRTUAL], seen_by_bob
    in_alices = {node for nodes_ in seen_by_alice.values() for node, _state in nodes_}
    assert not in_alices & set(bobs + [theirs]), seen_by_alice
    # Each daemon lists the other's pads, and can take none of them.
    say("alice's daemon knows", json.dumps([pad["name"] + " " + pad["id"] for pad in known("alice")], indent=1))

with subtest("found: with no setup on its pads, a stream that withholds them has no pad"):
    cli("bob", "stop", "den")
    seen = stream_pads("bob")
    say("bob's stream with his setup stopped", json.dumps(seen, indent=1))
    assert not seen, seen

with subtest("found: a daemon killed mid-stream leaves the stream with no pad"):
    machine.succeed(as_user("alice", "systemctl --user kill -s KILL ctrlassist-daemon.service"))
    daemon_is_up("alice")
    seen = stream_pads("alice")
    say("alice's stream with her daemon killed and back", json.dumps(seen, indent=1))
    assert not seen, seen
