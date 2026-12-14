#!/usr/bin/env bash
# Makes the capture screenshots in docs/screenshots from the real overlay,
# on GTK's headless Broadway display: nothing shows on your screen.
# Needs gtk4-broadwayd (part of GTK 4) and ImageMagick.
set -euo pipefail
cd "$(dirname "$0")/.."

display=:47
out=docs/screenshots
tmp=$(mktemp -d)
trap 'kill "$broadway" 2>/dev/null || true; rm -rf "$tmp"' EXIT

gtk4-broadwayd "$display" >/dev/null 2>&1 &
broadway=$!
sleep 1

GDK_BACKEND=broadway BROADWAY_DISPLAY="$display" TACK_SHOTS="$tmp" \
  cargo test --release capture_screenshots -- --ignored --test-threads=1

cp "$tmp/capture-select.png" "$tmp/capture-draw.png" "$out/"
# The size badge, close up.
magick "$tmp/capture-size-full.png" -crop 480x260+380+120 +repage "$out/capture-size.png"
echo "Updated $out/capture-select.png, capture-draw.png, capture-size.png"
