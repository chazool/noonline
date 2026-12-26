#!/bin/bash
# Redraws packaging/AppIcon.icns. Only needed after changing the icon.
set -euo pipefail
cd "$(dirname "$0")/.."
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
cargo run --quiet -p noonline --example icon -- "$work/AppIcon.iconset"
iconutil --convert icns --output packaging/AppIcon.icns "$work/AppIcon.iconset"
echo "packaging/AppIcon.icns"
