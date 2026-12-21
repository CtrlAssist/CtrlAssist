#!/usr/bin/env bash
# Throwaway: puts a DualSense's routes back by its ordinary output report, the audio
# control's capture mode and output path each changed and changed back, which was seen
# on 2026-12-21 to have the pad set its capture's and its headphones' sources again.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
for first in 40 10 00; do python3 "$here/../bits/setbits.py" "$1" $first 02; done
