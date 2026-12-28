{
  description = "Checks: a Moonshine stream's pads as a CtrlAssist setup's (docs/plans/moonshine.md)";

  # A flake of its own, so that the workspace's lock doesn't carry a fork
  # of Moonshine for work that may be thrown away.
  inputs = {
    ctrlassist.url = "path:../../..";
    nixpkgs.follows = "ctrlassist/nixpkgs";

    # CtrlAssist as committed when the harness was, for fast.nix to stand on:
    # built once, where the working tree is built at every change.
    ctrlassist-base = {
      url = "github:CtrlAssist/CtrlAssist/405cd1f";
      inputs.nixpkgs.follows = "ctrlassist/nixpkgs";
    };

    # The fork as Moonshine has it: what the checks are compared against.
    moonshine-main = {
      url = "github:CtrlAssist/moonshine/main";
      inputs.nixpkgs.follows = "ctrlassist/nixpkgs";
    };

    # A session's devices closed by an ACL to their own user's Moonshine, nothing taken into a
    # sandbox for its tag alone, and a sandbox's own list of raw devices.
    moonshine-isolation = {
      url = "github:CtrlAssist/moonshine/isolation";
      inputs.nixpkgs.follows = "ctrlassist/nixpkgs";
    };

    # The tail of the fork's stack, on `isolation`: a remapper on the host asked about a client's
    # pads and handed them, a client's pads' haptics sent as the Sunshine fork's PCM when it asks,
    # and the remapper told the session's PipeWire.
    moonshine-stack = {
      url = "github:CtrlAssist/moonshine/stream-sound";
      inputs.nixpkgs.follows = "ctrlassist/nixpkgs";
    };
  };

  outputs =
    {
      self,
      nixpkgs,
      ctrlassist,
      ctrlassist-base,
      moonshine-main,
      moonshine-isolation,
      moonshine-stack,
    }:
    let
      system = "x86_64-linux";
      pkgs = nixpkgs.legacyPackages.${system};
      ours = ctrlassist.packages.${system};
      harness =
        {
          name,
          moonshine,
          script,
          groups ? false,
        }:
        pkgs.callPackage ./harness.nix {
          inherit name moonshine script groups;
          inherit (ours) fixture sdl-probe;
          package = ours.default;
          module = ctrlassist.nixosModules.default;
        };
      # See fast.nix: the binaries cargo built, laid over packages built once.
      fast = import ./fast.nix {
        inherit pkgs;
        base = ctrlassist-base.packages.${system}.default;
        moonshineBase = moonshine-main.packages.${system}.moonshine;
      };
      fastHarness =
        name:
        pkgs.callPackage ./harness.nix {
          name = "${name}-fast";
          groups = name == "handoff" || name == "server";
          inherit (fast) moonshine package;
          script = if name == "handoff-plain" then ./handoff.py else ./. + "/${name}.py";
          inherit (ctrlassist-base.packages.${system}) fixture sdl-probe;
          module = ctrlassist.nixosModules.default;
        };
    in
    {
      checks.${system} = {
        # Moonshine unchanged: shows what the plan's "What was found" says.
        baseline = harness {
          name = "baseline";
          moonshine = moonshine-main.packages.${system}.moonshine;
          script = ./baseline.py;
        };
        # What the fork changes that stands with no remapper, with a group for each user's
        # Moonshine and with none.
        isolation = harness {
          name = "isolation";
          moonshine = moonshine-isolation.packages.${system}.moonshine;
          script = ./isolation.py;
          groups = true;
        };
        isolation-plain = harness {
          name = "isolation-plain";
          moonshine = moonshine-isolation.packages.${system}.moonshine;
          script = ./isolation.py;
        };
        # By a hand-off: the pads closed to their own user and handed to the daemon.
        handoff = harness {
          name = "handoff";
          moonshine = moonshine-stack.packages.${system}.moonshine;
          script = ./handoff.py;
          groups = true;
        };
        # What the server itself does with a stream's pads, short of a GPU and a client.
        server = harness {
          name = "server";
          moonshine = moonshine-stack.packages.${system}.moonshine;
          script = ./server.py;
          groups = true;
        };
        # The same where no user has a group of their own: the pads are their user's.
        handoff-plain = harness {
          name = "handoff-plain";
          moonshine = moonshine-stack.packages.${system}.moonshine;
          script = ./handoff.py;
        };
      };

      # What fast.nix's Moonshine is built in, so that it links what the
      # machine has: Moonshine's own shell is of its own nixpkgs.
      devShells.${system}.moonshine = pkgs.mkShell {
        inputsFrom = [ moonshine-main.packages.${system}.moonshine ];
        SHADERC_LIB_DIR = "${pkgs.lib.getLib pkgs.shaderc}/lib";
      };

      # `nix build --impure .#fast.<check>`; see fast.nix.
      fast = nixpkgs.lib.genAttrs [ "handoff" "handoff-plain" "server" ] fastHarness;
    };
}
