#!/bin/bash
# Builds Minutes and produces dist-installer/Minutes-<version>-arm64.dmg, for sharing with other Macs.
set -e
cd "$(dirname "$0")/.."
./scripts/build-app.sh
APP=app/src-tauri/target/release/bundle/macos/Minutes.app
VERSION=$(grep -m1 '"version"' app/src-tauri/tauri.conf.json | sed 's/.*: "\(.*\)".*/\1/')
rm -rf dist-installer && mkdir -p dist-installer/stage
cp -R "$APP" dist-installer/stage/
ln -s /Applications dist-installer/stage/Applications
cp INSTALL.md "dist-installer/stage/READ ME FIRST.txt"
hdiutil create -volname "Minutes" -srcfolder dist-installer/stage -ov -format UDZO "dist-installer/Minutes-$VERSION-arm64.dmg" >/dev/null
rm -rf dist-installer/stage
ls -lh dist-installer
