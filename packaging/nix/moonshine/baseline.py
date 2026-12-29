with subtest("a stream's pads are the moonshine group's, and the user's own programs can't open them"):
    start_stream("alice")
    first = start_pad("alice", 0)
    second = start_pad("alice", 1)
    say("alice's pads on the host", "\n".join(f"{node} {stat(node)} {tags(node)}" for node in first + second))
    events = [node for node in first + second if "/event" in node]
    assert events, (first, second)
    for node in events:
        assert stat(node) == "root:moonshine 660", (node, stat(node))
        assert "uaccess" not in tags(node), tags(node)
        machine.fail(f"su -l alice -c 'head -c0 {node}'")

with subtest("the stream's applications have them"):
    seen = fresh_view("alice")
    say("alice's stream", json.dumps(seen, indent=1))
    opened = [node for node, (name, state) in seen.items() if name.startswith(PAD) and state == "open"]
    assert len(opened) >= 2, seen

with subtest("the daemon lists them and can't open them, and a setup of them is held"):
    pads = [pad for pad in known("alice") if pad["name"].startswith("Moonshine")]
    say("alice's daemon knows", json.dumps(pads, indent=1))
    assert len(pads) == 2, pads
    primary, assist = sorted(pad["id"] for pad in pads)
    put_profile(
        "alice",
        "couch",
        ['mode = "priority"', f'primary = "{primary.removeprefix("address:")}"', f'assist = "{assist.removeprefix("address:")}"'],
    )
    say("start", machine.succeed(as_user("alice", "ctrlassist start couch") + " 2>&1 || true"))
    phase_is("alice", "couch", "held")
    journal = daemon_journal("alice")
    say("alice's daemon", journal)
    assert "a setup starts without a pad" in journal, journal
    refused = machine.succeed(
        "journalctl --sync && journalctl _UID=1000 _SYSTEMD_USER_UNIT=ctrlassist-daemon.service -o json | grep -c 'Permission denied' || true"
    ).strip()
    assert int(refused) >= 1, refused

with subtest("the setup's virtual pad is on the host and not in the stream"):
    host = [name for name, _kinds in nodes()]
    say("pads on the host", "\n".join(host))
    seen = fresh_view("alice")
    assert not [node for node, (name, _state) in seen.items() if name == VIRTUAL], seen
    if VIRTUAL in host:
        print("the virtual pad stayed on the host while the setup is held")

with subtest("a second user's stream is not kept apart from the first's"):
    start_stream("bob")
    theirs = start_pad("bob", 2)
    say("bob's pad on the host", "\n".join(f"{node} {stat(node)}" for node in theirs))
    bobs_event = [node for node in theirs if "/event" in node][0]
    seen_by_alice = fresh_view("alice")
    seen_by_bob = fresh_view("bob")
    say("alice's stream, with bob streaming", json.dumps(seen_by_alice, indent=1))
    say("bob's stream", json.dumps(seen_by_bob, indent=1))
    say("bob's stream's journal", machine.succeed("journalctl -u stream-bob -o cat | tail -40"))
    # The two share a tag, so each stream is given the other's pads, and
    # both are the one group's to open.
    assert bobs_event in seen_by_alice and seen_by_alice[bobs_event][1] == "open", seen_by_alice
    assert any(node in seen_by_bob and seen_by_bob[node][1] == "open" for node in events), seen_by_bob
    say("the uinput stand-ins", machine.succeed("ls -l /dev/moonshine-uinput-* 2>&1 || true"))

with subtest("a pad any user makes with a stream's tag is taken into that stream"):
    # bob's own program, with none of Moonshine's groups: only the right to make a device, which
    # a user at a seat with Steam's rules has, as has one in the group Moonshine's notes name.
    machine.succeed(
        "systemd-run --unit pad-forged -p User=bob -E PATH=/run/current-system/sw/bin "
        f"stream-make-pad moonshine/{SESSION}/9 'Forged Pad'"
    )
    retry(lambda _last: "Forged Pad" in stream_pads("alice"), 60)
    seen = stream_pads("alice")
    say("alice's stream, with the pad bob made", json.dumps(seen, indent=1))
    assert all(state == "open" for _node, state in seen["Forged Pad"]), seen
