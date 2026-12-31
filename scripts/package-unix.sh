#!/usr/bin/env bash
# Package built muslin and muslin-editor binaries for Linux or macOS.
# Usage: bash scripts/package-unix.sh <tag> <label>
# Run from the repository root after `cargo build --release --locked -p muslin-cli -p muslin-app`.
set -euo pipefail

tag="${1:?usage: package-unix.sh <tag> <label>}"
bin_dir="${CARGO_TARGET_DIR:-target}/release"
label="${2:?usage: package-unix.sh <tag> <label>}"

stage="dist/.stage"
rm -rf "$stage"
mkdir -p "$stage/examples"
cp "$bin_dir/muslin" "$stage/muslin"
cp "$bin_dir/muslin"-editor "$stage/muslin-editor"
chmod +x "$stage/muslin" "$stage/muslin-editor"
cp README.md LICENSE "$stage/"
mkdir -p "$stage/examples/patterns"
cp examples/patterns/muslin_sample_tee.svg examples/patterns/muslin_sample_tee.dxf "$stage/examples/patterns/"
mkdir -p "$stage/examples/motion"
cp examples/motion/walk.bvh examples/motion/wave.fbx "$stage/examples/motion/"
mkdir -p "$stage/examples/regression"
cp examples/tshirt.muslin examples/layered.muslin examples/pleated-skirt.muslin \
  examples/sketch-dress.svg examples/sketch-dress.png examples/sketch-front-back.svg examples/pleated-skirt.spec.json "$stage/examples/"
cp examples/regression/README.md examples/regression/*.scene.json "$stage/examples/regression/"

if [ "$label" = "macos" ]; then
  label="macos-$(uname -m)"
fi
archive="muslin-${tag}-${label}.tar.gz"

tar -czf "dist/${archive}" -C "$stage" muslin muslin-editor README.md LICENSE examples
rm -rf "$stage"

if command -v sha256sum >/dev/null 2>&1; then
  hash="$(sha256sum "dist/${archive}" | awk '{print $1}')"
else
  hash="$(shasum -a 256 "dist/${archive}" | awk '{print $1}')"
fi
printf '%s  %s\n' "$hash" "$archive" > "dist/${archive}.sha256"

echo "Packaged dist/${archive}"
cat "dist/${archive}.sha256"
