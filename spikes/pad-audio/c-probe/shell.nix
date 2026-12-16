let f = builtins.getFlake "git+file:///home/ruffsl/ws/CtrlAssist/src/CtrlAssist"; pkgs = import f.inputs.nixpkgs { system = "x86_64-linux"; };
in pkgs.mkShell { nativeBuildInputs = with pkgs; [ cargo rustc pkg-config rustPlatform.bindgenHook ]; buildInputs = [ pkgs.pipewire ]; }
