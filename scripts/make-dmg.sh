#!/usr/bin/env bash
# Build AudioController.app and package it as a styled drag-to-install disk image.
# Output: target/AudioController-<version>.dmg
#
# The window layout (background, icon positions) is set through Finder via AppleScript, so this
# needs a logged-in GUI session and may ask once to let your terminal control Finder.
set -euo pipefail
cd "$(dirname "$0")/.."

scripts/bundle.sh

APP="target/AudioController.app"
VOL="Audio Controller"
VERSION=$(plutil -extract CFBundleShortVersionString raw "$APP/Contents/Info.plist")
FINAL="target/AudioController-$VERSION.dmg"
RW="target/AudioController-rw.dmg"
MOUNT="/Volumes/$VOL"

# A leftover mount of the same name would make Finder script the wrong disk.
if [[ -d "$MOUNT" ]]; then hdiutil detach "$MOUNT" -force >/dev/null; fi
rm -f "$RW" "$FINAL"

hdiutil create -size 40m -fs HFS+ -volname "$VOL" -ov "$RW" >/dev/null
hdiutil attach "$RW" -nobrowse -noverify -noautoopen >/dev/null
cleanup() { hdiutil detach "$MOUNT" -force >/dev/null 2>&1 || true; rm -f "$RW"; }
trap cleanup EXIT

cp -R "$APP" "$MOUNT/"
ln -s /Applications "$MOUNT/Applications"

# Background: 1x + 2x combined into one multi-resolution TIFF so it is sharp on Retina.
mkdir -p "$MOUNT/.background"
tiffutil -cathidpicheck assets/dmg-background.png assets/dmg-background@2x.png -out "$MOUNT/.background/background.tiff" >/dev/null

# Window is 660x400 content (+28 px title bar); icons sit on the arrow's two ends.
osascript <<OSA
tell application "Finder"
  tell disk "$VOL"
    open
    set current view of container window to icon view
    set toolbar visible of container window to false
    set statusbar visible of container window to false
    set the bounds of container window to {200, 120, 860, 548}
    set opts to the icon view options of container window
    set arrangement of opts to not arranged
    set icon size of opts to 128
    set text size of opts to 13
    set background picture of opts to file ".background:background.tiff"
    set position of item "AudioController.app" of container window to {165, 190}
    set position of item "Applications" of container window to {495, 190}
    close
    open
    update without registering applications
    delay 2
    close
  end tell
end tell
OSA

# Volume icon. Added after the Finder step because Finder deletes it if it is present earlier.
cp bundle/AppIcon.icns "$MOUNT/.VolumeIcon.icns"
SetFile -a C "$MOUNT"

chflags hidden "$MOUNT/.background" "$MOUNT/.VolumeIcon.icns" 2>/dev/null || true
sync
hdiutil detach "$MOUNT" >/dev/null
hdiutil convert "$RW" -format UDZO -imagekey zlib-level=9 -o "$FINAL" >/dev/null
trap - EXIT
rm -f "$RW"
hdiutil verify "$FINAL" >/dev/null
echo "Built $FINAL ($(du -h "$FINAL" | cut -f1))"
