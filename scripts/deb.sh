#!/usr/bin/env bash
# Packages a build of Tack as a .deb, on the system it is for:
#
#   scripts/deb.sh BIN SUFFIX [OUT_DIR]
#
# BIN is the built program; SUFFIX names the systems the package is for,
# e.g. ubuntu-24.04 or debian-13, and goes in the file name:
# OUT_DIR/tack_VERSION_amd64_SUFFIX.deb (OUT_DIR defaults to dist/).
#
# Run it where BIN was built: dpkg-shlibdeps reads the libraries BIN links
# against there and turns them into the package's Depends. Needs dpkg-dev,
# curl, and xz. The icon font, which Debian and Ubuntu don't package, goes
# in the package: the release pinned in install.sh, checked against its
# SHA-256.
set -euo pipefail

cd "$(dirname "$(readlink -f "$0")")/.."
[[ $# -ge 2 ]] || { sed -n '2,15p' "$0" | sed 's/^# \{0,1\}//'; exit 2; }
bin=$1 suffix=$2 out=${3:-dist}
[[ -x $bin ]] || { echo "deb.sh: not a program: $bin" >&2; exit 1; }

APP_ID=io.github.crome1394.Tack
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
arch=$(dpkg --print-architecture)
eval "$(grep -E '^FONT_(VERSION|SHA256|URL)=' install.sh)"

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
root="$work/root"
doc="$root/usr/share/doc/tack"
mkdir -p "$root/DEBIAN" "$root/usr/bin" "$root/usr/share/applications" \
  "$root/usr/share/icons/hicolor/scalable/apps" "$root/usr/share/tack" \
  "$root/usr/share/fonts/truetype/tack-symbols" "$doc" "$out"

install -m755 "$bin" "$root/usr/bin/tack"
strip --strip-unneeded "$root/usr/bin/tack" 2>/dev/null || true
for f in "$APP_ID" "$APP_ID.Settings"; do
  sed 's|@BINDIR@|/usr/bin|' "data/$f.desktop.in" >"$root/usr/share/applications/$f.desktop"
  chmod 644 "$root/usr/share/applications/$f.desktop"
done
install -m644 "data/$APP_ID.svg" "$root/usr/share/icons/hicolor/scalable/apps/"
install -m755 scripts/keybinds.sh "$root/usr/share/tack/"
install -m644 README.md "$doc/"
gzip -9n <CHANGELOG.md >"$doc/changelog.gz"

# The font: downloaded, checked, and only its .ttf files and license kept.
curl -fsSL -o "$work/font.tar.xz" "$FONT_URL"
echo "$FONT_SHA256  $work/font.tar.xz" | sha256sum -c --quiet -
mkdir "$work/font"
tar -xJf "$work/font.tar.xz" -C "$work/font" --no-same-owner --no-same-permissions \
  --wildcards '*.ttf' LICENSE
# Tack uses the proportional face; the Mono one would double the size.
install -m644 "$work/font/SymbolsNerdFont-Regular.ttf" "$root/usr/share/fonts/truetype/tack-symbols/"

{
  cat <<EOF
Format: https://www.debian.org/doc/packaging-manuals/copyright-format/1.0/
Upstream-Name: tack
Source: https://github.com/crome1394/tack

Files: *
Copyright: crome1394
License: MIT

Files: usr/share/fonts/truetype/tack-symbols/*
Copyright: Ryan L McIntyre and the Nerd Fonts contributors ($FONT_VERSION)
License: MIT

License: MIT
EOF
  sed 's/^$/./; s/^/ /' LICENSE
} >"$doc/copyright"

# Depends, from the libraries the program links against here.
mkdir -p "$work/shlibs/debian"
printf 'Source: tack\n\nPackage: tack\nArchitecture: any\n' >"$work/shlibs/debian/control"
depends=$(cd "$work/shlibs" && dpkg-shlibdeps -O "$root/usr/bin/tack" 2>/dev/null |
  sed -n 's/^shlibs:Depends=//p')
[[ -n $depends ]] || { echo "deb.sh: dpkg-shlibdeps found no dependencies" >&2; exit 1; }

size=$(du -sk --exclude=DEBIAN "$root" | cut -f1)
cat >"$root/DEBIAN/control" <<EOF
Package: tack
Version: $version
Architecture: $arch
Maintainer: crome1394 <6626555+crome1394@users.noreply.github.com>
Installed-Size: $size
Depends: $depends
Recommends: wl-clipboard, libnotify-bin
Suggests: tesseract-ocr, grim, webp-pixbuf-loader
Section: graphics
Priority: optional
Homepage: https://github.com/crome1394/tack
Description: Screenshot tool for Wayland: capture, mark up, pin, and OCR
 Capture a region of the screen, draw on it (arrows, numbered steps,
 text, blur), then save it, copy it, pin it over your work, or read its
 text with OCR. Runs on Hyprland, COSMIC, KDE Plasma, and GNOME, and
 accepts satty's command line.
 .
 Run 'tack keys' for the capture keys (Print and friends) on your desktop.
EOF

deb="$out/tack_${version}_${arch}_$suffix.deb"
dpkg-deb --root-owner-group -Zxz --build "$root" "$deb" >/dev/null
(cd "$out" && sha256sum "$(basename "$deb")" >"$(basename "$deb").sha256")
echo "$deb"
