#!/usr/bin/env bash
# Build AudioController.app and package it as a drag-to-install disk image.
# Output: target/AudioController-<version>.dmg
set -euo pipefail
cd "$(dirname "$0")/.."

scripts/bundle.sh

APP="target/AudioController.app"
VERSION=$(plutil -extract CFBundleShortVersionString raw "$APP/Contents/Info.plist")
DMG="target/AudioController-$VERSION.dmg"
STAGE=$(mktemp -d)
trap 'rm -rf "$STAGE"' EXIT

cp -R "$APP" "$STAGE/"
ln -s /Applications "$STAGE/Applications"

rm -f "$DMG"
hdiutil create -volname "Audio Controller" -srcfolder "$STAGE" -ov -format UDZO -fs HFS+ "$DMG" >/dev/null
hdiutil verify "$DMG" >/dev/null
echo "Built $DMG ($(du -h "$DMG" | cut -f1))"
