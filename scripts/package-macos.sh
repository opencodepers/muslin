#!/usr/bin/env bash
# Build an unsigned macOS .dmg from the existing release binaries (Muslin.app bundle).
# Usage: bash scripts/package-macos.sh <tag> <label>
# Run from the repository root after `cargo build --release --locked -p muslin-cli -p muslin-app`.
# NOTE: the bundle is NOT signed and NOT notarised. Notarisation needs a paid Apple account.
set -euo pipefail

tag="${1:?usage: package-macos.sh <tag> <label>}"
bin_dir="${CARGO_TARGET_DIR:-target}/release"
label="${2:-macos-arm64}"
version="${tag#v}"
arch="$(uname -m)"
stage="dist/.dmg"
rm -rf "$stage"
app="$stage/Muslin.app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources/examples/patterns" "$app/Contents/Resources/examples/motion" "$app/Contents/Resources/examples/regression"
cp "$bin_dir/muslin" "$bin_dir/muslin-editor" "$app/Contents/MacOS/"
chmod 755 "$app/Contents/MacOS/muslin" "$app/Contents/MacOS/muslin-editor"
cp packaging/macos/README-INSTALL.txt "$app/Contents/Resources/README-INSTALL.txt"
cp README.md LICENSE "$app/Contents/Resources/"
cp examples/patterns/muslin_sample_tee.svg examples/patterns/muslin_sample_tee.dxf "$app/Contents/Resources/examples/patterns/"
cp examples/motion/walk.bvh examples/motion/wave.fbx "$app/Contents/Resources/examples/motion/"
cp examples/tshirt.muslin examples/layered.muslin examples/pleated-skirt.muslin \
  examples/sketch-dress.svg examples/sketch-dress.png examples/sketch-front-back.svg examples/pleated-skirt.spec.json "$app/Contents/Resources/examples/"
cp examples/regression/README.md examples/regression/*.scene.json "$app/Contents/Resources/examples/regression/"
cat > "$app/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>CFBundleName</key><string>Muslin</string>
<key>CFBundleDisplayName</key><string>Muslin</string>
<key>CFBundleIdentifier</key><string>org.opencoders.muslin</string>
<key>CFBundleVersion</key><string>${version}</string>
<key>CFBundleShortVersionString</key><string>${version}</string>
<key>CFBundleExecutable</key><string>muslin-editor</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>CFBundleInfoDictionaryVersion</key><string>6.0</string>
<key>LSMinimumSystemVersion</key><string>11.0</string>
<key>NSHighResolutionCapable</key><true/>
</dict></plist>
PLIST
# Icon: build .icns from the shared PNG when macOS tools exist; otherwise keep PNG.
cp packaging/linux/muslin.png "$app/Contents/Resources/muslin.png"
if command -v sips >/dev/null 2>&1 && command -v iconutil >/dev/null 2>&1; then
  iconset="$stage/muslin.iconset"
  mkdir -p "$iconset"
  for size in 16 32 128 256 512; do
    sips -z "$size" "$size" packaging/linux/muslin.png --out "$iconset/icon_${size}x${size}.png" >/dev/null
    double=$((size * 2))
    sips -z "$double" "$double" packaging/linux/muslin.png --out "$iconset/icon_${size}x${size}@2x.png" >/dev/null
  done
  iconutil -c icns "$iconset" -o "$app/Contents/Resources/muslin.icns" >/dev/null 2>&1 || true
  if [ -f "$app/Contents/Resources/muslin.icns" ]; then
    /usr/libexec/PlistBuddy -c "Add :CFBundleIconFile string muslin" "$app/Contents/Info.plist" 2>/dev/null || true
  fi
  rm -rf "$iconset"
fi
cp packaging/macos/README-INSTALL.txt "$stage/README-INSTALL.txt"
ln -s /Applications "$stage/Applications"

out="dist/muslin-${tag}-${label}.dmg"
rm -f "$out"
hdiutil create -volname "Muslin ${tag}" -srcfolder "$stage" -ov -format UDZO "$out" >/dev/null
if command -v sha256sum >/dev/null 2>&1; then hash="$(sha256sum "$out" | awk '{print $1}')"; else hash="$(shasum -a 256 "$out" | awk '{print $1}')"; fi
printf '%s  %s\n' "$hash" "$(basename "$out")" > "${out}.sha256"
echo "Packaged $out (UNSIGNED, NOT NOTARISED)"
cat "${out}.sha256"
rm -rf "$stage"
