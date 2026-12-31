#!/usr/bin/env bash
# Build Linux .deb and .AppImage packages from release binaries.
# Usage: bash scripts/package-linux.sh <tag> <label>
# Run from the repository root after `cargo build --release --locked -p muslin-cli -p muslin-app`.
set -euo pipefail

tag="${1:?usage: package-linux.sh <tag> <label>}"
bin_dir="${CARGO_TARGET_DIR:-target}/release"
label="${2:-linux-x86_64}"
version="${tag#v}"
version="$(printf '%s' "$version" | tr -c 'A-Za-z0-9.+~' '-')"
arch="$(uname -m)"
deb_arch="amd64"
[ "$arch" = "aarch64" ] && deb_arch="arm64"
rm -rf dist/.linux-stage dist/.appdir
mkdir -p dist/.linux-stage/examples/patterns dist/.linux-stage/examples/motion dist/.linux-stage/examples/regression
stage="dist/.linux-stage"
cp "$bin_dir/muslin" "$stage/muslin"
cp "$bin_dir/muslin"-editor "$stage/muslin-editor"
chmod 755 "$stage/muslin" "$stage/muslin-editor"
cp README.md LICENSE "$stage/"
cp examples/patterns/muslin_sample_tee.svg examples/patterns/muslin_sample_tee.dxf "$stage/examples/patterns/"
cp examples/motion/walk.bvh examples/motion/wave.fbx "$stage/examples/motion/"
cp examples/tshirt.muslin examples/layered.muslin examples/pleated-skirt.muslin \
  examples/sketch-dress.svg examples/sketch-dress.png examples/sketch-front-back.svg examples/pleated-skirt.spec.json "$stage/examples/"
cp examples/regression/README.md examples/regression/*.scene.json "$stage/examples/regression/"

# ---- .deb with desktop entry and icon
pkgroot="dist/.debroot"
mkdir -p "$pkgroot/DEBIAN" "$pkgroot/usr/bin" "$pkgroot/usr/share/applications" \
  "$pkgroot/usr/share/icons/hicolor/256x256/apps" "$pkgroot/usr/share/doc/muslin"
cp "$stage/muslin" "$pkgroot/usr/bin/muslin"
cp "$stage/muslin-editor" "$pkgroot/usr/bin/muslin-editor"
chmod 755 "$pkgroot/usr/bin/muslin" "$pkgroot/usr/bin/muslin-editor"
cp packaging/linux/muslin.desktop "$pkgroot/usr/share/applications/muslin.desktop"
cp packaging/linux/muslin.png "$pkgroot/usr/share/icons/hicolor/256x256/apps/muslin.png"
cp README.md LICENSE "$pkgroot/usr/share/doc/muslin/"
cp packaging/macos/README-INSTALL.txt "$pkgroot/usr/share/doc/muslin/UNSIGNED-BUILDS.txt" 2>/dev/null || true
cp -r "$stage/examples" "$pkgroot/usr/share/doc/muslin/examples"
size_kb="$(du -sk "$pkgroot/usr" | cut -f1)"
cat > "$pkgroot/DEBIAN/control" <<CONTROL
Package: muslin
Version: ${version}
Section: graphics
Priority: optional
Architecture: ${deb_arch}
Installed-Size: ${size_kb}
Depends: libc6, libx11-6, libxcursor1, libxrandr2, libxi6, libxkbcommon-x11-0, libgl1, libwayland-client0, libvulkan1
Recommends: libx11-xcb1
Maintainer: Muslin contributors
Description: Garment pattern studio and 3D cloth drape editor
 Muslin is a Rust pattern editor, sewing and cloth-simulation tool with a
 desktop editor (muslin-editor) and command line interface (muslin).
 This package is unsigned. Includes a desktop entry and icon.
CONTROL
cat > "$pkgroot/DEBIAN/postinst" <<'POSTINST'
#!/bin/sh
set -e
if command -v update-desktop-database >/dev/null 2>&1; then update-desktop-database /usr/share/applications >/dev/null 2>&1 || true; fi
if command -v gtk-update-icon-cache >/dev/null 2>&1; then gtk-update-icon-cache -qtf /usr/share/icons/hicolor >/dev/null 2>&1 || true; fi
exit 0
POSTINST
chmod 755 "$pkgroot/DEBIAN/postinst"
deb="dist/muslin-${tag}-${label}.deb"
dpkg-deb --build --root-owner-group "$pkgroot" "$deb" >/dev/null
if command -v sha256sum >/dev/null 2>&1; then hash="$(sha256sum "$deb" | awk '{print $1}')"; else hash="$(shasum -a 256 "$deb" | awk '{print $1}')"; fi
printf '%s  %s\n' "$hash" "$(basename "$deb")" > "${deb}.sha256"
echo "Packaged $deb"
cat "${deb}.sha256"

# ---- AppImage
appdir="dist/.appdir"
mkdir -p "$appdir/usr/bin" "$appdir/usr/share/applications" "$appdir/usr/share/icons/hicolor/256x256/apps"
cp "$stage/muslin" "$stage/muslin-editor" "$appdir/usr/bin/"
chmod 755 "$appdir/usr/bin/muslin" "$appdir/usr/bin/muslin-editor"
cp packaging/linux/muslin.desktop "$appdir/muslin.desktop"
cp packaging/linux/muslin.png "$appdir/muslin.png"
cp packaging/linux/muslin.desktop "$appdir/usr/share/applications/muslin.desktop"
cp packaging/linux/muslin.png "$appdir/usr/share/icons/hicolor/256x256/apps/muslin.png"
cp packaging/linux/AppRun "$appdir/AppRun"
chmod 755 "$appdir/AppRun"
cp README.md LICENSE "$appdir/usr/share/doc/" 2>/dev/null || true
tool="${APPIMAGETOOL:-}"
if [ -z "$tool" ]; then
  for candidate in appimagetool /tmp/appimagetool dist/.tools/appimagetool; do
    if command -v "$candidate" >/dev/null 2>&1 || [ -x "$candidate" ]; then tool="$candidate"; break; fi
  done
fi
if [ -z "$tool" ]; then
  mkdir -p dist/.tools
  tool="dist/.tools/appimagetool"
  url="https://github.com/AppImage/AppImageKit/releases/download/continuous/appimagetool-${arch}.AppImage"
  curl -fsSL --retry 2 -o "$tool" "$url" && chmod +x "$tool" || { echo "appimagetool download failed; .deb was built, AppImage skipped" >&2; rm -rf "$pkgroot" "$stage"; exit 2; }
fi
appimage="dist/muslin-${tag}-${label}.AppImage"
ARCH="$arch" APPIMAGE_EXTRACT_AND_RUN=1 "$tool" --appimage-extract-and-run -n "$appdir" "$appimage" 2>/dev/null || \
  ARCH="$arch" APPIMAGE_EXTRACT_AND_RUN=1 "$tool" -n "$appdir" "$appimage"
if command -v sha256sum >/dev/null 2>&1; then hash="$(sha256sum "$appimage" | awk '{print $1}')"; else hash="$(shasum -a 256 "$appimage" | awk '{print $1}')"; fi
printf '%s  %s\n' "$hash" "$(basename "$appimage")" > "${appimage}.sha256"
echo "Packaged $appimage"
cat "${appimage}.sha256"
rm -rf "$pkgroot" "$stage" "$appdir"
