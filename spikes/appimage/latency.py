# --- Input latency: the daemon from the mount, and from the disk
machine.succeed(f"mkdir -p /var/tmp/disk && cp {TREE}/usr/bin/ctrlassist /var/tmp/disk/ && chmod 755 /var/tmp/disk/ctrlassist")
alice("systemctl --user stop ctrlassist-daemon")
for reclaim in (False, True):
    for name, daemon in (("mount", APP), ("disk", "/var/tmp/disk/ctrlassist"), ("runtime copy", COPY)) * 3:
        alice(
            "systemd-run --user --unit bench --collect -p MemoryAccounting=yes -p StandardOutput=file:/tmp/bench.out "
            f"-p StandardError=file:/tmp/bench.err $(readlink -f $(which ctrlassist-bench)) --rate 1000 --seconds 5 --idle-seconds 1 --daemon {daemon}"
        )
        while True:
            time.sleep(0.2)
            state = show("bench", "ActiveState", "ControlGroup")
            if "ActiveState=active" not in state and "activating" not in state:
                break
            if reclaim:
                machine.execute("echo 1G > /sys/fs/cgroup" + state.split("ControlGroup=")[1].strip() + "/memory.reclaim")
        say(f"bench from {name}, reclaimed four times a second: {reclaim}", machine.execute("cat /tmp/bench.out; tail -5 /tmp/bench.err")[1])
        machine.execute("rm -f /tmp/bench.out /tmp/bench.err")
