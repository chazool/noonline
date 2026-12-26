#!/bin/bash
# Builds dist/Noonline.app.
#
#   scripts/build-app.sh              for this Mac's processor
#   scripts/build-app.sh --universal  for Apple silicon and Intel
#
# SIGN_IDENTITY  a "Developer ID Application" identity for distribution.
#                Without it the app is signed ad hoc, for use on this Mac.
set -euo pipefail
cd "$(dirname "$0")/.."
export MACOSX_DEPLOYMENT_TARGET=13.0
# Panic messages hold the paths of the crates' source files. Without this they
# would put this Mac's home folder, and so the user's name, into the app.
export RUSTFLAGS="${RUSTFLAGS:-} --remap-path-prefix=$HOME=~"

case "$(uname -m)" in
    arm64) targets=(aarch64-apple-darwin) ;;
    *) targets=(x86_64-apple-darwin) ;;
esac
if [[ "${1:-}" == "--universal" ]]; then
    targets=(aarch64-apple-darwin x86_64-apple-darwin)
elif [[ $# -gt 0 ]]; then
    echo "usage: $0 [--universal]" >&2
    exit 2
fi

flags=()
binaries=()
for target in "${targets[@]}"; do
    flags+=(--target "$target")
    binaries+=("target/$target/release/noonline")
done
cargo build --release --locked -p noonline "${flags[@]}"

version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
app=dist/Noonline.app
rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
lipo -create -output "$app/Contents/MacOS/noonline" "${binaries[@]}"
sed "s/@VERSION@/$version/" packaging/Info.plist > "$app/Contents/Info.plist"
cp packaging/AppIcon.icns "$app/Contents/Resources/"
plutil -lint -s "$app/Contents/Info.plist"

if [[ -n "${SIGN_IDENTITY:-}" ]]; then
    codesign --force --options runtime --timestamp --sign "$SIGN_IDENTITY" "$app"
else
    codesign --force --options runtime --sign - "$app"
fi
codesign --verify --strict "$app"
echo "$app ($version, $(lipo -archs "$app/Contents/MacOS/noonline"))"
