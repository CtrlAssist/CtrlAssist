#!/usr/bin/env bash
# Throwaway: sends each path given (bytes joined by commas, a word each path; `-` sends
# none) and then plays one click to the pad and prints how its capture heard it, with no
# node of PipeWire's between: a click heard again is the pad's own doing.
set -euo pipefail
node=$1; shift
src=$(pw-dump | jq -r '.[] | select(.type=="PipeWire:Interface:Node" and (.info.props["node.name"]//""|test("alsa_input.*DualSense"))) | .info.props["node.name"]')
sink=$(pw-dump | jq -r '.[] | select(.type=="PipeWire:Interface:Node" and (.info.props["node.name"]//""|test("alsa_output.*DualSense"))) | .info.props["node.name"]')
for path in "$@"; do
  [ "$path" = - ] || python3 factory.py "$node" 06 04 ${path//,/ } >/dev/null
  pw-record --target "$src" --rate 48000 --channels 2 heard.wav & r=$!
  sleep 0.6; pw-play --target "$sink" ../delay/click.wav; kill -INT $r; wait $r 2>/dev/null || true
  echo "after $path:"; python3 ../delay/peaks.py heard.wav | sed 's/^/  /'
done
