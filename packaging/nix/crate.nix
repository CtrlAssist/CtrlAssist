# One workspace crate's binaries as a package, built with the consumer's
# compiler. Used for the pieces the virtual machine checks need before the
# full package exists.
{
  lib,
  rustPlatform,
  pkg-config,
  udev,
  llvmPackages,
  coreutils,
  systemd,
  # The crate to build, and the binary to call its main program.
  crate,
  mainProgram,
  # systemd units to install beside it, with their program paths pointed
  # at this package.
  systemdUnits ? [ ],
  # udev rules to install beside it, with the programs they run pointed
  # at the store.
  udevRules ? [ ],
  # The crate's features to build with, and the libraries they link.
  features ? [ ],
  extraBuildInputs ? [ ],
}:
rustPlatform.buildRustPackage {
  pname = mainProgram;
  version = (lib.importTOML ../../Cargo.toml).workspace.package.version;

  # An explicit list, so a change to docs or packaging doesn't rebuild it.
  src = lib.fileset.toSource {
    root = ../..;
    fileset = lib.fileset.unions [
      ../../Cargo.toml
      ../../Cargo.lock
      ../../.cargo
      ../../crates
    ];
  };
  cargoLock = {
    lockFile = ../../Cargo.lock;
    # The dependencies from git: evdev and the PipeWire client from the
    # project's forks, at the commits the root Cargo.toml pins. Changed
    # with those pins; one crate stands for every one of its repository.
    outputHashes."evdev-0.13.2" = "sha256-/bezu9rIIBthpGEuhalEvl1FoN43Ro4Q3oulDt2e7XU=";
    outputHashes."pipewire-native-0.2.0" = "sha256-nNdgld0xDBUBgG+woWl6pnfi1hNPegGrZU6v9qEGX78=";
  };

  cargoBuildFlags = [
    "--package"
    crate
  ]
  ++ lib.optionals (features != [ ]) [
    "--features"
    (lib.concatStringsSep "," features)
  ];
  # The workspace's tests run in the dev shell and in CI, not here.
  doCheck = false;

  nativeBuildInputs = [ pkg-config ];
  # Builds the filter for the microphone's helper, where that is the crate:
  # without nixpkgs' wrapper, whose flags are for the machine and not for
  # the kernel's.
  env.CTRLASSIST_BPF_CLANG = "${llvmPackages.clang-unwrapped}/bin/clang";
  # libudev, and libsystemd for the hiding service's session check.
  buildInputs = [ udev ] ++ extraBuildInputs;

  postInstall =
    lib.concatMapStrings (unit: ''
      install -Dm644 ${unit} $out/lib/systemd/system/${baseNameOf unit}
      substituteInPlace $out/lib/systemd/system/${baseNameOf unit} --replace-quiet /usr/bin/ $out/bin/
    '') systemdUnits
    + lib.concatMapStrings (rule: ''
      install -Dm644 ${rule} $out/lib/udev/rules.d/${baseNameOf rule}
      substituteInPlace $out/lib/udev/rules.d/${baseNameOf rule} \
        --replace-quiet /usr/bin/udevadm ${systemd}/bin/udevadm \
        --replace-quiet /usr/bin/ ${coreutils}/bin/
    '') udevRules;

  meta.mainProgram = mainProgram;
}
