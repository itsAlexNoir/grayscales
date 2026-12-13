#!/bin/sh
# Everything that can be checked without a device in hand.
set -e
cd "$(dirname "$0")/.."
export PATH="/opt/homebrew/opt/rustup/bin:$PATH"
export DEVELOPER_DIR="${DEVELOPER_DIR:-/Applications/Xcode.app/Contents/Developer}"
export ANDROID_HOME="${ANDROID_HOME:-$HOME/Library/Android/sdk}"
export JAVA_HOME="${JAVA_HOME:-/Applications/Android Studio.app/Contents/jbr/Contents/Home}"
out="$PWD/engine/target/check"
rm -rf "$out/l10n" && mkdir -p "$out"

echo "== engine"
(
    cd engine
    cargo fmt --check
    cargo clippy -q --all-targets -- -D warnings
    cargo clippy -q -p gs-ffi --target aarch64-apple-ios -- -D warnings
    cargo clippy -q -p gs-ffi --target aarch64-apple-ios-macabi -- -D warnings
    cargo test -q
    cargo test -q --release -p gs-studio --test budget
)

echo "== Android"
(cd app/androidApp && ./gradlew -q lintRelease assembleRelease)

echo "== iPad"
# Exporting the text rewrites the string catalogs: put them back afterwards.
cp app/iosApp/Grayscales/*.xcstrings "$out/"
trap 'cp "$out"/*.xcstrings app/iosApp/Grayscales/' EXIT
(
    cd app/iosApp
    xcodebuild -quiet -project Grayscales.xcodeproj -scheme Grayscales -configuration Release \
        -destination 'generic/platform=iOS' -derivedDataPath "$out/ios" CODE_SIGNING_ALLOWED=NO build
)

echo "== Mac"
xcodebuild -quiet -project app/iosApp/Grayscales.xcodeproj -scheme Grayscales -configuration Release \
    -destination 'generic/platform=macOS,variant=Mac Catalyst' -derivedDataPath "$out/mac" build

# After both builds: the export links both, so both engine libraries must be new.
xcodebuild -quiet -exportLocalizations -project app/iosApp/Grayscales.xcodeproj \
    -localizationPath "$out/l10n" -exportLanguage es -sdk iphoneos

echo "== translations and size"
python3 -I scripts/check_app.py "$out"
echo "All checks passed."
