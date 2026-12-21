#!/usr/bin/env bash
# Throwaway: the delay round a loop through level-probe's node, by a click that goes
# round. A click is played to the sink; the source hears it (a headset's microphone
# from its own earcups, or a cable), and hears it again each time it has been round.
# Args: the level, then the quanta to ask for. SOURCE and SINK are a part of each
# node's name (DualSense if not set); the cards' numbers are read for their state.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
probe=$here/../level-probe/target/debug/level-probe
SOURCE=${SOURCE:-DualSense}; SINK=${SINK:-DualSense}
node() { pw-dump | jq -r --arg c "$1" --arg m "$2" '.[] | select(.type=="PipeWire:Interface:Node" and .info.props["media.class"]==$c and (.info.props["node.name"]//""|test($m))) | .info.props["node.name"]' | head -1; }
card() { pw-dump | jq -r --arg n "$1" '.[] | select(.type=="PipeWire:Interface:Node" and .info.props["node.name"]==$n) | .info.props["api.alsa.pcm.card"] // .info.props["alsa.card"]'; }
sink=$(node Audio/Sink "$SINK"); source=$(node Audio/Source "$SOURCE")
pc=$(card "$sink"); cc=$(card "$source")
level=$1; shift
cd "$here"; [ -f click.wav ] || python3 click.py
for q in "$@"; do
  # Suspended first, so each card is opened at this quantum and takes its period from it.
  while pw-dump | jq -e --arg a "$sink" --arg b "$source" '[.[] | select(.type=="PipeWire:Interface:Node" and (.info.props["node.name"]==$a or .info.props["node.name"]==$b)) | .info.state] | any(. != "suspended")' >/dev/null; do sleep 1; done
  : > ctl.txt
  (tail -f -n +1 ctl.txt | PROBE_SOURCE="$SOURCE" PROBE_SINK="$SINK" "$probe" Audio/Sink/Internal "$q" > probe.log 2>&1) &
  sleep 2; echo "$level" >> ctl.txt; sleep 0.5
  pw-record --target "$source" --rate 48000 --channels 2 "rec-$q.wav" & rec=$!
  sleep 0.7; pw-play --latency "$q" --target "$sink" click.wav & play=$!
  sleep 1.2
  quantum=$(pw-top -b -n 2 | grep "$source" | tail -1 | awk '{print $3}')
  p=$(grep -E 'period_size|buffer_size' /proc/asound/card$pc/pcm0p/sub0/hw_params | tr '\n' ' '); ps=$(grep -E '^delay|^avail ' /proc/asound/card$pc/pcm0p/sub0/status | tr '\n' ' ')
  c=$(grep -E 'period_size|buffer_size' /proc/asound/card$cc/pcm0c/sub0/hw_params | tr '\n' ' '); cs=$(grep -E '^delay|^avail ' /proc/asound/card$cc/pcm0c/sub0/status | tr '\n' ' ')
  wait $play; sleep 0.3; kill -INT $rec; wait $rec 2>/dev/null || true
  echo "asked $q, ran at $quantum, level $level, $(grep -c linking probe.log) links"
  echo "  playback card$pc: $p| $ps"; echo "  capture  card$cc: $c| $cs"
  python3 peaks.py "rec-$q.wav" | sed 's/^/  /'
  echo 0 >> ctl.txt; echo q >> ctl.txt; sleep 1; pkill -f 'tail -f -n +1 ctl.txt' || true
done
