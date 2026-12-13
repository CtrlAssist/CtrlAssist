# The checks again from binaries cargo built in the two working trees, for
# working on a spike: a change costs a cargo build and the machine's run,
# not both projects built from nothing. Impure, and never what a result is
# recorded from: `--impure`, with
#
#   SPIKE_CTRLASSIST  the CtrlAssist workspace's target directory of the build
#                     to take (`.../target/debug`)
#   SPIKE_MOONSHINE   the Moonshine checkout, built with `cargo build -p moonshine-tools`
#
# Each stands on a package built purely once: CtrlAssist as packaged at
# `base`, and Moonshine as its `main` has it. Only the binaries the spikes
# change are laid over them, and Moonshine's udev rules.
{
  pkgs,
  base,
  moonshineBase,
}:
let
  ours = builtins.getEnv "SPIKE_CTRLASSIST";
  theirs = builtins.getEnv "SPIKE_MOONSHINE";
  built = path: builtins.path { inherit path; };
in
{
  package = pkgs.runCommand "ctrlassist-fast" { } ''
    cp -r --no-preserve=mode ${base} $out
    install -m755 ${built "${ours}/ctrlassist"} $out/bin/ctrlassist
    chmod 755 $out/bin/*
    # Its units and bus files name the package they were built in.
    grep -rlF ${base} $out --exclude-dir=bin | xargs -r sed -i "s|${base}|$out|g"
  '';

  moonshine = pkgs.runCommand "moonshine-fast" { } ''
    cp -r --no-preserve=mode ${moonshineBase} $out
    install -m755 ${built "${theirs}/target/debug/moonshine-sandbox-test"} $out/bin/moonshine-sandbox-test
    install -m755 ${built "${theirs}/target/debug/moonshine-pad-test"} $out/bin/moonshine-pad-test
    install -m755 ${built "${theirs}/target/debug/moonshine-session-test"} $out/bin/moonshine-session-test
    chmod 755 $out/bin/*
    install -m644 ${built "${theirs}/dist/60-moonshine.rules"} $out/lib/udev/rules.d/60-moonshine.rules
    install -m644 ${built "${theirs}/dist/72-moonshine-isolation.rules"} $out/lib/udev/rules.d/72-moonshine-isolation.rules
    install -m755 ${built "${theirs}/dist/moonshine-device-owner"} $out/lib/udev/moonshine-device-owner
    substituteInPlace $out/lib/udev/rules.d/60-moonshine.rules $out/lib/udev/rules.d/72-moonshine-isolation.rules \
      --replace-quiet /usr/lib/udev/moonshine-device-owner $out/lib/udev/moonshine-device-owner
    substituteInPlace $out/lib/udev/moonshine-device-owner \
      --replace-quiet SETFACL=setfacl SETFACL=${pkgs.acl}/bin/setfacl \
      --replace-quiet ID=id ID=${pkgs.coreutils}/bin/id
  '';
}
