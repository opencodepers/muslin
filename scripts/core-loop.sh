#!/usr/bin/env bash
# Run the Muslin v1.1.0 core loop end to end without editing JSON by hand.
# Draft a T-shirt from a template, edit curves/seams/internal lines/sewing, set sewing stages,
# save it to the pattern library, open it again, set avatar measurements and pose, simulate
# with staged sewing, review fit and auto-fit the pattern, retopo/decimate, render, and drive
# the same loop through batch and the headless editor.
#
# Usage: scripts/core-loop.sh [output-dir]
# Binaries: MUSLIN_BIN (default target/release/muslin), MUSLIN_EDITOR (default target/release/muslin-editor)
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
MUSLIN="${MUSLIN_BIN:-$ROOT/target/release/muslin}"
EDITOR="${MUSLIN_EDITOR:-$ROOT/target/release/muslin-editor}"
OUT="${1:-/tmp/muslin-core-loop}"
LIB="$OUT/library"

rm -rf "$OUT"
mkdir -p "$LIB"
cd "$OUT"

step() { printf '\n== %s ==\n' "$*"; }
run() { printf '$ %s\n' "$*"; "$@"; }

step "1. Draft a T-shirt from the built-in template"
run "$MUSLIN" new tshirt.muslin --template tshirt --name "Core loop tee"

step "2. Edit curves, points, internal lines, seams, pieces, tacks, pleats, sewing"
run "$MUSLIN" set-segment tshirt.muslin --piece front --segment bottom --kind cubic
run "$MUSLIN" set-point tshirt.muslin --piece front --segment bottom --field c1 --x=-320 --y 40
run "$MUSLIN" set-point tshirt.muslin --piece front --segment bottom --field c2 --x=-160 --y 40
run "$MUSLIN" add-point tshirt.muslin --piece front --segment side_right --t 0.5
run "$MUSLIN" remove-point tshirt.muslin --piece front --segment side_right_1
run "$MUSLIN" add-internal-line tshirt.muslin --piece front --id chest-guide --x1=-400 --y1 300 --x2=-80 --y2 300 --kind guide
run "$MUSLIN" remove-internal-line tshirt.muslin --piece front --line chest-guide
run "$MUSLIN" add-seam tshirt.muslin --piece front --id bottom-seam --segment bottom
run "$MUSLIN" remove-seam tshirt.muslin --piece front --seam bottom-seam
run "$MUSLIN" add-piece tshirt.muslin --id pocket --name "Chest pocket" --width 120 --height 140 --x=-700 --y 0
run "$MUSLIN" set-layer tshirt.muslin --piece pocket --layer 1
run "$MUSLIN" add-tack tshirt.muslin --id pocket-tack --piece pocket --at=-640,70 --target-piece front --target-point=-640,70
run "$MUSLIN" remove-tack tshirt.muslin --id pocket-tack
run "$MUSLIN" remove-piece tshirt.muslin --piece pocket
run "$MUSLIN" add-pleat tshirt.muslin --id test-pleat --piece front --start=-400,100 --end=-400,300 --width 40 --depth 10
run "$MUSLIN" remove-pleat tshirt.muslin --id test-pleat
run "$MUSLIN" add-sewing tshirt.muslin --id extra --piece-a front --seam-a shoulder_right --piece-b back --seam-b shoulder_right --stage 1
run "$MUSLIN" set-sewing-stage tshirt.muslin --id extra --stage 0
run "$MUSLIN" remove-sewing tshirt.muslin --id extra
run "$MUSLIN" set-sewing-stage tshirt.muslin --id shoulder-left --stage 1
run "$MUSLIN" set-sewing-stage tshirt.muslin --id sleeve-right-underarm --stage 2
run "$MUSLIN" validate tshirt.muslin

step "3. Save to the pattern library and open it again"
run "$MUSLIN" library save tshirt.muslin --dir "$LIB" --name "Core loop tee"
run "$MUSLIN" library list --dir "$LIB"
run "$MUSLIN" library open "Core loop tee" --dir "$LIB" --output reopened.muslin

step "4. Choose avatar measurements and pose, simulate, review fit, export"
run "$MUSLIN" simulate reopened.muslin --avatar --steps 20 --spacing 60 --substeps 1 --iterations 6 \
  --body-size m --body-pose a-pose --height-cm 172 --chest-cm 92 --waist-cm 74 --hip-cm 98 \
  --pose-blend a-pose:t-pose:0.2 --piece-fabric front=denim --piece-fabric back=knit-jersey \
  --pressure 10 --pressure-mode implicit --solver pbd --fabric cotton-poplin --sewing-ramp-steps 18 \
  --save-result core.sim.json --obj core.obj --fbx core.fbx --glb core.glb \
  --mesh-report core.report.json --preview core.svg

step "5. Auto-fit any pattern (baseline plus one resized candidate, keeps the best fit score)"
run "$MUSLIN" auto-fit reopened.muslin --max-iterations 1 --steps 12 --spacing 80 --substeps 1 --iterations 6 \
  --fabric cotton-poplin --body-size m --output autofit.muslin --result autofit.sim.json --report autofit.report.json

step "6. Retopology and decimation from the saved result"
run "$MUSLIN" export core.sim.json --obj-retopo core.retopo.obj --decimate 150 --mesh-report core-dec.report.json

step "7. Render the 3D studio view"
run "$MUSLIN" render-3d core.sim.json --png core.png --width 640 --height 800 \
  --camera-preset three-quarter --fabric denim --lighting studio --background clean

step "8. The same loop through a batch script (avatar, sewing stages, and render3d parity)"
cat > core.batch <<EOF
open tshirt.muslin
set_segment piece=front segment=bottom kind=cubic
set_point piece=front segment=bottom field=c1 x=-320 y=40
add_internal_line piece=front id=batch-dart x1=-400 y1=200 x2=-400 y2=320 kind=dart
remove_internal_line piece=front line=batch-dart
add_piece id=pocket width=120 height=140 x=-700 y=0
remove_piece piece=pocket
add_sewing id=batch-extra piece_a=front seam_a=shoulder_right piece_b=back seam_b=shoulder_right stage=1
set_sewing_stage id=batch-extra stage=0
remove_sewing id=batch-extra
set_sewing_stage id=shoulder-left stage=1
validate
library action=save name="Batch Tee" dir=$LIB
library action=list dir=$LIB
simulate avatar=true steps=12 spacing=60 substeps=1 iterations=6 height_cm=172 chest_cm=92 waist_cm=74 hip_cm=98 pose_blend=a-pose:t-pose:0.2 piece_fabrics=front=denim,back=knit-jersey pressure=10 pressure_mode=implicit solver=pbd sewing_ramp_steps=12 save_result=batch.sim.json obj=batch.obj fbx=batch.fbx glb=batch.glb
render3d batch.sim.json batch.png width=320 height=400 no_avatar=true no_floor=true camera_preset=front
EOF
run "$MUSLIN" batch core.batch

step "9. Headless editor UI states (real egui UI through offscreen wgpu)"
run "$EDITOR" --screenshot "$OUT/editor-2d.png" --mode 2d --pattern "$OUT/reopened.muslin"
run "$EDITOR" --screenshot "$OUT/editor-validation.png" --mode 2d --pattern "$OUT/reopened.muslin" --ui-demo validation
MUSLIN_LIBRARY="$LIB" run "$EDITOR" --screenshot "$OUT/editor-library.png" --mode 2d --pattern "$OUT/reopened.muslin" --ui-demo library
run "$EDITOR" --screenshot "$OUT/editor-sewing.png" --mode 2d --pattern "$OUT/reopened.muslin" --ui-demo sewing --steps 4
run "$EDITOR" --screenshot "$OUT/editor-auto-fit.png" --mode studio --pattern "$OUT/reopened.muslin" --ui-demo auto-fit --steps 30
run "$EDITOR" --screenshot "$OUT/editor-save-as.png" --mode 2d --pattern "$OUT/reopened.muslin" --ui-demo save-as
run "$EDITOR" --screenshot "$OUT/editor-dirty.png" --mode 2d --pattern "$OUT/reopened.muslin" --ui-demo dirty
run "$EDITOR" --screenshot "$OUT/editor-studio.png" --mode studio --pattern "$OUT/reopened.muslin" --fabric denim --camera-preset three-quarter --lighting studio --background clean

step "Core loop finished. Output files:"
ls -lh "$OUT" | sed 's/^/  /'
