# Installers and packages

Release jobs build these files (all **unsigned**):

| Platform | Files | Built by |
|---|---|---|
| Linux x86_64 | `muslin-<tag>-linux-x86_64.tar.gz`, `.deb`, `.AppImage` | `scripts/package-unix.sh`, `scripts/package-linux.sh` |
| Windows x86_64 | `muslin-<tag>-windows-x86_64.zip` (portable), `muslin-<tag>-windows-x86_64-setup.exe` (NSIS installer) | `scripts/package-windows.ps1` + `packaging/windows/muslin.nsi` |
| macOS arm64 | `muslin-<tag>-macos-arm64.tar.gz`, `muslin-<tag>-macos-arm64.dmg` (`Muslin.app`) | `scripts/package-unix.sh`, `scripts/package-macos.sh` |

## Linux

- `.deb`: installs `muslin` and `muslin-editor` in `/usr/bin`, the desktop
  entry `packaging/linux/muslin.desktop` as `/usr/share/applications/muslin.desktop`,
  and the 256 px icon as `/usr/share/icons/hicolor/256x256/apps/muslin.png`.
  Install with `sudo apt install ./muslin-<tag>-linux-x86_64.deb` (or `dpkg -i`).
  Runtime libraries: `libc6 libx11-6 libxcursor1 libxrandr2 libxi6 libxkbcommon-x11-0 libgl1 libwayland-client0 libvulkan1`.
- `.AppImage`: portable file with the same desktop entry, icon and app. Run
  `chmod +x muslin-<tag>-linux-x86_64.AppImage && ./muslin-<tag>-linux-x86_64.AppImage`.
  It still uses the system X11/GL libraries listed above.
- `.tar.gz`: no-install archive with binaries and examples.

## Windows

- Portable `.zip`: unpack and run `muslin-editor.exe` or `muslin.exe`.
- NSIS `.exe`: per-user install into `%LOCALAPPDATA%\Programs\Muslin`, with
  Start Menu and Desktop shortcuts and an uninstaller. Silent install: run
  `muslin-<tag>-windows-x86_64-setup.exe /S`.

## macOS (unsigned, right-click Open)

The `.dmg` contains `Muslin.app` (bundles `muslin-editor`, `muslin`, examples
and `README-INSTALL.txt`) and an `Applications` link. **The build is unsigned
and not notarised.** Notarisation needs a paid Apple Developer account. Do not
expect a clean double-click launch. To open it: right-click (Control-click)
`Muslin.app` in Finder, choose **Open**, then confirm **Open**. If macOS still
blocks it, open System Settings > Privacy & Security and click **Open Anyway**.
For the CLI: `xattr -dr com.apple.quarantine /Applications/Muslin.app`.

The same note is appended automatically to GitHub release notes by the
`installer-notes` job in `.github/workflows/release.yml` from
`packaging/RELEASE_NOTES_INSTALLERS.md`.

## Verification limits

Linux `.deb` and AppImage are built and inspected on the Linux x86_64 cloud VM
(see `docs/measurements/v2.8.0-item5.md`). Windows NSIS install/uninstall and
macOS `.dmg` Gatekeeper first launch need real Windows and macOS machines and
were not run on the Linux VM; their scripts are syntax-checked/parsed only.
