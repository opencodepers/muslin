Muslin for macOS is UNSIGNED and NOT NOTARISED.

macOS Gatekeeper will block the first launch with "Muslin can't be opened
because it is from an unidentified developer" or a damaged-app warning.

To open it:
1. In Finder, right-click (or Control-click) Muslin.app and choose Open.
2. Click Open in the dialog.
3. If macOS still blocks it, open System Settings > Privacy & Security and
   click "Open Anyway" for Muslin.
4. For the CLI, run: xattr -dr com.apple.quarantine /Applications/Muslin.app

Notarisation needs a paid Apple Developer account. These builds are not
signed and not notarised; do not expect a clean double-click launch.
