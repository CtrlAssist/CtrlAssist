#!/usr/bin/env bash
# Throwaway: the pad's loop measured at a quantum of 64 with each pair of audio controls
# given, `first:second` in hex, the microphone held against an earcup. Ends by writing
# the pair the kernel's driver leaves with headphones in.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd); node=$1; shift
for pair in "$@"; do
  python3 "$here/setbits.py" "$node" "${pair%%:*}" "${pair##*:}"
  echo "== audio control ${pair%%:*}, second ${pair##*:}"
  timeout 90 "$here/../delay/measure.sh" 0.7 64 | grep channel | head -1
done
python3 "$here/setbits.py" "$node" 00 02
