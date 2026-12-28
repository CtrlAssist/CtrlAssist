# The toolchain the three programs that run in the browser are built
# with: the project's own compiler with the wasm target added, and
# wasm-bindgen's tool. Pinned by the project's flake.lock.
let
  lock = (builtins.fromJSON (builtins.readFile ../../flake.lock)).nodes;
  fetch =
    node:
    fetchTarball {
      url = "https://github.com/${node.locked.owner}/${node.locked.repo}/archive/${node.locked.rev}.tar.gz";
      sha256 = node.locked.narHash;
    };
  pkgs = import (fetch lock.nixpkgs) {
    overlays = [ (import (fetch lock.rust-overlay)) ];
  };
  rust = (pkgs.rust-bin.fromRustupToolchainFile ../../rust-toolchain.toml).override {
    targets = [ "wasm32-unknown-unknown" ];
  };
in
pkgs.mkShell {
  packages = [
    rust
    pkgs.wasm-bindgen-cli
    pkgs.binaryen
  ];
}
