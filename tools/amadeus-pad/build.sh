#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
OUT_DIR="$ROOT_DIR/tools/amadeus-pad/build"
SWIFT_CACHE_DIR="$OUT_DIR/swift-module-cache"
TARGET_DIR="${CARGO_TARGET_DIR:-$ROOT_DIR/target}"
mkdir -p "$OUT_DIR" "$SWIFT_CACHE_DIR"

CARGO_BIN="${CARGO:-$HOME/.cargo/bin/cargo}"
if ! command -v "$CARGO_BIN" >/dev/null 2>&1; then
  CARGO_BIN="cargo"
fi

echo "Building libamadeus_pad.a..."
"$CARGO_BIN" build --release -p amadeus-pad --manifest-path "$ROOT_DIR/Cargo.toml"

echo "Compiling AmadeusPad..."
TMPDIR="${TMPDIR:-/tmp}" swiftc \
  -O \
  -module-cache-path "$SWIFT_CACHE_DIR" \
  -Xcc -fmodules-cache-path="$SWIFT_CACHE_DIR" \
  -import-objc-header "$ROOT_DIR/crates/amadeus-pad/include/amadeus_pad.h" \
  "$ROOT_DIR/tools/amadeus-pad/AmadeusPad.swift" \
  "$TARGET_DIR/release/libamadeus_pad.a" \
  -framework AppKit \
  -framework AVFoundation \
  -framework CoreMIDI \
  -o "$OUT_DIR/AmadeusPad"

APP_DIR="$OUT_DIR/AmadeusPad.app"
mkdir -p "$APP_DIR/Contents/MacOS"
cp "$OUT_DIR/AmadeusPad" "$APP_DIR/Contents/MacOS/AmadeusPad"
cat > "$APP_DIR/Contents/Info.plist" << 'EOF'
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleExecutable</key>
  <string>AmadeusPad</string>
  <key>CFBundleIdentifier</key>
  <string>dev.amadeus.pushpad</string>
  <key>CFBundleName</key>
  <string>Amadeus Push Pad</string>
  <key>CFBundlePackageType</key>
  <string>APPL</string>
  <key>LSMinimumSystemVersion</key>
  <string>13.0</string>
  <key>NSHighResolutionCapable</key>
  <true/>
</dict>
</plist>
EOF

echo "Built: $APP_DIR"
