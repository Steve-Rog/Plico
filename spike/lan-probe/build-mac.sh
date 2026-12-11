#!/bin/bash
# Builds the probe as an ad-hoc signed .app under /tmp/plico-lan-probe (spike only).
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
out=/tmp/plico-lan-probe
export CARGO_TARGET_DIR="$out/target"
cargo build --release --manifest-path "$here/Cargo.toml"
app="$out/PlicoLanProbe.app"
rm -rf "$app"
mkdir -p "$app/Contents/MacOS"
cp "$here/macos/Info.plist" "$app/Contents/Info.plist"
cp "$CARGO_TARGET_DIR/release/plico-lan-probe" "$app/Contents/MacOS/"
codesign --force --sign - "$app"
echo "$app"
