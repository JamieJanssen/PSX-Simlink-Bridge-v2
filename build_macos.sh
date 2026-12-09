#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")"
if [[ "$(uname -s)" != Darwin || "$(uname -m)" != arm64 ]]; then
    echo "Build on an Apple Silicon Mac with native ARM64 Rust." >&2; exit 1
fi
export MACOSX_DEPLOYMENT_TARGET=13.0
VERSION=$(sed -n 's/^version = "\([^"]*\)".*/\1/p' Cargo.toml | head -n 1)
test -n "$VERSION"
TARGET=aarch64-apple-darwin
rustup target add "$TARGET"
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$PWD/target}"
cargo build --release --target "$TARGET"
OUT="$PWD/target/macos"
APP="$OUT/PSX Simlink Bridge.app"
ZIP="$OUT/PSX-Simlink-Bridge-macOS-arm64.zip"
BIN="$CARGO_TARGET_DIR/$TARGET/release/PSX-Simlink-Bridge-Windows-x64"
test -f psx.icns
mkdir -p "$OUT"
rm -rf "$APP"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
cp "$BIN" "$APP/Contents/MacOS/PSX-Simlink-Bridge-macOS-arm64"
cp psx.icns "$APP/Contents/Resources/psx.icns"
cp Info.plist "$APP/Contents/Info.plist"
BASE="${VERSION%%-*}"
BUILD="$BASE"
if [[ "$VERSION" =~ ^([0-9]+)\.([0-9]+)\.([0-9]+)-beta\.([0-9]+)$ ]]; then
    BUILD="${BASH_REMATCH[1]}.${BASH_REMATCH[2]}.${BASH_REMATCH[4]}"
fi
/usr/libexec/PlistBuddy -c "Set :CFBundleShortVersionString $BASE" "$APP/Contents/Info.plist"
/usr/libexec/PlistBuddy -c "Set :CFBundleVersion $BUILD" "$APP/Contents/Info.plist"
/usr/libexec/PlistBuddy -c "Set :PSXReleaseVersion $VERSION" "$APP/Contents/Info.plist"
plutil -lint "$APP/Contents/Info.plist"
lipo "$APP/Contents/MacOS/PSX-Simlink-Bridge-macOS-arm64" -verify_arch arm64
codesign --force --sign - "$APP"
codesign --verify --strict --verbose=2 "$APP"
rm -f "$ZIP"
ditto -c -k --sequesterRsrc --keepParent "$APP" "$ZIP"
printf '\nBuilt macOS %s (ARM64)\n%s\n%s\n' "$VERSION" "$APP" "$ZIP"
