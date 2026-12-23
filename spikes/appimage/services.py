# --- Running at all
say("size", machine.succeed(f"stat -c %s {APP}").strip())
say("fusermount on the path", alice("which fusermount; which fusermount3")[1].replace("\n", " | "))
say("--version by FUSE", alice(f"{APP} --version"))
assert alice(f"{APP} --version")[0] == 0, "the AppImage does not mount here"
say("status with no daemon", alice(f"{APP} status"))
say("--version by extract-and-run", alice(f"{APP} --appimage-extract-and-run --version"))
say("--version with no fusermount", alice(f"PATH=/nonexistent {APP} --version"))
say("mounts, directories left after", (mounts(), dirs()))
say("time by FUSE", alice(f"time {APP} --version")[1].split("\n"))
say("time by extract-and-run", alice(f"time {APP} --appimage-extract-and-run --version")[1].split("\n"))

# --- Units and bus files in the runtime directory
say("bus asked with no files", ask())
units("")
say("bus asked, files written, nothing reloaded", ask())
say("ReloadConfig", alice(f"{BUS} ReloadConfig"))
say("bus asked after ReloadConfig, systemd not reloaded", ask())
alice("systemctl --user stop ctrlassist-daemon")
say("systemd reload", alice("systemctl --user daemon-reload"))
say("bus asked after both", ask())
say("status at once", alice(f"{APP} status"))
say("unit", show("ctrlassist-daemon", "ActiveState", "FragmentPath", "MainPID", "NRestarts"))
say("its control group", alice("systemctl --user status ctrlassist-daemon --no-pager | grep -A6 CGroup")[1])
say("a verb that acts, daemon stopped first", (alice("systemctl --user stop ctrlassist-daemon")[0], alice(f"{APP} reload")))

# --- A setup, and stopping under each KillMode
machine.succeed("systemd-run --unit pad-one ctrlassist-fixture fake-pad --name 'Fixture One' --pulse 20")
machine.succeed("systemd-run --unit pad-two ctrlassist-fixture fake-hid --pulse 20")
machine.wait_until_succeeds("ctrlassist-fixture pads | grep -c '^pad ' | grep -x 2")
machine.succeed("udevadm settle")
machine.succeed("printf '%s\\n' 'mode = \"priority\"' 'primary = \"02:00:00:00:00:01\"' 'assist = \"model:1209:5eed\"' > /tmp/couch.toml")
time.sleep(1)
say("pads", alice(f"{APP} pads"))
say("profile put", alice(f"{APP} profile put /tmp/couch.toml"))

say("the runtime directory's mount", machine.execute("findmnt -no FSTYPE,OPTIONS /run/user/1000; ls -l " + COPY)[1])

for mode, program in (("control-group", APP), ("mixed", APP), ("process", APP), ("control-group", COPY)):
    units(mode, program)
    alice("systemctl --user stop ctrlassist-daemon; systemctl --user reset-failed ctrlassist-daemon; systemctl --user daemon-reload")
    results = []
    for turn in range(6):
        before_mounts = (mounts(), dirs())
        asked = ask()[0]
        started = alice(f"{APP} start couch")
        is_running = running()
        group = "/sys/fs/cgroup" + show("ctrlassist-daemon", "ControlGroup").split("=", 1)[1]
        # The daemon's pages of the binary put out of memory, so that what
        # it runs as it stops is read from the mount again.
        if turn % 2:
            machine.execute(f"echo 1G > {group}/memory.reclaim")
        machine.execute("journalctl --sync; journalctl --rotate; journalctl --vacuum-time=1s")
        began = time.monotonic()
        alice("systemctl --user stop ctrlassist-daemon")
        took = round(time.monotonic() - began, 2)
        end = show("ctrlassist-daemon", "Result", "ExecMainCode", "ExecMainStatus")
        said = journal()
        machine.execute("udevadm settle")
        virtual = machine.execute("ctrlassist-fixture pads | grep -c 'CtrlAssist Virtual'")[1].strip()
        time.sleep(0.5)
        results.append((asked, started[0], is_running, bool(turn % 2), took, end, "stopped" in said, virtual, before_mounts, (mounts(), dirs())))
        alice("systemctl --user reset-failed ctrlassist-daemon")
    for result in results:
        say(f"stop, KillMode={mode}, {program} (asked, started, running, reclaimed, seconds, end, said stopped, virtual pads left, mounts before, after)", result)
    say(f"last journal, KillMode={mode}", journal(lines=12))
    machine.execute("grep mount_ctrlas /proc/mounts | cut -d' ' -f2 | while read m; do ls $m >/dev/null 2>&1 || { echo stale $m; umount -l $m; }; done; rmdir /tmp/.mount_ctrlas* 2>/dev/null")
say("coredumps", machine.execute("coredumpctl list --no-pager 2>&1 | tail -15")[1])

# --- A daemon that dies
units("process")
alice("systemctl --user daemon-reload")
ask()
pid = show("ctrlassist-daemon", "MainPID").split("=")[1]
machine.execute(f"kill -9 {pid}")
time.sleep(3)
say("after kill -9", (show("ctrlassist-daemon", "ActiveState", "NRestarts", "MainPID"), alice(f"{APP} status"), mounts(), dirs()))

# --- The file moved and replaced as the daemon runs
alice(f"mv {APP} {APP}.old")
say("file moved, daemon still answers", alice(f"{APP}.old status"))
group = "/sys/fs/cgroup" + show("ctrlassist-daemon", "ControlGroup").split("=", 1)[1]
machine.execute(f"echo 1G > {group}/memory.reclaim")
say("moved and reclaimed, start a setup", (alice(f"{APP}.old start couch"), show("ctrlassist-daemon", "ActiveState")))
alice("systemctl --user restart ctrlassist-daemon")
time.sleep(1)
say("restarted with the file gone", (show("ctrlassist-daemon", "ActiveState", "SubState", "Result"), journal(lines=4)))
alice(f"mv {APP}.old {APP}; systemctl --user stop ctrlassist-daemon; systemctl --user reset-failed ctrlassist-daemon")
ask()
alice(f"cp {APP} {APP}.new && mv {APP}.new {APP}")
machine.execute(f"echo 1G > {group}/memory.reclaim")
say("file replaced by a rename under it", (alice(f"{APP} setups"), show("ctrlassist-daemon", "ActiveState")))

# --- The window
alice(f"systemd-run --user --unit window -E WAYLAND_DISPLAY=wayland-0 {APP}")
time.sleep(4)
say("window", (show("window", "ActiveState", "Result"), alice(f"busctl --user list | grep -o '^{ID}[A-Za-z.]*'")[1].split("\n"), journal("window", 8)))
say("mounts before the window stops", mounts())
alice("systemctl --user stop window")
time.sleep(1)
say("window stopped, default KillMode", (show("window", "Result", "ExecMainStatus"), mounts()))

# --- The session's end, with the daemon running from the mount
machine.execute("grep mount_ctrlas /proc/mounts | cut -d' ' -f2 | while read m; do ls $m >/dev/null 2>&1 || umount -l $m; done")
units("process")
alice("systemctl --user daemon-reload")
ask()
say("daemon up, mounts before logout", (show("ctrlassist-daemon", "ActiveState"), mounts()))
say("runtime files before logout", machine.execute("ls /run/user/1000/systemd/user /run/user/1000/dbus-1/services")[1].split())
machine.execute("systemctl stop cage-tty1; loginctl terminate-user alice")
for _ in range(40):
    if machine.execute("test -e /run/user/1000")[0]:
        break
    time.sleep(0.5)
say("runtime directory after logout", machine.execute("ls -d /run/user/1000 2>&1")[1])
say("mounts, directories after logout", (mounts(), dirs()))
