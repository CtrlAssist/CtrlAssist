# Throwaway programs from the spikes for a pad's audio

Kept on this branch only, never for main: the programs that produced the findings in `docs/plans/pad-audio.md`, as they were run on 2026-12-13 and 2026-12-15, so a finding can be run again. Each is a crate of its own with an empty `[workspace]`, outside the project's workspace, lints and gates. The branch is deleted once the plan's Bluetooth steps are built.

- `native-probe`: `pipewire-native` making a virtual sink and one link. Needs `SPA_PLUGIN_DIR` and PipeWire's `libspa-0.2` at build, as TisVlay's dev shell has.
- `bt-probe`: a DualSense on Bluetooth written by its raw node. `bt-probe` sends haptics (report `0x32`) or Opus frames from a file to the speaker or the jack (`0x36`) and reads the pad's motion back; `mic` switches the microphone's stream on and saves its frames; `mute` and `mute2` write each kind of report alone and log the pad's mute bit.
- `opus-probe`: `opus-rs` encoding the frames the pad takes and decoding the microphone's; `lr` makes a tone in the left channel and then the right.
- `pulse-probe`: the `pulseaudio` crate recording a sink's monitor through PipeWire's PulseAudio server.
- `registry-probe`: from a pad's event node to its PipeWire ports with `pipewire-native`, a silent sink linked to them, and all of it made again after the server goes. Run on 2026-12-15. `restart.sh` runs it against a private server and WirePlumber with no hardware, `plain` or with the socket `held` open by `holder.py` as systemd holds it; its paths are that day's.
- `abort-probe`: a panic in one of `pipewire-native`'s loop callbacks, under `catch_unwind`, ending the process.
- `c-probe`: `registry-probe`'s restart through the `pipewire` crate and libpipewire, and with `panic` a panic in a callback of its own. Built in its `shell.nix`, which brings libclang and has that day's path to the project.
- `haptics-probe`: a tone on a DualSense's actuators over USB, measured by its microphone while `hap.py` writes the daemon's rumble reports to the raw node and `hap2.py` plays the kernel's. Run on 2026-12-15.
- `kernel-rumble`: a change to the kernel's `hid-playstation`, `fix.diff`, that gives a DualSense's actuators back to audio as a rumble ends, and `vm.nix`, which loads the driver with it or without in a virtual machine and prints the reports a fake DualSense is sent; `realvm.nix` runs `real.py` on a real one, by the test driver it builds and not in the Nix sandbox. Run on 2026-12-15; `vm.nix` has that day's path to the project. `um.py` and `um2.py` under `haptics-probe` are what a stereo program puts in four channels.

The report layouts are DS5Dongle's (MIT), read from its `src/audio.cpp` and `src/main.cpp`. `pulse-probe` is adapted from the `pulseaudio` crate's `examples/record.rs` (MIT).
