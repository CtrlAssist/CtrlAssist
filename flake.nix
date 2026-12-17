{
  description = "CtrlAssist - controller assist for gaming on Linux";

  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";
    rust-overlay = {
      url = "github:oxalica/rust-overlay";
      inputs.nixpkgs.follows = "nixpkgs";
    };
    # Evaluates this flake for plain Nix: default.nix reads the pin from
    # flake.lock, so `nix-build` and `import` reach the same outputs.
    flake-compat = {
      url = "github:NixOS/flake-compat";
      flake = false;
    };
  };

  outputs =
    {
      self,
      nixpkgs,
      rust-overlay,
      ...
    }:
    let
      # x86_64 and aarch64 Linux only: the tool is built on evdev and uinput.
      # ctrlassist.cachix.org serves both.
      eachSystem =
        f:
        let
          bySystem = nixpkgs.lib.genAttrs [ "x86_64-linux" "aarch64-linux" ] f;
        in
        nixpkgs.lib.genAttrs [
          "checks"
          "devShells"
          "packages"
        ] (
          output: nixpkgs.lib.mapAttrs (_: outputs: outputs.${output}) bySystem
        );
    in
    {
      nixosModules.default = import ./packaging/nix/module.nix;

      # `pkgs.ctrlassist`, built against the consumer's nixpkgs, which is
      # what the module looks for first.
      overlays.default = final: _prev: {
        ctrlassist = final.callPackage ./packaging/nix/package.nix { };
      };
    }
    // eachSystem (
      system:
      let
        overlays = [ rust-overlay.overlays.default ];
        pkgs = import nixpkgs { inherit overlays system; };
        # The toolchain pin lives in rust-toolchain.toml, shared with rustup.
        rust = pkgs.rust-bin.fromRustupToolchainFile ./rust-toolchain.toml;
        # llvm-cov and llvm-profdata for cargo-llvm-cov, whose LLVM major
        # must match the pinned rustc's.
        llvmPkgs = pkgs.llvmPackages_23;
        # Writes the third-party license bundle (`just licenses-html`).
        # The pinned one, which keeps the Slint crates' license text.
        cargoAbout = pkgs.callPackage ./packaging/nix/cargo-about.nix { };
        # The Flatpak (`just flatpak-*`): flatpak-builder builds the
        # manifest, flatpak adds the remote and writes the bundle, and
        # flatpak-builder-tools has flatpak-cargo-generator, which turns
        # Cargo.lock into the build's sources. appstreamcli, which also
        # validates the metainfo (`just metainfo`), is what flatpak-builder
        # composes the Flatpak's metainfo with. git fetches the one crate
        # that is pinned by commit, for the generator and for the build.
        flatpakTools = with pkgs; [
          appstream
          flatpak
          flatpak-builder
          flatpak-builder-tools
          git
        ];
      in
      {
        # The oldest compiler the workspace supports, for `just msrv`: read
        # from Cargo.toml's `rust-version`, so the floor lives in one place.
        packages.msrv-rust =
          let
            floor = (builtins.fromTOML (builtins.readFile ./Cargo.toml)).workspace.package.rust-version;
            parts = builtins.length (builtins.splitVersion floor);
          in
          pkgs.rust-bin.stable.${if parts == 2 then "${floor}.0" else floor}.minimal;

        # The pieces the virtual machine checks need, each one crate's
        # binaries: the test fixture, and the hiding service by itself.
        packages.fixture = pkgs.callPackage ./packaging/nix/crate.nix {
          crate = "ctrlassist-test";
          mainProgram = "ctrlassist-fixture";
        };
        # The test crate again with its SDL probe, which links SDL3: what
        # a game built on SDL makes of a virtual pad, for the device check.
        packages.sdl-probe = pkgs.callPackage ./packaging/nix/crate.nix {
          crate = "ctrlassist-test";
          mainProgram = "ctrlassist-sdl-probe";
          features = [ "sdl-probe" ];
          extraBuildInputs = [ pkgs.sdl3 ];
        };
        packages.hider = pkgs.callPackage ./packaging/nix/crate.nix {
          crate = "ctrlassist-hider";
          mainProgram = "ctrlassist-hider";
          systemdUnits = [
            ./packaging/systemd/ctrlassist-hider.socket
            ./packaging/systemd/ctrlassist-hider.service
          ];
          udevRules = [ ./packaging/udev/72-ctrlassist-hide.rules ];
        };

        packages.mic-filter = pkgs.callPackage ./packaging/nix/crate.nix {
          crate = "ctrlassist-mic-filter";
          mainProgram = "ctrlassist-mic-filter";
          systemdUnits = [
            ./packaging/systemd/ctrlassist-mic-filter.socket
            "${./packaging/systemd}/ctrlassist-mic-filter@.service"
          ];
          extraBuildInputs = [
            pkgs.elfutils
            pkgs.zlib
          ];
        };

        # slint-viewer at the workspace's Slint version, which nixpkgs'
        # trails.
        packages.slint-viewer = pkgs.callPackage ./packaging/nix/slint-viewer.nix { };

        # CtrlAssist as it is installed, in the smaller profile.
        packages.default = pkgs.callPackage ./packaging/nix/package.nix {
          cargoProfile = "dist";
        };

        # The virtual machine checks; see docs/testing.md.
        checks.platform = pkgs.callPackage ./packaging/nix/test-platform.nix {
          fixture = self.packages.${system}.fixture;
        };
        checks.device = pkgs.callPackage ./packaging/nix/test-device.nix {
          inherit (self.packages.${system}) fixture sdl-probe;
        };
        checks.hider = pkgs.callPackage ./packaging/nix/test-hider.nix {
          inherit (self.packages.${system}) fixture hider mic-filter;
        };
        checks.hider-old-kernel = pkgs.callPackage ./packaging/nix/test-hider-old-kernel.nix {
          inherit (self.packages.${system}) fixture hider;
        };
        checks.daemon = pkgs.callPackage ./packaging/nix/test-daemon.nix {
          inherit (self.packages.${system}) fixture;
          package = self.packages.${system}.default;
          module = self.nixosModules.default;
        };
        checks.gui = pkgs.callPackage ./packaging/nix/test-gui.nix {
          package = self.packages.${system}.default;
          module = self.nixosModules.default;
        };

        # The tray's pictures for the user guide, from a Plasma session in
        # a virtual machine. Not a check: it is built when the pictures
        # are wanted (`just docs-tray-shots`).
        packages.tray-shots = pkgs.callPackage ./packaging/nix/shots-tray.nix {
          inherit (self.packages.${system}) fixture;
          package = self.packages.${system}.default;
          module = self.nixosModules.default;
        };

        # What `just flatpak-bundle` calls and nothing else, for the jobs
        # that build the bundle: the default shell builds tools from
        # source that they have no use for. cargo is for cargo-about,
        # which writes the license bundle the Flatpak installs; the build
        # itself uses the Flatpak Sdk's compiler.
        devShells.flatpak = pkgs.mkShell {
          packages = flatpakTools ++ [
            cargoAbout
            pkgs.just
            rust
          ];
        };

        # Every tool a `just` recipe or prek hook calls comes from here, so
        # the checks run the same for everyone. A tool joins this list in
        # the commit that first uses it.
        devShells.default =
          let
            # cargo-nfpm reads package metadata from Cargo.toml and calls
            # nfpm for `just package-*`; its source carries its own Nix
            # package. TisVlay's pin.
            cargoNfpmSrc = pkgs.fetchCrate {
              pname = "cargo-nfpm";
              version = "0.1.3";
              hash = "sha256-PpflbxUL6/xwqeHw2OhPLcB1fi0VLbItzhdYkLqZuP0=";
            };
            cargoNfpm = pkgs.callPackage (import "${cargoNfpmSrc}/nix/package.nix") { };
            # What the settings window loads at run time, which a build
            # doesn't link, and fontconfig, which it does (the list says
            # which); the dev shell puts it on LD_LIBRARY_PATH so `cargo
            # run` and the tests find it.
            slintRuntimeLibs = pkgs.callPackage ./packaging/nix/slint-runtime.nix { };
          in
          pkgs.mkShell {
          packages = with pkgs; [
            actionlint
            # fetches the controller database snapshot (`just update-controller-db`)
            curl
            # desktop-file-validate checks the desktop entry (`just desktop-entry`)
            desktop-file-utils
            cargo-deny
            cargo-llvm-cov
            cargo-nextest
            cargo-shear
            # The distro packages (`just package-*`). cargo-auditable embeds
            # each binary's dependency list. cargo-zigbuild and zig drive
            # the build: zig is the linker, so the binary carries an
            # explicit oldest glibc and no Nix store path as its
            # interpreter, as a plain build from this shell would. nfpm is
            # the packager cargo-nfpm calls.
            cargo-auditable
            cargoAbout
            cargoNfpm
            cargo-zigbuild
            zig
            nfpm
            # The translation templates (`just i18n-extract`): xgettext
            # reads the Rust `gettext()` calls of the settings window and
            # of the tray, slint-tr-extractor the `@tr()` strings of the
            # `.slint` files, and msgcat makes the window's template of
            # its two. msgen, msgfilter and msgfmt make the catalogs of
            # `just i18n-pseudo` and `i18n-pseudo-tray`, and msgfmt
            # compiles the tray's (`just i18n-compile`).
            gettext
            slint-tr-extractor
            # The release's supply-chain checks. cargo-cyclonedx writes one
            # SBOM per shipped binary (`just sbom`), which `just sbom-check`
            # compares with what cargo-auditable embedded, read back by
            # rust-audit-info; jq and uuidgen (util-linux) shape them.
            cargo-cyclonedx
            rust-audit-info
            jq
            util-linux
            # `just verify-assets` and `just verify-release`: gh checks the
            # attestations, bsdtar (libarchive) unpacks all three package
            # formats, and cosign runs the check for people without a
            # GitHub account.
            gh
            libarchive
            cosign
            # `just release-bump`: the version and the CHANGELOGs from the
            # commit history.
            release-plz
            # The user guide (`just docs-*`): mdBook builds it, and lychee
            # checks its local links and anchors. mdbook-mermaid renders
            # ```mermaid blocks; its JS assets are gitignored and made again
            # by `mdbook-mermaid install` at each build.
            mdbook
            mdbook-mermaid
            lychee
            just
            just-lsp
            # jstest and evtest-style tools for looking at pads by hand
            linuxConsoleTools
            lldb
            llvmPkgs.bintools-unwrapped
            # PipeWire: its `libspa-0.2` pkg-config entry says where the
            # plugin is that the daemon's PipeWire client loads, and the
            # daemon's tests start a server of their own, with WirePlumber
            pipewire
            wireplumber
            # What libbpf, which the microphone's helper has built in,
            # links; its filter is built by the clang named below.
            elfutils
            zlib
            pkg-config
            # Pins a newly added action to its commit SHA, with the
            # release in a comment (docs/build.md § CI).
            pinact
            prek
            rust
            # actionlint runs it over the workflows' `run:` lines
            shellcheck
            # sdl2-jstest: what an SDL game lists, for hardware checks of hiding
            sdl-jstest
            # SDL3 itself, which the test crate's SDL probe links
            # (`--all-features` builds it)
            sdl3
            # The settings window's UI files: slint-lsp for the editor's
            # completion and live preview, which is nixpkgs' and must be at
            # least the workspace's Slint version, and slint-viewer to
            # check and render them without the app, built at that version.
            slint-lsp
            self.packages.${system}.slint-viewer
            # TOML formatter (`just fmt`; config in .config/tombi.toml)
            tombi
            typos
            udev
            zizmor
          ]
          ++ flatpakTools
          ++ slintRuntimeLibs;

          LD_LIBRARY_PATH = pkgs.lib.makeLibraryPath slintRuntimeLibs;

          LLVM_COV = "${llvmPkgs.bintools-unwrapped}/bin/llvm-cov";
          LLVM_PROFDATA = "${llvmPkgs.bintools-unwrapped}/bin/llvm-profdata";

          # Builds the microphone's filter: without nixpkgs' wrapper, whose
          # flags are for the machine and not for the kernel's.
          CTRLASSIST_BPF_CLANG = "${pkgs.llvmPackages.clang-unwrapped}/bin/clang";

          RUST_SRC_PATH = "${rust}/lib/rustlib/src/rust/library";
        };
      }
    );
}
