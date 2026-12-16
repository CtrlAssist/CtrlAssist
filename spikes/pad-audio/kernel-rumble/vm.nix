{ patched }:
let f = builtins.getFlake "git+file:///home/ruffsl/ws/CtrlAssist/src/CtrlAssist"; pkgs = import f.inputs.nixpkgs { system = "x86_64-linux"; };
in pkgs.testers.runNixOSTest {
  name = "dualsense-rumble-${if patched then "patched" else "stock"}";
  nodes.machine = { pkgs, ... }: {
    boot.kernelPackages = pkgs.linuxPackages_7_3;
    boot.kernelModules = [ "uhid" ];
    boot.extraModulePackages = pkgs.lib.optional patched (pkgs.linuxPackages_7_3.callPackage ({ stdenv, kernel }: stdenv.mkDerivation {
      name = "hid-playstation-patched"; src = kernel.src; nativeBuildInputs = kernel.moduleBuildDependencies; patches = [ ./fix.diff ];
      buildPhase = "cd drivers/hid; mkdir m; cp hid-playstation.c hid-ids.h m/; echo 'obj-m := hid-playstation.o' > m/Makefile; make -C ${kernel.dev}/lib/modules/${kernel.modDirVersion}/build M=$PWD/m modules";
      installPhase = "install -D m/hid-playstation.ko $out/lib/modules/${kernel.modDirVersion}/updates/hid-playstation.ko";
    }) { });
    environment.systemPackages = [ pkgs.python3 ];
  };
  testScript = ''
    machine.wait_for_unit("multi-user.target")
    machine.copy_from_host("${./fake.py}", "/tmp/fake.py"); machine.copy_from_host("${./desc.hex}", "/tmp/desc.hex")
    print("DRIVER " + machine.succeed("uname -r; modinfo -n hid-playstation").replace("\n", " "))
    for version in ["0215", "0200"]:
        for line in machine.succeed(f"python3 /tmp/fake.py /tmp/desc.hex {version} 2>&1 || true").splitlines():
            print(f"RESULT {version} {line}")
    print("KMSG " + machine.succeed("dmesg | grep -i playstation | tail -4 || true"))
  '';
}
