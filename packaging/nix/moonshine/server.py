# What Moonshine's server itself does with a stream's pads, short of a GPU
# and a client: its own configuration file, its own launch of an
# application, the session name it uses, and its own handling of a client's
# controller messages, which `moonshine-session-test` is told line by line.
SESSION = "moonshine"
GROUP = "moonshine moonshine-{user}" if GROUPS else "moonshine"
# Moonlight's numbers: a PlayStation pad that rumbles and has a touchpad, an
# accelerometer and a gyroscope.
PLAYSTATION, ABLE = 2, 0x02 | 0x08 | 0x10 | 0x20


def stream_journal(user):
    return re.sub(r"\x1b\[[0-9;]*m", "", machine.succeed(f"journalctl --sync && journalctl -u stream-{user} -o cat"))


def tell(user, line):
    machine.succeed(f"echo '{line}' > {control(user)}")


def start_server(user, remapper=None):
    uid = USERS[user]
    remapper = remapper or f"/run/user/{uid}/ctrlassist/moonshine.sock"
    config = [
        "[sandbox]",
        f'remapper = "{remapper}"',
        "[[application]]",
        'title = "Probe"',
        f'command = ["{PROBE}"]',
    ]
    machine.succeed(
        f"su -l {user} -c 'mkfifo {control(user)}'",
        "printf '%s\\n' " + " ".join(shlex.quote(line) for line in config) + f" > /home/{user}/moonshine.toml",
        f"systemd-run --unit stream-{user} -p User={user} -p 'SupplementaryGroups={GROUP.format(user=user)}' "
        "-p Delegate=yes -p DelegateSubgroup=main "
        f"-E XDG_RUNTIME_DIR=/run/user/{uid} -E DBUS_SESSION_BUS_ADDRESS=unix:path=/run/user/{uid}/bus "
        f"-E HOME=/home/{user} -E PATH=/run/current-system/sw/bin -E MOONSHINE_LOG=debug "
        f"moonshine-session-test /home/{user}/moonshine.toml --application Probe --control {control(user)}",
    )
    machine.wait_until_succeeds(f"test -s /home/{user}/stream-view", timeout=60)


def own_pads(user):
    own = "address:00:11:%02x:%02x:" % (USERS[user] >> 8, USERS[user] & 0xFF)
    return [pad for pad in known(user) if pad["id"].startswith(own) and pad["connected"]]


def pressing(user, index, mask, until):
    """Presses and lets go of a button on the client's pad, as the client says it, until `until` holds."""
    for _ in range(60):
        tell(user, f"update {index} {mask} 4096")
        tell(user, f"update {index} {mask} 0")
        if until():
            return
        machine.sleep(1)
    raise AssertionError(f"never held, pressing {user}'s pad {index}")


with subtest("the server's own configuration names the remapper, and its own launch of an application connects to it"):
    start_server("alice")
    retry(lambda _last: "Connected to the remapper" in stream_journal("alice"), 60)

with subtest("a controller the client says has arrived is a pad of the session's, in the stream"):
    tell("alice", f"arrive 0 {PLAYSTATION} {ABLE}")
    retry(lambda _last: len(own_pads("alice")) == 1, 60)
    retry(lambda _last: PAD in stream_pads("alice"), 60)
    seen = stream_pads("alice")
    say("alice's stream with one controller", json.dumps(seen, indent=1))
    say("its nodes on the host", "\n".join(f"{node} {stat(node)} {given_to(node)}" for node, _state in seen[PAD]))
    assert all(state == "open" for _node, state in seen[PAD]), seen
    pressing("alice", 0, 1, lambda: "pid=0ce6" in sdl("alice") and " down" in sdl("alice"))

with subtest("a setup on the client's two controllers takes them out and puts its virtual pad in, for each identity"):
    tell("alice", f"arrive 1 {PLAYSTATION} {ABLE}")
    retry(lambda _last: len(own_pads("alice")) == 2, 60)
    for identity, numbers in ((None, "CtrlAssist"), ("xbox", "vid=045e"), ("dualsense", "pid=0ce6"), ("steam-controller", "vid=28de")):
        made = merged("alice", "couch", identity)
        node = made["sinks"][0]["node"]
        retry(lambda _last: PAD not in stream_pads("alice"), 60)
        seen = stream_pads("alice")
        say(f"alice's stream with the {identity or 'generic'} identity", json.dumps(seen, indent=1))
        assert any((node, "open") in nodes_ for nodes_ in seen.values()), (node, seen)
        pressing("alice", 0, 3, lambda: any(numbers in line for line in sdl("alice").splitlines()))
        if identity == "dualsense":
            hid = machine.succeed(f"readlink -f /sys/class/input/{node.split('/')[-1]}/device/device").strip()
            machine.succeed(f"cd {hid}/leds/*:rgb:indicator && echo '10 200 30' > multi_intensity && echo 255 > brightness")
            retry(lambda _last: re.search(r"^feedback: .*10.*200.*30", stream_journal("alice"), re.M), 60)
            # A finger drawn across the client's touchpad, as the client says it: down, moved
            # in twelve steps, and lifted. Each step is to reach the virtual pad's touchpad.
            touchpad = "/dev/input/" + machine.succeed(
                f"for d in {hid}/input/input*; do if grep -q 'Touchpad$' $d/name; then ls $d | grep '^event'; fi; done"
            ).strip()
            machine.succeed(f"systemd-run --unit drag-read /run/current-system/sw/bin/stdbuf -oL /run/current-system/sw/bin/evtest {touchpad}")
            machine.wait_until_succeeds("journalctl --sync && journalctl -u drag-read -o cat | grep -q 'Testing'")
            steps = [round(0.2 + 0.05 * step, 2) for step in range(13)]
            tell("alice", f"touch 0 1 {steps[0]} 0.5")
            for x in steps[1:]:
                tell("alice", f"touch 0 3 {x} 0.5")
            tell("alice", f"touch 0 2 {steps[-1]} 0.5")
            wanted = [round(x * 1919) for x in steps]
            drawn = lambda: [int(x) for x in re.findall(r"\(ABS_MT_POSITION_X\), value (\d+)", machine.succeed("journalctl --sync && journalctl -u drag-read -o cat"))]
            retry(lambda _last: "ABS_MT_TRACKING_ID), value -1" in machine.succeed("journalctl --sync && journalctl -u drag-read -o cat"), 60)
            say("a drag as the virtual pad's touchpad had it", f"wanted {wanted}\ngot    {drawn()}")
            missed = [x for x in wanted if not any(abs(x - got) <= 2 for got in drawn())]
            assert not missed, (missed, drawn())
            machine.succeed("systemctl stop drag-read")
        cli("alice", "stop", "couch")
    say("what the server would send the client", "\n".join(sorted(set(re.findall(r"^feedback: .*$", stream_journal("alice"), re.M)))))

with subtest("a controller the client says has gone leaves the daemon and the stream"):
    retry(lambda _last: PAD in stream_pads("alice"), 60)
    tell("alice", "update 0 1 0")
    retry(lambda _last: len(own_pads("alice")) == 1, 60)
    say("alice's stream with one controller gone", json.dumps(stream_pads("alice"), indent=1))

with subtest("a remapper that takes a connection and never answers costs the client no pad"):
    # In the daemon's place for bob's stream, something that listens and says nothing.
    silent = "/run/user/1001/silent.sock"
    machine.succeed(
        "systemd-run --unit silent -p User=bob -E PATH=/run/current-system/sw/bin "
        f"socat UNIX-LISTEN:{silent},fork EXEC:'sleep 100000'"
    )
    machine.wait_until_succeeds(f"test -S {silent}")
    start_server("bob", remapper=silent)
    retry(lambda _last: "Connected to the remapper" in stream_journal("bob"), 60)
    tell("bob", f"arrive 0 {PLAYSTATION} {ABLE}")
    retry(lambda _last: PAD in stream_pads("bob"), 60)
    seen = stream_pads("bob")
    say("bob's stream, its remapper silent", json.dumps(seen, indent=1))
    assert all(state == "open" for _node, state in seen[PAD]), seen
    assert "The remapper has not answered for a pad" in stream_journal("bob")
