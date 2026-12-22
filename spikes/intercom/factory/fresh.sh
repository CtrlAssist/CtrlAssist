#!/usr/bin/env bash
# Throwaway: a DualSense made as just plugged in, by its hub's port having its power cut
# and given back (uhubctl, a hub that switches each port's power, and its USB node the
# seat user's to write). Waits for the pad's sound card and raw node, turns the card up,
# sets the desktop's volumes for it to their full, and prints the raw node.
# Args: the hub (1-9) and the port; `-` for both only sets up a pad already there. OFF is
# how many seconds the port stays without power, 2 if not set.
set -euo pipefail
if [ "$1" != - ]; then
  uhubctl -S -e -l "$1" -p "$2" -a off >/dev/null; sleep "${OFF:-2}"
  uhubctl -S -e -l "$1" -p "$2" -a on >/dev/null
fi
for _ in $(seq 60); do
  node=$(for n in /sys/class/hidraw/*; do if grep -q 0CE6 "$n/device/uevent" 2>/dev/null; then basename "$n"; fi; done | head -1)
  card=$(awk '/DualSense/ && /USB-Audio/ {print $1; exit}' /proc/asound/cards)
  ids=$(pw-dump 2>/dev/null | jq -r '.[] | select(.type=="PipeWire:Interface:Node" and (.info.props["node.name"]//""|test("alsa_.*DualSense"))) | .id' | tr '\n' ' ')
  if [ -n "$node" ] && [ -n "$card" ] && [ "$(wc -w <<<"$ids")" -ge 2 ]; then break; fi
  sleep 0.25
done
[ -n "${node:-}" ] && [ -n "${card:-}" ] || { echo "the pad didn't come back" >&2; exit 1; }
amixer -c "$card" cset numid=4 100 >/dev/null
for n in $ids; do wpctl set-volume "$n" 1.0; done
sleep 0.5
echo "/dev/$node"
