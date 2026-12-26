#!/bin/bash
# Packs dist/Noonline.app into a disk image. Run scripts/build-app.sh first.
set -euo pipefail
cd "$(dirname "$0")/.."
app=dist/Noonline.app
[[ -d "$app" ]] || { echo "run scripts/build-app.sh first" >&2; exit 1; }

version=$(plutil -extract CFBundleShortVersionString raw "$app/Contents/Info.plist")
dmg="dist/Noonline-$version.dmg"
stage=$(mktemp -d)
trap 'rm -rf "$stage"' EXIT
ditto "$app" "$stage/Noonline.app"
ln -s /Applications "$stage/Applications"
hdiutil create -quiet -ov -volname Noonline -srcfolder "$stage" -format UDZO "$dmg"
if [[ -n "${SIGN_IDENTITY:-}" ]]; then
    codesign --force --timestamp --sign "$SIGN_IDENTITY" "$dmg"
fi
hdiutil verify -quiet "$dmg"
echo "$dmg"
