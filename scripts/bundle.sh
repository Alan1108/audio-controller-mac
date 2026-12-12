#!/usr/bin/env bash
# Build a release binary and wrap it in AudioController.app (ad-hoc signed).
# Usage: scripts/bundle.sh [--install]   (--install copies the app to /Applications)
set -euo pipefail
cd "$(dirname "$0")/.."

cargo build --release -p audioctl-bar

APP="target/AudioController.app"
rm -rf "$APP"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
cp target/release/audioctl-bar "$APP/Contents/MacOS/audioctl-bar"
cp bundle/Info.plist "$APP/Contents/Info.plist"
cp bundle/AppIcon.icns "$APP/Contents/Resources/AppIcon.icns"

# Ad-hoc signature: enough for local use and for macOS to remember TCC permissions.
codesign --force --deep --sign - "$APP"
echo "Built $APP"

if [[ "${1:-}" == "--install" ]]; then
    rm -rf /Applications/AudioController.app
    cp -R "$APP" /Applications/
    echo "Installed to /Applications/AudioController.app"
fi
