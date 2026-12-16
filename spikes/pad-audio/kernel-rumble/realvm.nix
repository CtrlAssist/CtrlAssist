let f = builtins.getFlake "git+file:///home/ruffsl/ws/CtrlAssist/src/CtrlAssist"; pkgs = import f.inputs.nixpkgs { system = "x86_64-linux"; };
  kp = pkgs.linuxPackages_7_3.callPackage ({ stdenv, kernel }: stdenv.mkDerivation {
    name = "hid-playstation-patched"; src = kernel.src; nativeBuildInputs = kernel.moduleBuildDependencies; patches = [ ./fix.diff ];
    buildPhase = "cd drivers/hid; mkdir m; cp hid-playstation.c hid-ids.h m/; echo 'obj-m := hid-playstation.o' > m/Makefile; make -C ${kernel.dev}/lib/modules/${kernel.modDirVersion}/build M=$PWD/m modules";
    installPhase = "install -D m/hid-playstation.ko $out/hid-playstation.ko";
  }) { };
in (pkgs.testers.runNixOSTest {
  name = "dualsense-real";
  nodes.machine = { pkgs, ... }: {
    boot.kernelPackages = pkgs.linuxPackages_7_3; hardware.enableAllFirmware = false;
    virtualisation.qemu.package = pkgs.lib.mkForce pkgs.qemu_kvm;
    virtualisation.qemu.options = [ "-device qemu-xhci,id=padbus" "-device usb-host,bus=padbus.0,hostbus=1,hostport=1" ];
    virtualisation.memorySize = 2048; environment.systemPackages = [ pkgs.python3 pkgs.alsa-utils ];
  };
  testScript = ''
    machine.wait_for_unit("multi-user.target")
    machine.copy_from_host("${./real.py}", "/tmp/real.py")
    machine.wait_until_succeeds("grep -q DualSense /proc/asound/cards", timeout=60)
    print("REAL kernel " + machine.succeed("uname -r").strip())
    print(machine.succeed("python3 /tmp/real.py stock 2>&1 || true"))
    machine.succeed("rmmod hid-playstation && insmod ${kp}/hid-playstation.ko")
    print("REAL loaded " + machine.succeed("cat /sys/module/hid_playstation/taint").strip())
    print(machine.succeed("python3 /tmp/real.py patched 2>&1 || true"))
    print(machine.succeed("dmesg | grep -iE 'playstation|usb 1' | tail -12"))
  '';
}).driver
