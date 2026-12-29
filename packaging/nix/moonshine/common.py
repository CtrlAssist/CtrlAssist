import json
import re
import shlex

# Each user that streams, and what a stream of theirs is run as.
USERS = {"alice": 1000, "bob": 1001}
# The session name Moonshine's sandbox tool uses, which the tag is made of.
SESSION = "moonshine-sandbox-test"
# What every stream's sandbox tool is also given, where a check's Moonshine takes it.
STREAM_OPTIONS = ""
# The groups a stream runs with beside its user's own, as Moonshine's service has them.
STREAM_GROUPS = "moonshine"
PROBE = "/run/current-system/sw/bin/stream-probe"
PAD = "Moonshine PS5 controller (sandbox)"
VIRTUAL = "CtrlAssist Virtual Pad"


def env(user):
    uid = USERS[user]
    return f"XDG_RUNTIME_DIR=/run/user/{uid} DBUS_SESSION_BUS_ADDRESS=unix:path=/run/user/{uid}/bus"


def as_user(user, command):
    return f"su -l {user} -c " + shlex.quote(env(user) + " " + command)


def cli(user, *arguments, fails=False):
    """Runs the ctrlassist command as the user, against their own daemon."""
    command = as_user(user, "ctrlassist " + shlex.join(arguments))
    return machine.fail(command + " 2>&1") if fails else machine.succeed(command)


def known(user):
    """The pads the user's daemon knows, as a list: two streams' pads can share a name."""
    return json.loads(cli(user, "pads", "--json"))


def setups(user):
    return {setup["name"]: setup for setup in json.loads(cli(user, "setups", "--json"))}


def phase_is(user, name, wanted):
    retry(lambda _last: setups(user).get(name, {}).get("phase") == wanted)


def daemon_journal(user):
    uid = USERS[user]
    return machine.succeed(
        f"journalctl --sync && journalctl _UID={uid} _SYSTEMD_USER_UNIT=ctrlassist-daemon.service -o cat"
    )


def field(pattern, text):
    match = re.search(pattern, text)
    assert match, f"{pattern!r} not found in {text!r}"
    return match.group(1)


def nodes(user=None):
    """Every pad the fixture lists on the host, with what the caller can open: (name, {kind: (node, state)})."""
    command = "ctrlassist-fixture pads"
    if user:
        command = f"su -l {user} -c '{command}'"
    found = []
    for line in machine.succeed(command).splitlines():
        if not line.startswith("pad "):
            continue
        name = field(r'name="((?:[^"\\]|\\.)*)"', line)
        kinds = dict(re.findall(r"(event|js|hidraw)=(\S+)", line))
        found.append((name, {kind: tuple(node.rsplit(":", 1)) for kind, node in kinds.items()}))
    return found


def start_stream(user, *options):
    """A stream of the user's: the sandbox an application gets, with the probe in it, as Moonshine's service would run it."""
    uid = USERS[user]
    machine.succeed(
        f"systemd-run --unit stream-{user} -p User={user} -p 'SupplementaryGroups={STREAM_GROUPS.format(uid=uid)}' "
        "-p Delegate=yes -p DelegateSubgroup=main "
        f"-E XDG_RUNTIME_DIR=/run/user/{uid} -E DBUS_SESSION_BUS_ADDRESS=unix:path=/run/user/{uid}/bus "
        f"-E HOME=/home/{user} -E PATH=/run/current-system/sw/bin -E MOONSHINE_LOG=debug "
        f"moonshine-sandbox-test --no-pads {STREAM_OPTIONS} {' '.join(options)} -- {PROBE}"
    )
    machine.wait_until_succeeds(f"test -s /home/{user}/stream-view")


def start_pad(user, index, kind="dualsense", session=None, unit=None, tag=None, extra=""):
    """A client's pad in the user's stream, pressing a button every second. Returns its nodes on the host."""
    uid = USERS[user]
    unit = unit or f"pad-{user}-{index}"
    session = session or SESSION
    machine.succeed(
        f"systemd-run --unit {unit} -p User={user} -p SupplementaryGroups=moonshine "
        f"-E XDG_RUNTIME_DIR=/run/user/{uid} -E PATH=/run/current-system/sw/bin "
        f"moonshine-pad-test --kind {kind} --index {index} --session {session} --seconds 100000 --buttons 0x1000"
        + (f" --tag {tag}" if tag else "")
        + (f" {extra}" if extra else "")
    )
    machine.wait_until_succeeds(f"journalctl --sync && journalctl -u {unit} -o cat | grep -q '^nodes: '")
    machine.succeed("udevadm settle")
    line = machine.succeed(f"journalctl -u {unit} -o cat | grep '^nodes: '").strip()
    return line.split(": ", 1)[1].split()


def view(user):
    """What the user's stream has, as the probe in its sandbox last saw it: {node: (name, state)}."""
    seen = {}
    for line in machine.succeed(f"cat /home/{user}/stream-view").splitlines():
        node, name, state = line.split("\t")
        seen[node] = (name, state)
    return seen


def fresh_view(user):
    """The view once the probe has looked again, twice: what it holds was all seen after this was asked."""
    stamp = machine.succeed(f"stat -c %Y.%y /home/{user}/stream-view").strip()

    def moved(_last):
        return machine.succeed(f"stat -c %Y.%y /home/{user}/stream-view").strip() != stamp

    retry(moved)
    stamp = machine.succeed(f"stat -c %Y.%y /home/{user}/stream-view").strip()
    retry(moved)
    return view(user)


def sdl(user):
    """What SDL in the user's stream made of its pads, the last time the probe asked it."""
    return machine.succeed(f"cat /home/{user}/stream-sdl 2>/dev/null || true")


def stat(node):
    return machine.succeed(f"stat -c '%U:%G %a' {node}").strip()


def tags(node):
    return machine.succeed(f"udevadm info -q property -n {node} | grep '^CURRENT_TAGS=' || true").strip()


def say(title, text):
    print(f"==== {title}\n{text}\n====")


def put_profile(user, name, lines):
    path = f"/tmp/{user}/{name}.toml"
    machine.succeed(f"mkdir -p /tmp/{user} && chmod 755 /tmp/{user}")
    machine.succeed("printf '%s\\n' " + " ".join(shlex.quote(line) for line in lines) + f" > {path} && chmod 644 {path}")
    cli(user, "profile", "put", path)


def daemon_is_up(user):
    machine.wait_until_succeeds(as_user(user, "ctrlassist status"))


machine.wait_for_file("/run/user/1000/wayland-0.lock")
machine.wait_for_unit("sockets.target")
machine.wait_for_unit("user@1001.service")
for user in USERS:
    daemon_is_up(user)
    # The group of the user's Moonshine, by the user's number, where the check has each user have one.
    if GROUPS:
        machine.succeed(f"systemctl start moonshine-group@{USERS[user]}.service")


def can_open(user, node):
    return machine.succeed(f"su -l {user} -c 'head -c0 {node}' >/dev/null 2>&1 && echo yes || echo no").strip() == "yes"


def sdl_says(user, wanted):
    """Waits until SDL in the user's stream says a line with every one of `wanted` in it, and returns what it said."""

    def said(_last):
        return any(all(part in line for part in wanted) for line in sdl(user).splitlines())

    retry(said)
    return sdl(user)


def stream_pads(user):
    """The pads' nodes the user's stream has, by name: {name: [(node, state)]}, its raw nodes too."""
    found = {}
    for node, (name, state) in fresh_view(user).items():
        # The machine's own pointer has a raw node, which is no pad.
        if name and not name.startswith("QEMU"):
            found.setdefault(name, []).append((node, state))
    return found


def merged(user, name, identity=None, more=()):
    """Keeps a profile of the user's two stream pads, one assisting the other, with the lines `more` too, and starts it."""
    # The user's own: every daemon lists the other user's too, by the user in their address.
    own = "address:00:11:%02x:%02x:" % (USERS[user] >> 8, USERS[user] & 0xFF)
    pads = sorted(pad["id"] for pad in known(user) if pad["id"].startswith(own) and pad["connected"])
    assert len(pads) == 2, known(user)
    lines = ['mode = "priority"', f'primary = "{pads[0].removeprefix("address:")}"', f'assist = "{pads[1].removeprefix("address:")}"']
    if identity:
        lines.append(f'identity = "{identity}"')
    lines.extend(more)
    put_profile(user, name, lines)
    cli(user, "start", name)
    phase_is(user, name, "running")
    machine.succeed("udevadm settle")
    return setups(user)[name]


def owner(node):
    """Whose a stream's node is: the one user it is given to, by its owner or, on a node that is root's, by an ACL that names that user and nobody else. With an ACL the mode's middle digit is the ACL's mask, not the group's."""
    if stat(node).startswith("root:root "):
        acl = machine.succeed(f"getfacl -pc {node}")
        named = re.findall(r"^user:([^:]+):rw-", acl, re.M)
        closed = "group::---" in acl and "other::---" in acl and "group:" not in acl.replace("group::", "")
        return named[0] if len(named) == 1 and closed else f"acl {acl!r}"
    owned = re.fullmatch(r"(\w+):moonshine 600", stat(node))
    return owned.group(1) if owned else stat(node)


def control(user):
    return f"/run/user/{USERS[user]}/stream-control"


def start_controlled_stream(user, *options):
    """A stream whose pads are made by the stream's own process, as Moonshine's server makes a client's, when told to through a FIFO."""
    machine.succeed(f"su -l {user} -c 'mkfifo {control(user)}'")
    start_stream(user, f"--control {control(user)}", *options)


def add_pad(user, index, gyro=False, touch=False):
    """Has the user's stream make a client's pad. Returns its nodes on the host."""
    before = machine.succeed(f"journalctl --sync; journalctl -u stream-{user} -o cat | grep -c '^nodes {index}: ' || true").strip()
    machine.succeed(f"echo 'add {index}{' gyro' if gyro else ''}{' touch' if touch else ''}' > {control(user)}")
    machine.wait_until_succeeds(
        f"journalctl --sync; test $(journalctl -u stream-{user} -o cat | grep -c '^nodes {index}: ') -gt {before}"
    )
    machine.succeed("udevadm settle")
    line = machine.succeed(f"journalctl -u stream-{user} -o cat | grep '^nodes {index}: ' | tail -1").strip()
    return line.split(": ", 1)[1].split()


def remove_pad(user, index):
    machine.succeed(f"echo 'remove {index}' > {control(user)}")
    machine.succeed("udevadm settle")


def given_to(node):
    """Who a stream's node is given to by its ACL, as `user:<name>` or `group:<name>`: the one entry it names, on a node that is root's and closed to everyone else."""
    acl = machine.succeed(f"getfacl -pc {node}")
    named = re.findall(r"^(user|group):([^:]+):rw-", acl, re.M)
    closed = stat(node).startswith("root:root ") and "group::---" in acl and "other::---" in acl
    return f"{named[0][0]}:{named[0][1]}" if len(named) == 1 and closed else f"acl {acl!r}"


def held(user):
    """What the one SDL that stays in the user's stream has said since it started."""
    return machine.succeed(f"cat /home/{user}/stream-sdl-held 2>/dev/null || true")


def held_from(user, mark):
    """What the SDL that stays said after its first `mark` lines: the pads it added, as {id: path}, and the ids whose buttons it heard."""
    lines = held(user).splitlines()[mark:]
    added = dict(re.findall(r"^added id=(\d+) .* path=(\S+) ", "\n".join(lines), re.M))
    pressed = set(re.findall(r"^button id=(\d+) ", "\n".join(lines), re.M))
    return added, pressed


def held_mark(user):
    return len(held(user).splitlines())


def held_has(user, mark, nodes, count):
    """Waits until the SDL that stays has, since `mark`, added `count` pads on `nodes` and heard a button of each, and then hears no other pad's. Returns where its lines stand."""

    def has(_last):
        added, pressed = held_from(user, mark)
        ours = {pad for pad, path in added.items() if path in nodes}
        return len(ours) == count and ours <= pressed

    retry(has, 60)
    # From here on, only those pads speak.
    later = held_mark(user)
    machine.sleep(3)
    added, _ = held_from(user, mark)
    ours = {pad for pad, path in added.items() if path in nodes}
    _, pressed = held_from(user, later)
    assert pressed and pressed <= ours, (pressed, ours, held(user))
    return held_mark(user)
