# --- Input latency with somewhere for the copy's pages to go
if SWAP == "zram":
    machine.succeed("modprobe zram && echo zstd > /sys/block/zram0/comp_algorithm && echo 2G > /sys/block/zram0/disksize && mkswap /dev/zram0 && swapon /dev/zram0")
else:
    machine.succeed("dd if=/dev/zero of=/var/tmp/swap bs=1M count=1024 status=none && chmod 600 /var/tmp/swap && mkswap /var/tmp/swap && swapon /var/tmp/swap")
say("swap", machine.execute("cat /proc/swaps")[1])
write_copy()
machine.succeed(f"mkdir -p /var/tmp/disk && cp {TREE}/usr/bin/ctrlassist /var/tmp/disk/ && chmod 755 /var/tmp/disk/ctrlassist")
machine.execute("echo 1G > /sys/fs/cgroup/user.slice/memory.reclaim")
say("the copy in memory after one reclaim, nothing running it", machine.execute(f"fincore -b {COPY}; swapon --show --bytes")[1])
for name, daemon in (("mount", APP), ("disk", "/var/tmp/disk/ctrlassist"), ("runtime copy", COPY)) * 3:
    alice(
        "systemd-run --user --unit bench --collect -p StandardOutput=file:/tmp/bench.out "
        f"-p StandardError=file:/tmp/bench.err $(readlink -f $(which ctrlassist-bench)) --rate 1000 --seconds 5 --idle-seconds 1 --daemon {daemon}"
    )
    resident, reclaims = [], 0
    while True:
        time.sleep(PERIOD)
        now = show("bench", "ActiveState")
        if "ActiveState=active" not in now and "activating" not in now:
            break
        machine.execute("echo 1G > /sys/fs/cgroup/user.slice/memory.reclaim")
        reclaims += 1
        resident.append(int(machine.execute(f"fincore -bnro RES {COPY}")[1].strip() or 0))
    say(f"bench from {name}, {SWAP} swap, a reclaim each {PERIOD} s, reclaims {reclaims}, bytes of the copy in memory {min(resident)}-{max(resident)}", machine.execute("cat /tmp/bench.out; tail -5 /tmp/bench.err")[1])
    machine.execute("rm -f /tmp/bench.out /tmp/bench.err")
