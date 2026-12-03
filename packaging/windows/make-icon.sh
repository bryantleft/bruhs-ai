#!/usr/bin/env bash
# Render the shared Bruhs tile for Windows. Needs rsvg-convert and ImageMagick.
set -euo pipefail
cd "$(dirname "$0")/../.."
artwork=packaging/macos/AppIcon-small.svg
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

frames=()
for size in 16 20 24 32 40 48 64 96 128 256; do
  frame="$work/$size.png"
  rsvg-convert -w "$size" -h "$size" "$artwork" -o "$frame"
  frames+=("$frame")
done
magick "${frames[@]}" packaging/windows/AppIcon.ico

# The NSIS finish page uses a 164x314 sidebar.
rsvg-convert -w 112 -h 112 "$artwork" -o "$work/wizard-icon.png"
magick -size 164x314 xc:'#141210' "$work/wizard-icon.png" -gravity center \
  -composite -alpha off BMP3:packaging/windows/Wizard.bmp
