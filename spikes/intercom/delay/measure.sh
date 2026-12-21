#!/usr/bin/env bash
# Throwaway: the delay from a DualSense's microphone to its own headphones through
# level-probe's node, by an earcup held against the microphone. A click is played to
# the pad; the microphone hears it, and hears it again each time it has gone round.
# Args: the level, then the quanta to ask for (`default` asks for none).
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
probe=$here/../level-probe/target/debug/level-probe
sink=$(pw-dump | jq -r '.[] | select(.type=="PipeWire:Interface:Node" and (.info.props["node.name"]//""|test("alsa_output.*DualSense"))) | .info.props["node.name"]')
source=$(pw-dump | jq -r '.[] | select(.type=="PipeWire:Interface:Node" and (.info.props["node.name"]//""|test("alsa_input.*DualSense"))) | .info.props["node.name"]')
level=$1; shift
cd "$here"; [ -f click.wav ] || python3 click.py
for q in "$@"; do
  : > ctl.txt
  if [ "$q" = default ]; then args=(Audio/Sink/Internal); else args=(Audio/Sink/Internal "$q"); fi
  (tail -f -n +1 ctl.txt | "$probe" "${args[@]}" > probe.log 2>&1) &
  sleep 2; echo "$level" >> ctl.txt; sleep 0.5
  pw-record --target "$source" --rate 48000 --channels 2 "rec-$q.wav" & rec=$!
  sleep 0.7; pw-play --target "$sink" click.wav
  sleep 0.3; kill -INT $rec; wait $rec 2>/dev/null || true
  quantum=$(pw-top -b -n 2 | grep "$source" | tail -1 | awk '{print $3}')
  echo "asked $q, ran at $quantum, level $level: $(grep -c linking probe.log) links"
  python3 peaks.py "rec-$q.wav"
  echo 0 >> ctl.txt; echo q >> ctl.txt; sleep 1; pkill -f 'tail -f -n +1 ctl.txt' || true; sleep 0.5
done
