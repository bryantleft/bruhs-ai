#!/usr/bin/env bash
# Render the shared Bruhs tile for Windows. Needs rsvg-convert and ImageMagick.
set -euo pipefail
cd "$(dirname "$0")/../.."
artwork=packaging/macos/AppIcon-small.svg
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

bash packaging/render-icon-frames.sh "$work"
magick "$work"/??x??/apps/bruhs.png "$work"/???x???/apps/bruhs.png packaging/windows/AppIcon.ico

# The NSIS finish page uses a 164x314 sidebar.
rsvg-convert -w 112 -h 112 "$artwork" -o "$work/wizard-icon.png"
magick -size 164x314 xc:'#141210' "$work/wizard-icon.png" -gravity center \
  -composite -alpha off BMP3:packaging/windows/Wizard.bmp
