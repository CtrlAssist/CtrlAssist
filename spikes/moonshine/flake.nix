{
  description = "Spikes: a Moonshine stream's pads as a CtrlAssist setup's (docs/plans/moonshine.md)";

  # A flake of its own, so that the workspace's lock doesn't carry a fork
  # of Moonshine for work that may be thrown away.
  inputs = {
    ctrlassist.url = "path:../..";
    nixpkgs.follows = "ctrlassist/nixpkgs";

    # The fork as Moonshine has it: what the spikes are compared against.
    moonshine-main = {
      url = "github:CtrlAssist/moonshine/main";
      inputs.nixpkgs.follows = "ctrlassist/nixpkgs";
    };
  };

  outputs =
    {
      self,
      nixpkgs,
      ctrlassist,
      moonshine-main,
    }:
    let
      system = "x86_64-linux";
      pkgs = nixpkgs.legacyPackages.${system};
      ours = ctrlassist.packages.${system};
      harness =
        { name, moonshine, script }:
        pkgs.callPackage ./harness.nix {
          inherit name moonshine script;
          inherit (ours) fixture sdl-probe;
          package = ours.default;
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
      };
    };
}
