#!/bin/sh
# Builds the Mac app, signs it for this Mac only and puts it in ~/Applications.
set -e
cd "$(dirname "$0")/.."
export DEVELOPER_DIR="${DEVELOPER_DIR:-/Applications/Xcode.app/Contents/Developer}"
out="$PWD/engine/target/mac"
app="$HOME/Applications/Grayscales.app"

if pgrep -f "$app/Contents/MacOS/" >/dev/null; then
    echo "Quit Grayscales first, then run this again." >&2
    exit 1
fi
xcodebuild -quiet -project app/iosApp/Grayscales.xcodeproj -scheme Grayscales \
    -configuration Release -destination 'platform=macOS,variant=Mac Catalyst,arch=arm64' \
    -derivedDataPath "$out" build
mkdir -p "$HOME/Applications"
rm -rf "$app"
ditto "$out/Build/Products/Release-maccatalyst/Grayscales.app" "$app"
echo "Installed $app"
