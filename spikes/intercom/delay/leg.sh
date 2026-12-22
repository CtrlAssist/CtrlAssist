#!/usr/bin/env bash
# Throwaway: one leg of a wired loop timed in the graph's own time. A click is played to
# a sink; a recorder of two channels, linked by hand, takes that sink's monitor in its
# left and a source's capture in its right, so the right's lag behind the left is the way
# from the graph out by the one card and back in by the other, with no clock but the graph's.
# Args: a part of the sink's name, a part of the source's name, how many takes, the quantum.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd); cd "$here"
node() { pw-dump | jq -r --arg c "$1" --arg m "$2" '.[] | select(.type=="PipeWire:Interface:Node" and .info.props["media.class"]==$c and (.info.props["node.name"]//""|test($m))) | .info.props["node.name"]' | head -1; }
sink=$(node Audio/Sink "$1"); source=$(node Audio/Source "$2"); takes=${3:-3}; q=${4:-64}
[ -f click.wav ] || python3 click.py
for n in $(seq "$takes"); do
  pw-record --target 0 --latency "$q" --rate 48000 --channels 2 -P '{ node.name = spike_rec }' leg.wav & rec=$!
  until pw-link -i | grep -q 'spike_rec:input_FR'; do :; done
  pw-link "$sink:monitor_FL" spike_rec:input_FL; pw-link "$source:capture_FL" spike_rec:input_FR
  pw-play --latency "$q" --target "$sink" click.wav
  kill -INT $rec; wait $rec 2>/dev/null || true
  python3 lag2.py leg.wav
done
