#!/usr/bin/env bash
# Tack installer: checks dependencies, builds, and installs. In a release
# download (a bin/ folder next to this script) it installs the prebuilt
# program instead: no Rust or compiler needed.
#
#   ./install.sh               install to ~/.local (no root)
#   ./install.sh --system      install to /usr (asks for sudo)
#   ./install.sh --prefix DIR  install under DIR
#   ./install.sh --uninstall   remove an install (same prefix options)
#   ./install.sh --yes         don't ask before installing anything
#   ./install.sh --no-ocr      don't offer OCR (tesseract)
#   ./install.sh --no-keys     don't set up capture keys
#
# Missing packages are installed after asking: with pacman on Arch and
# CachyOS, with apt on Debian, Ubuntu, Pop!_OS, and Mint, with dnf on
# Fedora. Building from source, Rust comes from rustup on apt systems
# (apt's is often too old);
# on apt and dnf systems the icon font is downloaded from the Nerd Fonts
# releases. Elsewhere the script lists what to install and stops.
#
# Capture keys (Print and friends, see scripts/keybinds.sh): on COSMIC
# (Pop!_OS) they are added to COSMIC's custom shortcuts after asking, in
# place of its own screenshot key. On Hyprland the lines to add are
# printed, since configs differ too much to edit safely.

set -euo pipefail

cd "$(dirname "$(readlink -f "$0")")"

PREFIX="$HOME/.local"
SUDO=()
UNINSTALL=0
ASSUME_YES=0
WANT_OCR=1
WANT_KEYS=1
COSMIC_DIR="${XDG_CONFIG_HOME:-$HOME/.config}/cosmic/com.system76.CosmicSettings.Shortcuts"
COSMIC_KEYS="$COSMIC_DIR/v1/custom"
APP_ID=io.github.crome1394.Tack
# A release download: bin/tack is built with gtk4-layer-shell, and
# bin/tack-plain without it, for systems that don't package it.
PREBUILT=0
[[ -x bin/tack && -x bin/tack-plain ]] && PREBUILT=1

RUST_MIN=1.93
GTK_MIN=4.14
# A pinned release and its SHA-256, so the download can't change under us.
# To update: pick a release, then
#   gh api repos/ryanoasis/nerd-fonts/releases/tags/vX.Y.Z \
#     -q '.assets[] | select(.name=="NerdFontsSymbolsOnly.tar.xz") | .digest'
FONT_VERSION=v3.5.1
FONT_SHA256=01172f37db8543edb102e5cb5c64101c9f4686630804d49b419aa07b23a69996
FONT_URL=https://github.com/ryanoasis/nerd-fonts/releases/download/$FONT_VERSION/NerdFontsSymbolsOnly.tar.xz
FONT_DIR="${XDG_DATA_HOME:-$HOME/.local/share}/fonts/NerdFontsSymbolsOnly"

usage() {
  # The comment block at the top of this file.
  sed -n '2,/^$/p' "$0" | sed -e 's/^# \{0,1\}//' -e '/^$/d'
}

while (($#)); do
  case $1 in
    --system) PREFIX=/usr; SUDO=(sudo) ;;
    --prefix)
      [[ $# -ge 2 && -n $2 ]] || { echo "install.sh: --prefix needs a folder" >&2; exit 2; }
      PREFIX=$2; shift ;;
    --uninstall) UNINSTALL=1 ;;
    -y | --yes) ASSUME_YES=1 ;;
    --no-ocr) WANT_OCR=0 ;;
    --no-keys) WANT_KEYS=0 ;;
    -h | --help) usage; exit 0 ;;
    *) echo "install.sh: unknown option: $1" >&2; usage >&2; exit 2 ;;
  esac
  shift
done

say() { printf '\033[1m==>\033[0m %s\n' "$*"; }
warn() { printf '\033[33m  !\033[0m %s\n' "$*"; }
die() { echo "install.sh: $*" >&2; exit 1; }
have() { command -v "$1" >/dev/null 2>&1; }

# ask "Question?": yes unless the answer starts with n. --yes skips it.
ask() {
  ((ASSUME_YES)) && return 0
  local answer
  read -r -p "    $1 [Y/n] " answer || answer=n
  [[ ${answer:-y} == [Yy]* ]]
}

# version_ge A B: A >= B, comparing like version numbers.
version_ge() { printf '%s\n%s\n' "$2" "$1" | sort -V -C; }

# The prebuilt install, as `make install` does it for a build: no make
# needed, since desktops don't all have it.
install_prebuilt() {
  local bin=$1 apps="$PREFIX/share/applications" icons="$PREFIX/share/icons/hicolor/scalable/apps"
  "${SUDO[@]}" install -Dm755 "$bin" "$PREFIX/bin/tack"
  "${SUDO[@]}" install -d "$apps" "$icons"
  for f in "$APP_ID" "$APP_ID.Settings"; do
    sed "s|@BINDIR@|$PREFIX/bin|" "data/$f.desktop.in" | "${SUDO[@]}" tee "$apps/$f.desktop" >/dev/null
    "${SUDO[@]}" chmod 644 "$apps/$f.desktop"
  done
  "${SUDO[@]}" install -m644 "data/$APP_ID.svg" "$icons/$APP_ID.svg"
  "${SUDO[@]}" install -Dm755 scripts/keybinds.sh "$PREFIX/share/tack/keybinds.sh"
  update-desktop-database "$apps" 2>/dev/null || true
  gtk-update-icon-cache -qtf "$PREFIX/share/icons/hicolor" 2>/dev/null || true
}

if ((UNINSTALL)); then
  say "Removing Tack from $PREFIX"
  if ((PREBUILT)); then
    "${SUDO[@]}" rm -f "$PREFIX/bin/tack" "$PREFIX/share/applications/$APP_ID.desktop" \
      "$PREFIX/share/applications/$APP_ID.Settings.desktop" \
      "$PREFIX/share/icons/hicolor/scalable/apps/$APP_ID.svg"
    "${SUDO[@]}" rm -rf "$PREFIX/share/tack"
    update-desktop-database "$PREFIX/share/applications" 2>/dev/null || true
  else
    "${SUDO[@]}" make uninstall PREFIX="$PREFIX"
  fi
  for f in "$COSMIC_DIR"/v*/custom; do
    if [[ -f $f ]] && grep -q '// tack: begin' "$f"; then
      say "Removing Tack's keys from COSMIC's shortcuts (backup: $f.bak)"
      scripts/keybinds.sh cosmic-remove "$f"
    fi
  done
  exit 0
fi

# rustup installs cargo here without always adding it to PATH.
cargo_path() {
  if [[ -x $HOME/.cargo/bin/cargo && ":$PATH:" != *":$HOME/.cargo/bin:"* ]]; then
    export PATH="$HOME/.cargo/bin:$PATH"
  fi
}
cargo_path

if have pacman; then
  FAMILY=arch
elif have apt-get; then
  FAMILY=apt
elif have dnf; then
  FAMILY=dnf
else
  FAMILY=other
fi

rust_ok() {
  have cargo && have rustc || return 1
  version_ge "$(rustc --version | awk '{print $2}')" "$RUST_MIN"
}
# Prebuilt, a library is there when the program that needs it starts: a
# missing library, or a GTK too old for its symbols, stops it loading.
if ((PREBUILT)); then
  gtk_ok() { bin/tack-plain --version >/dev/null 2>&1; }
  layer_ok() { bin/tack --version >/dev/null 2>&1; }
else
  gtk_ok() { have pkg-config && pkg-config --atleast-version="$GTK_MIN" gtk4 2>/dev/null; }
  layer_ok() { have pkg-config && pkg-config --exists gtk4-layer-shell-0 2>/dev/null; }
fi

# gtk4-layer-shell puts the capture overlay above every window. Ubuntu
# 24.04 doesn't package it; there Tack is built without it and the
# overlay is a fullscreen window instead.
layer_available() {
  case $FAMILY in
    arch | dnf) return 0 ;;
    apt)
      local c pkg=libgtk4-layer-shell-dev
      ((PREBUILT)) && pkg=libgtk4-layer-shell0
      c=$(apt-cache policy "$pkg" 2>/dev/null | awk '/Candidate:/ {print $2}')
      [[ -n $c && $c != "(none)" ]] ;;
    *) return 1 ;;
  esac
}
font_ok() {
  have fc-list || return 1
  # Read the list first: grep -q in a pipeline would trip pipefail.
  local fonts
  fonts=$(fc-list : family)
  grep -qi "Symbols Nerd Font" <<<"$fonts"
}

# What is missing, by need. Each family maps a need to its package below.
needs=()      # required to build or run
wants=()      # nice to have
say "Checking dependencies"
if ((!PREBUILT)); then
  rust_ok || needs+=(rust)
  have cc || needs+=(cc)
  have make || needs+=(make)
  have pkg-config || needs+=(pkgconf)
fi
gtk_ok || needs+=(gtk4)
NO_LAYER=0
if ! layer_ok; then
  if layer_available; then
    needs+=(layer-shell)
  else
    NO_LAYER=1
    export CARGO_FLAGS=--no-default-features
    warn "gtk4-layer-shell isn't packaged here: the capture overlay will be a fullscreen window."
  fi
fi
font_ok || needs+=(font)
have wl-copy || wants+=(wl-clipboard)
have notify-send || wants+=(notify)
have grim || wants+=(grim)
have tesseract || wants+=(ocr)

# The package for a need, or nothing when it doesn't come from the
# package manager on this system.
package() {
  # Prebuilt, only the libraries themselves; a build needs their headers.
  if ((PREBUILT)); then
    case $FAMILY:$1 in
      apt:gtk4) echo libgtk-4-1; return ;;
      apt:layer-shell) echo libgtk4-layer-shell0; return ;;
      dnf:gtk4) echo gtk4; return ;;
      dnf:layer-shell) echo gtk4-layer-shell; return ;;
    esac
  fi
  case $FAMILY:$1 in
    arch:rust) have rustup || echo rust ;;   # rustup and rust conflict
    arch:cc) echo gcc ;;
    arch:pkgconf) echo pkgconf ;;
    arch:gtk4) echo gtk4 ;;
    arch:layer-shell) echo gtk4-layer-shell ;;
    arch:font) echo ttf-nerd-fonts-symbols ;;
    arch:notify) echo libnotify ;;
    arch:ocr) printf '%s\n' tesseract tesseract-data-eng ;;
    apt:rust) have curl || echo curl ;;      # for rustup
    apt:cc) echo build-essential ;;
    apt:pkgconf) echo pkg-config ;;
    apt:gtk4) echo libgtk-4-dev ;;
    apt:layer-shell) echo libgtk4-layer-shell-dev ;;
    apt:font)
      have curl || echo curl
      have xz || echo xz-utils
      have fc-list || echo fontconfig ;;
    apt:notify) echo libnotify-bin ;;
    apt:ocr) echo tesseract-ocr ;;
    dnf:rust) printf '%s\n' rust cargo ;;
    dnf:cc) echo gcc ;;
    dnf:pkgconf) echo pkgconf-pkg-config ;;
    dnf:gtk4) echo gtk4-devel ;;
    dnf:layer-shell) echo gtk4-layer-shell-devel ;;
    dnf:font)
      have curl || echo curl
      have xz || echo xz
      have fc-list || echo fontconfig ;;
    dnf:notify) echo libnotify ;;
    dnf:ocr) printf '%s\n' tesseract tesseract-langpack-eng ;;
    *:make | *:wl-clipboard | *:grim) echo "$1" ;;
  esac
}

# Optional packages, asked for apart from the required ones; OCR alone.
extras=()
if [[ $FAMILY != other ]]; then
  opt=()
  for w in "${wants[@]}"; do
    [[ $w == ocr ]] || opt+=("$w")
  done
  if ((${#opt[@]})) &&
    ask "Also install ${opt[*]} (copy that outlives the app, notifications, fast screen grabs)?"; then
    extras+=("${opt[@]}")
  fi
  if ((WANT_OCR)) && [[ " ${wants[*]} " == *" ocr "* ]] &&
    ask "Install OCR (tesseract, English) for 'tack ocr' and the OCR button?"; then
    extras+=(ocr)
  fi
elif ((${#wants[@]})); then
  warn "Optional, not installed: ${wants[*]} (copy that outlives the app, notifications, fast screen grabs, OCR)"
fi

if ((${#needs[@]} == 0 && ${#extras[@]} == 0)); then
  :
elif [[ $FAMILY == other ]]; then
  warn "Missing: ${needs[*]}"
  cat >&2 <<EOF
install.sh: install these, then run this again:
  Rust $RUST_MIN+ and Cargo   https://rustup.rs
  GTK $GTK_MIN+ with headers  gtk4-devel (openSUSE)
  C compiler, make, pkg-config
  Symbols Nerd Font        https://www.nerdfonts.com/font-downloads
EOF
  exit 1
else
  ((${#needs[@]} == 0)) || warn "Missing: ${needs[*]}"

  # An old release can't get a new enough GTK from its own archive. Say
  # so now, before installing anything.
  if [[ $FAMILY == apt && " ${needs[*]} " == *" gtk4 "* ]]; then
    candidate=$(apt-cache policy "$(package gtk4)" 2>/dev/null | awk '/Candidate:/ {print $2}')
    candidate=${candidate#*:}
    if [[ -z $candidate || $candidate == "(none)" ]] || ! version_ge "$candidate" "$GTK_MIN"; then
      die "this release offers GTK ${candidate:-none}; Tack needs GTK $GTK_MIN or newer
  (Ubuntu 24.04, Pop!_OS 24.04, Linux Mint 22, Debian 13, or newer)."
    fi
  fi

  packages=()
  for need in "${needs[@]}" "${extras[@]}"; do
    while read -r p; do
      [[ -n $p && " ${packages[*]} " != *" $p "* ]] && packages+=("$p")
    done < <(package "$need")
  done

  if ((${#packages[@]})); then
    if [[ $FAMILY == arch ]]; then
      ask "Install with pacman: ${packages[*]}?" ||
        die "install the packages above, then run this again."
      sudo pacman -S --needed "${packages[@]}"
    elif [[ $FAMILY == dnf ]]; then
      ask "Install with dnf: ${packages[*]}?" ||
        die "install the packages above, then run this again."
      sudo dnf install -y "${packages[@]}"
    else
      ask "Install with apt: ${packages[*]}?" ||
        die "install the packages above, then run this again."
      sudo apt-get update
      sudo apt-get install -y "${packages[@]}"
    fi
  fi

  # Rust: pacman's and dnf's are current; apt's is often too old, so use
  # rustup there (and wherever the packaged one is still too old).
  if ((!PREBUILT)) && ! rust_ok; then
    if have rustup; then
      ask "Update Rust with rustup (needs $RUST_MIN or newer)?" ||
        die "install Rust $RUST_MIN or newer, then run this again."
      rustup update stable
    elif [[ $FAMILY != arch ]]; then
      have curl || die "curl is needed to install Rust with rustup."
      ask "Install Rust with rustup (https://rustup.rs) for your user?" ||
        die "install Rust $RUST_MIN or newer (https://rustup.rs), then run this again."
      curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs |
        sh -s -- -y --profile minimal
    fi
    cargo_path
    rust_ok || die "Rust $RUST_MIN or newer is still missing (found: $(rustc --version 2>/dev/null || echo none))."
  fi

  # The icon font isn't packaged on Debian, Ubuntu, or Fedora: fetch it
  # for this user.
  if ! font_ok && [[ $FAMILY == apt || $FAMILY == dnf ]]; then
    ask "Download the Symbols Nerd Font (toolbar icons) to $FONT_DIR?" ||
      die "install the Symbols Nerd Font, then run this again."
    tmp=$(mktemp -d)
    trap 'rm -rf "$tmp"' EXIT
    curl -fsSL -o "$tmp/font.tar.xz" "$FONT_URL"
    echo "$FONT_SHA256  $tmp/font.tar.xz" | sha256sum -c --quiet - ||
      die "the font download doesn't match its checksum; nothing was installed."
    # Unpack into the temporary folder, then copy only the font files and
    # the license: nothing in the archive can land anywhere else.
    mkdir "$tmp/font"
    tar -xJf "$tmp/font.tar.xz" -C "$tmp/font" --no-same-owner --no-same-permissions \
      --wildcards '*.ttf' LICENSE
    mkdir -p "$FONT_DIR"
    find "$tmp/font" -maxdepth 1 -type f \( -name '*.ttf' -o -name LICENSE \) \
      -exec install -m644 {} "$FONT_DIR/" \;
    fc-cache -f "$FONT_DIR" >/dev/null
  fi

  headers=" (with headers)"
  ((PREBUILT)) && headers=
  gtk_ok || die "GTK $GTK_MIN or newer$headers is still missing."
  ((NO_LAYER)) || layer_ok || die "gtk4-layer-shell$headers is still missing."
  font_ok || die "the Symbols Nerd Font is still missing."
  ((PREBUILT)) || have cc || die "a C compiler (cc) is still missing."
fi

if ((PREBUILT)); then
  # The layer-shell build when it starts here; else the plain one.
  if layer_ok; then bin=bin/tack; else bin=bin/tack-plain; fi
  gtk_ok || die "the prebuilt Tack doesn't start here: $(bin/tack-plain --version 2>&1 | head -1)
  It needs GTK $GTK_MIN or newer; build from source instead (see docs/install.md)."
  say "Installing $("$bin" --version) to $PREFIX"
  install_prebuilt "$bin"
else
  say "Building (release)"
  make build

  say "Installing to $PREFIX"
  "${SUDO[@]}" make install PREFIX="$PREFIX"
fi

case ":$PATH:" in
  *":$PREFIX/bin:"*) ;;
  *) warn "$PREFIX/bin is not on your PATH; add it to use 'tack' from a terminal." ;;
esac

# ── Capture keys ─────────────────────────────────────────────────────────
TACK_BIN="$PREFIX/bin/tack"
desktop=${XDG_CURRENT_DESKTOP:-}
if ((WANT_KEYS)); then
  if [[ $desktop == *COSMIC* ]]; then
    say "Capture keys for COSMIC"
    scripts/keybinds.sh list | while IFS='|' read -r mods key _ what; do
      printf '    %-20s %s\n' "${mods:+${mods// /+}+}$key" "$what"
    done
    cosmic_v=$(scripts/keybinds.sh cosmic-version)
    if [[ $cosmic_v != v1 ]]; then
      warn "This COSMIC keeps shortcuts in a newer format ($cosmic_v) than Tack knows (v1),"
      warn "so add them in Settings > Input Devices > Keyboard > Keyboard shortcuts > Custom,"
      warn "with commands like: $TACK_BIN capture smart both"
    elif ask "Add these to COSMIC's shortcuts (Print replaces COSMIC's screenshot tool)?"; then
      scripts/keybinds.sh cosmic-add "$COSMIC_KEYS" "$TACK_BIN" | sed 's/^skipped /    already bound, left alone: /'
      echo "    Added. Change or remove them in Settings > Input Devices > Keyboard > Keyboard shortcuts."
    fi
  elif [[ $desktop == *Hyprland* || -n ${HYPRLAND_INSTANCE_SIGNATURE:-} ]]; then
    say "Capture keys for Hyprland: add these to your config"
    if [[ -f ${XDG_CONFIG_HOME:-$HOME/.config}/hypr/hyprland.lua ]]; then
      scripts/keybinds.sh hyprland "$TACK_BIN" lua | sed 's/^/    /'
    else
      scripts/keybinds.sh hyprland "$TACK_BIN" conf | sed 's/^/    /'
    fi
  else
    say "Capture keys: bind these in your desktop's keyboard settings"
    scripts/keybinds.sh list | while IFS='|' read -r mods key args what; do
      printf '    %-20s %s %s   (%s)\n' "${mods:+${mods// /+}+}$key" "$TACK_BIN" "$args" "$what"
    done
  fi
fi

cat <<EOF

Done. Try it:
  tack capture                 select a region, then Enter saves and copies
  tack some-screenshot.png
  Right-click an image in your file manager > Open With > Tack

  tack settings                folder, keys in the overlay, OCR languages
                               (also "Tack Settings" in your app launcher)
  tack doctor                  what capture can use here; run it after
                               a system update if something stops working

On Hyprland, add the window rules from docs/configuration.md so the editor
and pins float. See docs/install.md for capturing on GNOME and COSMIC.
EOF
