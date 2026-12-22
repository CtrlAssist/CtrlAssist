#!/usr/bin/env bash
# Throwaway: search.py over the places given (first and last), with only the 24 numbers
# the third place showed to be sources, from a pad just reconnected: its card turned up
# and the desktop's volumes for it set to their full first.
set -euo pipefail
cd "$(dirname "$0")"
node=/dev/$(for n in /sys/class/hidraw/*; do if grep -q 0CE6 "$n/device/uevent" 2>/dev/null; then basename "$n"; fi; done | head -1)
card=$(awk '/DualSense/ && /USB-Audio/ {print $1; exit}' /proc/asound/cards)
amixer -c "$card" cset numid=4 100 >/dev/null; sleep 1
for n in $(pw-dump | jq -r '.[] | select(.type=="PipeWire:Interface:Node" and (.info.props["node.name"]//""|test("alsa_.*DualSense"))) | .id'); do wpctl set-volume "$n" 1.0; done
src=$(pw-dump | jq -r '.[] | select(.type=="PipeWire:Interface:Node" and (.info.props["node.name"]//""|test("alsa_input.*DualSense"))) | .info.props["node.name"]')
sink=$(pw-dump | jq -r '.[] | select(.type=="PipeWire:Interface:Node" and (.info.props["node.name"]//""|test("alsa_output.*DualSense"))) | .info.props["node.name"]')
VALUES="02 04 06 08 20 22 24 26 40 42 44 46 48 4a 80 82 84 86 88 8a 90 92 94 96" \
  python3 search.py "$node" "$src" "$sink" search-results.tsv "$1" "$2" || true
grep '^#' search-results.tsv | tail -4 | cut -c1-300
