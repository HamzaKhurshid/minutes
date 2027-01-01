#!/bin/bash
# Builds Minutes.app and re-signs it ad hoc without the hardened runtime, so microphone access works
# without an Apple certificate. Result: app/src-tauri/target/release/bundle/macos/Minutes.app
set -e
cd "$(dirname "$0")/.."
. scripts/common.sh
. scripts/tools.sh
get_node
get_rust
unset CARGO_TARGET_DIR CARGO_BUILD_TARGET
export CARGO_NET_RETRY=10   # the package server is sometimes briefly overloaded
./scripts/prepare-sidecars.sh
if [ ! -d app/node_modules ] || [ app/package-lock.json -nt app/node_modules/.package-lock.json ]; then
  say "Downloading the interface libraries"
  (cd app && npm ci --no-audit --no-fund)
fi
say "Building the app"
(cd app && npm run tauri build -- --bundles app)
APP=app/src-tauri/target/release/bundle/macos/Minutes.app
ENT=scripts/entitlements.plist
for b in minutes-capture minutes-detect whisper-cli; do
  codesign --force --sign - --entitlements "$ENT" "$APP/Contents/MacOS/$b"
done
for f in "$APP"/Contents/Resources/sherpa/lib/*.dylib "$APP"/Contents/Resources/sherpa/bin/*; do
  codesign --force --sign - "$f"
done
codesign --force --sign - --entitlements "$ENT" "$APP"
codesign --verify --deep --strict "$APP"
echo "MINUTES BUILD OK"
