{
  description = "Spikes: a Moonshine stream's pads as a CtrlAssist setup's (docs/plans/moonshine.md)";

  # A flake of its own, so that the workspace's lock doesn't carry a fork
  # of Moonshine for work that may be thrown away.
  inputs = {
    ctrlassist.url = "path:../..";
    nixpkgs.follows = "ctrlassist/nixpkgs";

    # CtrlAssist as committed when the harness was, for fast.nix to stand on:
    # built once, where the working tree is built at every change.
    ctrlassist-base = {
      url = "github:CtrlAssist/CtrlAssist/405cd1f";
      inputs.nixpkgs.follows = "ctrlassist/nixpkgs";
    };

    # The fork as Moonshine has it: what the spikes are compared against.
    moonshine-main = {
      url = "github:CtrlAssist/moonshine/main";
      inputs.nixpkgs.follows = "ctrlassist/nixpkgs";
    };

    # A session's devices its user's own by the tag, and its client pads
    # withheld by an option.
    moonshine-tag = {
      url = "github:CtrlAssist/moonshine/spike/tag";
      inputs.nixpkgs.follows = "ctrlassist/nixpkgs";
    };

    # The same, with a remapper on the host asked which of a session's client
    # pads it has, in place of the option.
    moonshine-claim = {
      url = "github:CtrlAssist/moonshine/spike/claim";
      inputs.nixpkgs.follows = "ctrlassist/nixpkgs";
    };

    # The same, with a session's devices given to its user by an ACL.
    moonshine-acl = {
      url = "github:CtrlAssist/moonshine/spike/acl";
      inputs.nixpkgs.follows = "ctrlassist/nixpkgs";
    };

    # The same, with a client's pads handed to the daemon and nothing taken
    # into a sandbox for its tag alone.
    moonshine-handoff = {
      url = "github:CtrlAssist/moonshine/spike/handoff";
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
      moonshine-tag,
      moonshine-claim,
      moonshine-acl,
      moonshine-handoff,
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
        # By the tag: see the plan's spike A.
        tag = harness {
          name = "tag";
          moonshine = moonshine-tag.packages.${system}.moonshine;
          script = ./tag.py;
        };
        # By a claim: see the plan's spike B.
        claim = harness {
          name = "claim";
          moonshine = moonshine-claim.packages.${system}.moonshine;
          script = ./claim.py;
        };
        # What the two left unrun, with the ACL.
        gaps = harness {
          name = "gaps";
          moonshine = moonshine-acl.packages.${system}.moonshine;
          script = ./gaps.py;
        };
        # By a hand-off: the pads closed to their own user and handed to the daemon.
        handoff = harness {
          name = "handoff";
          moonshine = moonshine-handoff.packages.${system}.moonshine;
          script = ./handoff.py;
          groups = true;
        };
        # The same where no user has a group of their own: the pads are their user's.
        # What the server itself does with a stream's pads, short of a GPU and a client.
        server = harness {
          name = "server";
          moonshine = moonshine-handoff.packages.${system}.moonshine;
          script = ./server.py;
          groups = true;
        };
        handoff-plain = harness {
          name = "handoff-plain";
          moonshine = moonshine-handoff.packages.${system}.moonshine;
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
      fast = nixpkgs.lib.genAttrs [ "tag" "claim" "gaps" "handoff" "handoff-plain" "server" ] fastHarness;
    };
}
