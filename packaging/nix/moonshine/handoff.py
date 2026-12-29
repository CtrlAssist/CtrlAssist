# A stream's pads handed to the user's daemon by Moonshine, closed to the
# user's own programs, and nothing taken into a stream for its tag alone.
SESSION = "test"
STREAM_OPTIONS = "--session test"
# Where each user that streams has a group of their own (`GROUPS`, which the
# harness says), that user's Moonshine has it and the user's other programs,
# the daemon among them, do not.
STREAM_GROUPS = "moonshine moonshine-{uid}" if GROUPS else "moonshine"
DESK = "Fixture Fake HID Pad"


def asked(user):
    return f"--remapper /run/user/{USERS[user]}/ctrlassist/moonshine.sock"


def stream_journal(user):
    return re.sub(r"\x1b\[[0-9;]*m", "", machine.succeed(f"journalctl --sync && journalctl -u stream-{user} -o cat"))


def waits(user):
    return [int(found) for found in re.findall(r"waited_us=(\d+)", stream_journal(user))]


def client_pads(seen):
    return {name: nodes_ for name, nodes_ in seen.items() if name.startswith("Moonshine")}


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


def open_in(seen, kind=None):
    return {node for name, nodes_ in seen.items() for node, state in nodes_ if state == "open" and (kind is None or name.startswith(kind))}


with subtest("a user's group cannot be made by the service that is to run with it, and can by a unit before it"):
    groupadd = machine.succeed("command -v groupadd").strip()
    machine.fail(
        "systemd-run --wait --pipe -p User=alice -p SupplementaryGroups=moonshine-late "
        f"-p 'ExecStartPre=+{groupadd} -rf moonshine-late' id -Gn"
    )
    machine.fail("systemd-run --wait --pipe -p User=alice -p SupplementaryGroups=64123 id -G")
    machine.succeed(
        "mkdir -p /run/systemd/system",
        "printf '[Service]\\nType=oneshot\\nRemainAfterExit=yes\\nExecStart=%s -rf late-%%i\\n' "
        f"{groupadd} > /run/systemd/system/late-group@.service",
        "printf '[Unit]\\nRequires=late-group@%%i.service\\nAfter=late-group@%%i.service\\n"
        "[Service]\\nType=oneshot\\nUser=%%i\\nSupplementaryGroups=late-%%i\\nExecStart=/run/current-system/sw/bin/id -Gn\\n' "
        "> /run/systemd/system/late@.service",
        "systemctl daemon-reload",
        "systemctl start late@alice.service",
    )
    had = machine.succeed("journalctl --sync && journalctl -u late@alice.service -o cat")
    say("the groups of a service whose group a unit before it made", had)
    assert "late-alice" in had.split(), had
    assert "late-alice" not in machine.succeed("su -l alice -c 'id -Gn'").split()

with subtest("systemd can give the group its number: a unit before with a dynamic user of that name"):
    machine.succeed(
        "printf '[Service]\\nType=oneshot\\nRemainAfterExit=yes\\nDynamicUser=yes\\nUser=dyn-%%i\\nExecStart=/run/current-system/sw/bin/true\\n' "
        "> /run/systemd/system/dyn-group@.service",
        "printf '[Unit]\\nRequires=dyn-group@%%i.service\\nAfter=dyn-group@%%i.service\\n"
        "[Service]\\nType=oneshot\\nUser=%%i\\nSupplementaryGroups=dyn-%%i\\nExecStart=/run/current-system/sw/bin/id -G -n\\nExecStart=/run/current-system/sw/bin/id -G\\n' "
        "> /run/systemd/system/dyn@.service",
        "systemctl daemon-reload",
        "systemctl start dyn@alice.service",
    )
    had = machine.succeed("journalctl --sync && journalctl -u dyn@alice.service -o cat")
    say("the groups of a service whose group systemd numbered", had)
    assert "dyn-alice" in had.split(), had
    machine.succeed("touch /tmp/dyn && setfacl -m g:dyn-alice:rw /tmp/dyn && getfacl -pc /tmp/dyn | grep -q '^group:dyn-alice:rw-'")
    assert "dyn-alice" not in machine.succeed("su -l alice -c 'id -Gn'").split()

with subtest("a group that is a record under /run/userdb, in no file of groups, does as well"):
    machine.succeed(
        "mkdir -p /run/userdb",
        "printf '{\"groupName\":\"late-record\",\"gid\":64123}' > /run/userdb/late-record.group",
        "ln -sf late-record.group /run/userdb/64123.group",
    )
    had = machine.succeed("systemd-run --wait --pipe -p User=alice -p SupplementaryGroups=late-record id -Gn")
    say("the groups of a service whose group is a record", had)
    assert "late-record" in had.split(), had
    assert "late-record" not in machine.succeed("cat /etc/group")
    machine.succeed("touch /tmp/late-record && setfacl -m g:late-record:rw /tmp/late-record && getfacl -pc /tmp/late-record | grep -q '^group:late-record:rw-'")

with subtest("a stream's pads are closed on the host, to their own user too where that user has a group for their Moonshine"):
    start_controlled_stream("alice", asked("alice"))
    alices = add_pad("alice", 0) + add_pad("alice", 1)
    say("alice's pads on the host", "\n".join(f"{node} {stat(node)} {given_to(node)}" for node in alices))
    for node in alices:
        alone("alice", node)

with subtest("the daemon's socket describes its interface to varlinkctl"):
    described = machine.succeed(as_user("alice", f"varlinkctl introspect /run/user/{USERS['alice']}/ctrlassist/moonshine.sock io.github.ctrlassist.Remapper"))
    say("the interface, as the daemon describes it", described)
    for method in ["Begin", "Pad", "Node", "Gone", "Watch"]:
        assert f"method {method}(" in described, described
    assert "error NoSession" in described, described

with subtest("with no setup on them, the stream has them"):
    retry(lambda _last: open_in(stream_pads("alice"), "Moonshine") == set(alices))
    say("alice's stream", json.dumps(stream_pads("alice"), indent=1))
    sdl_says("alice", ["added ", "pid=0ce6"])
    say("how long the stream waited for each answer, in microseconds", str(waits("alice")))

with subtest("the daemon has them, handed or opened, and its virtual pad is named to the stream and closed as they are"):
    couch = merged("alice", "couch")
    say("alice's setup", json.dumps(couch, indent=1))
    assert all(source["present"] for source in couch["sources"]), couch
    node = couch["sinks"][0]["node"]
    say("its virtual pad", f"{node} {stat(node)} {given_to(node)}")
    alone("alice", node)
    retry(lambda _last: list(stream_pads("alice")) == [VIRTUAL])
    seen = stream_pads("alice")
    say("alice's stream with her setup running", json.dumps(seen, indent=1))
    assert (node, "open") in seen[VIRTUAL], seen
    said = sdl_says("alice", ["button ", " down"])
    assert "CtrlAssist" in said, said

    # A game that was running all along, with the client's pads open, has the virtual pad now
    # and hears the client's pads no more.
    stays = held_has("alice", 0, {entry for entry, _state in seen[VIRTUAL]}, 1)
    say("the SDL that stays, with alice's setup started in the middle of the stream", held("alice"))

with subtest("the virtual pad is buzzed with nothing of it opened, its pads feeling it"):
    def rumbles():
        return len(re.findall(r"^feedback \d: Rumble \{ low_frequency: [1-9]", stream_journal("alice"), re.M))

    before = rumbles()
    cli("alice", "identify", "virtual:couch/virtual")
    retry(lambda _last: rumbles() > before, 60)

with subtest("each other identity is one SDL in the stream takes for what it is"):
    for identity, numbers in (("xbox", "vid=045e"), ("dualsense", "pid=0ce6"), ("steam-controller", "vid=28de")):
        before = held_mark("alice")
        cli("alice", "stop", "couch")
        made = merged("alice", "couch", identity)
        node = made["sinks"][0]["node"]
        alone("alice", node)
        retry(lambda _last: not client_pads(stream_pads("alice")))
        seen = stream_pads("alice")
        say(f"alice's stream with the {identity} identity", json.dumps(seen, indent=1))
        assert any((node, "open") in nodes_ for nodes_ in seen.values()), (node, seen)
        said = sdl_says("alice", ["added ", numbers])
        say(f"SDL in alice's stream with the {identity} identity", said)
        # The game that was running all along has this one too, and it alone.
        theirs = {entry for name, entries in seen.items() if not name.startswith("Moonshine") for entry, _state in entries}
        held_has("alice", before, theirs, 1)

with subtest("stopped, the stream has its own pads again"):
    stays = held_mark("alice")
    cli("alice", "stop", "couch")
    retry(lambda _last: open_in(stream_pads("alice"), "Moonshine") == set(alices))
    assert not [name for name in stream_pads("alice") if not name.startswith("Moonshine")]

    # A pad no setup has is buzzed too, on what its stream handed over where it is closed.
    before = rumbles()
    cli("alice", "identify", "00:11:03:e8:00:00")
    retry(lambda _last: rumbles() > before, 60)

    # And the game that was running all along has the client's two pads again, and no other.
    held_has("alice", stays, set(alices), 2)
    say("the SDL that stays, with alice's setup stopped", held("alice"))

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
    alone("alice", node)
    pads = {pad["name"]: pad for pad in known("alice") if pad["connected"]}
    assert pads[DESK]["hidden"], pads[DESK]
    # The service is asked for the desk pad alone: the stream's pad is no pad of its.
    assert "the hiding service didn't do as asked" not in daemon_journal("alice"), daemon_journal("alice")
    desk = [kinds for name, kinds in nodes("alice") if name == DESK]
    say("the desk pad, as alice", str(desk))
    assert desk and desk[0]["event"][1] != "open", desk
    # The stream keeps the client's other pad, which the setup doesn't have.
    retry(lambda _last: VIRTUAL in stream_pads("alice") and open_in(stream_pads("alice"), "Moonshine") < set(alices), 60)
    seen = stream_pads("alice")
    say("alice's stream", json.dumps(seen, indent=1))
    assert (node, "open") in seen[VIRTUAL], seen
    cli("alice", "stop", "both")
    machine.succeed("systemctl stop pad-desk")
    retry(lambda _last: open_in(stream_pads("alice"), "Moonshine") == set(alices), 60)

with subtest("a client pad's motion reaches a virtual DualSense, read from the raw node that was handed over"):
    remove_pad("alice", 1)
    retry(lambda _last: not any(pad["id"] == "address:00:11:03:e8:01:00" and pad["connected"] for pad in known("alice")))
    alices = add_pad("alice", 0 + 1, gyro=True, touch=True) + [node for node in alices if can_open("root", node)]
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

with subtest("its touchpad reaches the virtual DualSense too"):
    touchpad = "/dev/input/" + machine.succeed(
        f"for d in {hid}/input/input*; do if grep -q 'Touchpad$' $d/name; then ls $d | grep '^event'; fi; done"
    ).strip()
    machine.succeed(f"systemd-run --unit touch-read /run/current-system/sw/bin/stdbuf -oL /run/current-system/sw/bin/evtest {touchpad}")
    # The client's pad taps at three tenths and at seven tenths of the way across, by turns.
    places = lambda: {int(x) for x in re.findall(r"\(ABS_MT_POSITION_X\), value (\d+)", machine.succeed("journalctl --sync && journalctl -u touch-read -o cat"))}
    retry(lambda _last: any(500 < x < 650 for x in places()) and any(1250 < x < 1450 for x in places()), 40)
    say("the virtual DualSense's touchpad", machine.succeed("journalctl -u touch-read -o cat | grep -E '^Event.*(ABS_MT_|BTN_TOUCH)' | tail -8"))
    machine.succeed("systemctl stop touch-read")

with subtest("what a game sends the virtual DualSense reaches the client's pad"):
    machine.succeed(f"cd {hid}/leds/*:rgb:indicator && echo '10 200 30' > multi_intensity && echo 255 > brightness")
    retry(lambda _last: re.search(r"^feedback \d: Led \{ red: 10, green: 200, blue: 30 \}", stream_journal("alice"), re.M), 60)
    machine.succeed(f"systemd-run --unit rumble-send -E PATH=/run/current-system/sw/bin sh -c '(echo 4; sleep 3; echo -1) | fftest {sink}'")
    retry(lambda _last: re.search(r"^feedback \d: Rumble \{ low_frequency: [1-9]", stream_journal("alice"), re.M), 60)
    say("what alice's stream was sent for its pads", "\n".join(sorted(set(re.findall(r"^feedback .*$", stream_journal("alice"), re.M)))))
    cli("alice", "stop", "motion")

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
    say("what making a pad in alice's stream said", said)
    assert said.startswith("made"), said
    retry(lambda _last: any(state == "open" for _node, state in stream_pads("alice").get("Stream Made Pad", [])))
    made = [node for node, _state in stream_pads("alice")["Stream Made Pad"]]
    say("the pad an application in alice's stream made, on the host", "\n".join(f"{node} {stat(node)} {given_to(node)}" for node in made))
    for node in made:
        alone("alice", node)
    forged = start_pad("bob", 6, unit="pad-forged-made", tag="moonshine/1000/test/uinput")
    say("the pad bob made with such a tag, on the host", "\n".join(f"{node} {stat(node)} {given_to(node)}" for node in forged))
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
    say("the file it named", acl)
    assert "bob" not in acl and "1001" not in acl, acl
    assert not can_open("bob", "/etc/shadow")
    machine.succeed("systemctl stop pad-injecting")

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
        alone("bob", node)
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

with subtest("a profile that names a stream's pad by its model alone, started before that pad has come, has its virtual pad made for the stream once it has"):
    # Every pad of the model is another setup's or another user's, so it starts with none, and
    # can't know that the pad it will have is a stream's: its virtual pad is the desktop's.
    put_profile("bob", "any", ['mode = "unicast"', 'pad = "model:054c:0ce6"'])
    cli("bob", "start", "any")
    retry(lambda _last: setups("bob").get("any", {}).get("sinks", [{}])[0].get("node"))
    early = setups("bob")["any"]
    assert not any(source["present"] for source in early["sources"]), early
    first = early["sinks"][0]["node"]
    say("its virtual pad with no pad yet", f"{first} {stat(first)} {given_to(first)}")
    assert given_to(first).startswith("acl "), given_to(first)

    # The pad comes, a stream's: the setup starts again, and its virtual pad is the stream's alone.
    late = add_pad("bob", 1)
    retry(lambda _last: all(source["present"] for source in setups("bob").get("any", {}).get("sources", [{"present": False}])), 60)
    phase_is("bob", "any", "running")
    machine.succeed("udevadm settle")
    made = setups("bob")["any"]["sinks"][0]["node"]
    say("its virtual pad with the stream's pad", f"{made} {stat(made)} {given_to(made)}")
    alone("bob", made)
    assert "its virtual pads were made for none or for another user's: it starts again" in daemon_journal("bob")
    retry(lambda _last: set(stream_pads("bob")) == {VIRTUAL} and (made, "open") in stream_pads("bob")[VIRTUAL], 60)
    say("bob's stream with both setups", json.dumps(stream_pads("bob"), indent=1))
    assert not open_in(stream_pads("bob"), "Moonshine") & set(late), stream_pads("bob")
