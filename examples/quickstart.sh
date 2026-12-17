#!/usr/bin/env bash
# Quickstart for a built or installed `muslin` binary.
# Usage: bash examples/quickstart.sh
set -euo pipefail
cd "$(dirname "$0")/.."

MUSLIN="${MUSLIN:-muslin}"
OUT="examples/out/quickstart"
mkdir -p "$OUT"

"$MUSLIN" new "$OUT/drape.muslin" --force --name "Quickstart drape"
"$MUSLIN" open "$OUT/drape.muslin"
"$MUSLIN" simulate "$OUT/drape.muslin" \
  --steps 180 --spacing 25 \
  --save-result "$OUT/drape.sim.json" \
  --summary "$OUT/drape.summary.json" \
  --obj "$OUT/drape.obj" \
  --preview "$OUT/drape.svg"
"$MUSLIN" export "$OUT/drape.sim.json" --obj "$OUT/drape-export.obj"
"$MUSLIN" render "$OUT/drape.sim.json" --svg "$OUT/drape-render.svg" --width 1200 --height 800
echo "Outputs written to $OUT"
