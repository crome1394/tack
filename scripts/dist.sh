#!/usr/bin/env bash
# Assembles a release download from two builds of Tack:
#
#   scripts/dist.sh LAYER_BIN PLAIN_BIN [OUT_DIR]
#
# LAYER_BIN is built with gtk4-layer-shell (the default features), on the
# oldest glibc it should run on; PLAIN_BIN with --no-default-features, for
# systems that don't package gtk4-layer-shell (Ubuntu 24.04). install.sh
# in the download picks the one that starts.
#
# Writes OUT_DIR/tack-VERSION-x86_64-linux.tar.gz and its .sha256
# (OUT_DIR defaults to dist/).
set -euo pipefail

cd "$(dirname "$(readlink -f "$0")")/.."
[[ $# -ge 2 ]] || { sed -n '2,12p' "$0" | sed 's/^# \{0,1\}//'; exit 2; }
layer=$1 plain=$2 out=${3:-dist}

version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
arch=$(uname -m)
name="tack-$version-$arch-linux"

for b in "$layer" "$plain"; do
  [[ -x $b ]] || { echo "dist.sh: not a program: $b" >&2; exit 1; }
done

stage=$(mktemp -d)
trap 'rm -rf "$stage"' EXIT
dir="$stage/$name"
mkdir -p "$dir/bin" "$dir/data" "$dir/scripts" "$dir/docs" "$out"

install -m755 "$layer" "$dir/bin/tack"
install -m755 "$plain" "$dir/bin/tack-plain"
install -m755 install.sh "$dir/"
install -m755 scripts/keybinds.sh "$dir/scripts/"
install -m644 data/*.desktop.in data/*.svg "$dir/data/"
install -m644 docs/*.md "$dir/docs/"
install -m644 README.md CHANGELOG.md LICENSE "$dir/"

tar -C "$stage" --owner=0 --group=0 --numeric-owner -czf "$out/$name.tar.gz" "$name"
(cd "$out" && sha256sum "$name.tar.gz" >"$name.tar.gz.sha256")
echo "$out/$name.tar.gz"
