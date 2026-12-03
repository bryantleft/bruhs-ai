#!/usr/bin/env bash
# Render fixed-size desktop icons into a hicolor directory tree.
set -euo pipefail
output=${1:?pass the output directory}
artwork_dir=$(cd "$(dirname "$0")" && pwd)

for size in 16 20 24 32 40 48 64 96 128 256; do
  source_svg="$artwork_dir/macos/AppIcon-small.svg"
  # Preserve the facial features where individual halftone dots are subpixel.
  if (( size <= 48 )); then source_svg="$artwork_dir/AppIcon-compact.svg"; fi
  dir="$output/${size}x${size}/apps"
  mkdir -p "$dir"
  rsvg-convert -w "$size" -h "$size" "$source_svg" -o "$dir/bruhs.png"
done
