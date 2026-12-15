#!/usr/bin/env bash
# Bundle `amadeus-plug` into install-ready macOS / Linux CLAP (`.clap`) and VST3 (`.vst3`) plugins.
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
PLUG_DIR="${ROOT_DIR}/crates/amadeus-plug"
OUT_DIR="${ROOT_DIR}/dist/plugins"
PLUGIN_NAME="Amadeus Theory MIDI-FX"
BUNDLE_ID="dev.amadeus-music.amadeus-plug"
VERSION="0.5.0"

if [[ "${1:-}" != "--skip-build" ]]; then
  echo "==> Building amadeus-plug (--release)..."
  cargo build --manifest-path "${PLUG_DIR}/Cargo.toml" --release
fi

OS="$(uname -s)"
mkdir -p "${OUT_DIR}"

if [[ "${OS}" == "Darwin" ]]; then
  DYLIB="${PLUG_DIR}/target/release/libamadeus_plug.dylib"
  if [[ ! -f "${DYLIB}" ]]; then
    echo "error: expected ${DYLIB}" >&2
    exit 1
  fi

  # 1. macOS CLAP bundle
  CLAP_BUNDLE="${OUT_DIR}/${PLUGIN_NAME}.clap"
  rm -rf "${CLAP_BUNDLE}"
  mkdir -p "${CLAP_BUNDLE}/Contents/MacOS"
  cp "${DYLIB}" "${CLAP_BUNDLE}/Contents/MacOS/${PLUGIN_NAME}"
  cat > "${CLAP_BUNDLE}/Contents/Info.plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleDevelopmentRegion</key><string>English</string>
  <key>CFBundleExecutable</key><string>${PLUGIN_NAME}</string>
  <key>CFBundleIdentifier</key><string>${BUNDLE_ID}.clap</string>
  <key>CFBundleName</key><string>${PLUGIN_NAME}</string>
  <key>CFBundlePackageType</key><string>BNDL</string>
  <key>CFBundleShortVersionString</key><string>${VERSION}</string>
  <key>CFBundleVersion</key><string>${VERSION}</string>
  <key>CFBundleSignature</key><string>????</string>
</dict>
</plist>
EOF

  # 2. macOS VST3 bundle
  VST3_BUNDLE="${OUT_DIR}/${PLUGIN_NAME}.vst3"
  rm -rf "${VST3_BUNDLE}"
  mkdir -p "${VST3_BUNDLE}/Contents/MacOS"
  cp "${DYLIB}" "${VST3_BUNDLE}/Contents/MacOS/${PLUGIN_NAME}"
  cat > "${VST3_BUNDLE}/Contents/Info.plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleDevelopmentRegion</key><string>English</string>
  <key>CFBundleExecutable</key><string>${PLUGIN_NAME}</string>
  <key>CFBundleIdentifier</key><string>${BUNDLE_ID}.vst3</string>
  <key>CFBundleName</key><string>${PLUGIN_NAME}</string>
  <key>CFBundlePackageType</key><string>BNDL</string>
  <key>CFBundleShortVersionString</key><string>${VERSION}</string>
  <key>CFBundleVersion</key><string>${VERSION}</string>
  <key>CFBundleSignature</key><string>????</string>
</dict>
</plist>
EOF

  echo "==> Bundled macOS plugins:"
  echo "    CLAP: ${CLAP_BUNDLE}"
  echo "    VST3: ${VST3_BUNDLE}"
  echo "    Install to ~/Library/Audio/Plug-Ins/CLAP/ and ~/Library/Audio/Plug-Ins/VST3/"
else
  SO="${PLUG_DIR}/target/release/libamadeus_plug.so"
  ARCH="$(uname -m)"
  cp "${SO}" "${OUT_DIR}/${PLUGIN_NAME}.clap"
  VST3_DIR="${OUT_DIR}/${PLUGIN_NAME}.vst3/Contents/${ARCH}-linux"
  mkdir -p "${VST3_DIR}"
  cp "${SO}" "${VST3_DIR}/${PLUGIN_NAME}.so"
  echo "==> Bundled Linux plugins in ${OUT_DIR}"
fi
