# What the fork changes that stands with no remapper: a stream's devices closed to all but
# their own user's Moonshine, nothing taken into a stream for its tag alone, and the
# stream's own list of raw devices. No setup runs here and the daemon is told nothing.
SESSION = "test"
STREAM_OPTIONS = "--session test"
STREAM_GROUPS = "moonshine moonshine-{uid}" if GROUPS else "moonshine"


def alone(user, node):
    """A stream's node is closed on the host: to everyone, its own user too, where that user has a group for their Moonshine, and to everyone but its user where not."""
    other = "bob" if user == "alice" else "alice"
    if GROUPS:
        assert given_to(node) == f"group:moonshine-{USERS[user]}", (node, given_to(node))
        assert not can_open(user, node), node
    else:
        assert given_to(node) == f"user:{user}", (node, given_to(node))
        assert can_open(user, node), node
    assert not can_open(other, node), node


def open_in(seen):
    return {node for nodes_ in seen.values() for node, state in nodes_ if state == "open"}


with subtest("a stream's pads are closed on the host, to their own user too where that user has a group for their Moonshine"):
    start_controlled_stream("alice")
    first = add_pad("alice", 0)
    say("alice's pad on the host", "\n".join(f"{node} {stat(node)} {given_to(node)}" for node in first))
    for node in first:
        alone("alice", node)

def kept(user, nodes):
    """Whether the SDL that stays in the user's stream, as a game's does, has added a pad on one of `nodes`."""
    added, _pressed = held_from(user, 0)
    return any(path in nodes for path in added.values())


with subtest("the stream has it, and an SDL that stays in it takes one that comes after it first looked"):
    retry(lambda _last: open_in(stream_pads("alice")) == set(first))
    retry(lambda _last: kept("alice", first))
    second = add_pad("alice", 1)
    for node in second:
        alone("alice", node)
    retry(lambda _last: open_in(stream_pads("alice")) == set(first + second))
    retry(lambda _last: kept("alice", second))
    say("the SDL that stays in alice's stream", held("alice"))

with subtest("one that goes leaves the stream"):
    remove_pad("alice", 1)
    retry(lambda _last: open_in(stream_pads("alice")) == set(first))

with subtest("a pad another user makes with a stream's tag is not taken into that stream"):
    forged = start_pad("bob", 5, unit="pad-forged", tag="moonshine/1000/test/")
    say("the pad bob made, on the host", "\n".join(f"{node} {stat(node)} {given_to(node)}" for node in forged))
    fresh_view("alice")
    seen = fresh_view("alice")
    assert not set(forged) & set(seen), (forged, seen)

with subtest("a pad an application in the stream makes is the stream's, and one made on the host with such a pad's tag is not"):
    machine.succeed("su -l alice -c 'touch ~/stream-make-pad'")
    machine.wait_until_succeeds("test -s /home/alice/stream-made")
    said = machine.succeed("cat /home/alice/stream-made")
    assert said.startswith("made"), said
    retry(lambda _last: any(state == "open" for _node, state in stream_pads("alice").get("Stream Made Pad", [])))
    made = [node for node, _state in stream_pads("alice")["Stream Made Pad"]]
    for node in made:
        alone("alice", node)
    forged = start_pad("bob", 6, unit="pad-forged-made", tag="moonshine/1000/test/uinput")
    fresh_view("alice")
    seen = fresh_view("alice")
    assert not set(forged) & set(seen), (forged, seen)

with subtest("a device named to have root open a file to its maker opens nothing"):
    # A `phys` with a space and a path after it: udev splits a rule's command line at spaces.
    machine.succeed(
        "systemd-run --unit pad-injecting -p User=bob -E PATH=/run/current-system/sw/bin "
        "stream-make-pad 'moonshine/1001/x /etc/shadow' 'Injecting Pad'"
    )
    machine.wait_until_succeeds("ctrlassist-fixture pads | grep -q 'Injecting Pad'")
    machine.succeed("udevadm settle")
    acl = machine.succeed("getfacl -pc /etc/shadow")
    assert "bob" not in acl and "1001" not in acl, acl
    assert not can_open("bob", "/etc/shadow")
    machine.succeed("systemctl stop pad-injecting")

with subtest("a second user streaming at once has their own pads alone"):
    start_controlled_stream("bob")
    bobs = add_pad("bob", 0)
    for node in bobs:
        alone("bob", node)
    retry(lambda _last: open_in(stream_pads("bob")) >= set(bobs))
    seen_by_bob = stream_pads("bob")
    seen_by_alice = stream_pads("alice")
    say("bob's stream", json.dumps(seen_by_bob, indent=1))
    say("alice's stream, with bob streaming", json.dumps(seen_by_alice, indent=1))
    in_alices = {node for nodes_ in seen_by_alice.values() for node, _state in nodes_}
    in_bobs = {node for nodes_ in seen_by_bob.values() for node, _state in nodes_}
    assert not in_alices & set(bobs), seen_by_alice
    assert not in_bobs & set(first), seen_by_bob
