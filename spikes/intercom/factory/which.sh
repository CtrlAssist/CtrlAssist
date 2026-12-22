#!/usr/bin/env bash
# Throwaway: sends each path given (its twenty bytes in hex, a word each path, bytes joined
# by commas) and says what the pad's capture then holds of a click played to it.
set -euo pipefail
node=$1; shift
src=$(pw-dump | jq -r '.[] | select(.type=="PipeWire:Interface:Node" and (.info.props["node.name"]//""|test("alsa_input.*DualSense"))) | .info.props["node.name"]')
sink=$(pw-dump | jq -r '.[] | select(.type=="PipeWire:Interface:Node" and (.info.props["node.name"]//""|test("alsa_output.*DualSense"))) | .info.props["node.name"]')
for path in "$@"; do
  python3 factory.py "$node" 06 04 ${path//,/ } >/dev/null
  pw-record --target "$src" --rate 48000 --channels 2 which.wav & r=$!
  sleep 0.6; pw-play --target "$sink" ../delay/click.wav; kill -INT $r; wait $r 2>/dev/null || true
  python3 - "$path" <<'PY'
import struct, sys, wave
w = wave.open("which.wav"); n = w.getnframes()
x = [abs(v) for v in struct.unpack("<%dh" % (n * 2), w.readframes(n))[0::2]]
zeros = sum(1 for v in x if v == 0) * 100 // len(x)
what = "what is played" if max(x) > 20000 and zeros > 90 else "the microphone" if max(x) > 300 else "nothing"
print(f"{sys.argv[1]}: peak {max(x)}, exact zeros {zeros}%: {what}")
PY
done
