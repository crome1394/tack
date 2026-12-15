# Changelog

All notable changes to Tack. The format follows
[Keep a Changelog](https://keepachangelog.com/), and versions follow
[Semantic Versioning](https://semver.org/).

## [Unreleased]

## [1.0.0] - 2026-12-14

### Added
- Release downloads: a prebuilt Tack for x86_64 Linux, built by GitHub
  Actions. Its `install.sh` installs only the libraries Tack needs (no
  Rust or compiler) and picks the build that runs: with gtk4-layer-shell,
  or without it on Ubuntu 24.04 and Mint 22.
- .deb packages for Ubuntu 24.04 and Mint 22, and for Debian 13 and
  Ubuntu 26.04 (with gtk4-layer-shell), with the icon font included.
- `tack keys`: the capture keys and how to bind them on this desktop;
  `tack keys add` and `tack keys remove` edit COSMIC's shortcuts.
- `tack capture`: freezes the screen and lets you drag a region or click a
  window (Hyprland), then adjust it (move, resize from edges and corners,
  arrows nudge) before it is saved. A toolbar under the region and keys
  (set in `[capture.keys]`) save + copy, copy, save, pin, or edit. The
  "Screenshot saved" toast has Edit, Open, and Pin. Grabs with the
  standard capture protocol, else grim, else the desktop's screenshot
  portal. The overlay is a layer surface where
  gtk4-layer-shell is available, else a fullscreen window.
- `tack ocr` and an OCR button in `tack capture`: read a region's text
  with tesseract, copy it, show its start in a toast, and optionally hand
  it to a program. Set in `[ocr]`.
- Installer: Fedora (dnf), tested on Fedora 45 GNOME and KDE.
- Installer: asks about OCR and the optional packages on their own (they
  were only offered when something required was missing), and sets up the
  capture keys: added to COSMIC's shortcuts on Pop!_OS, printed for
  Hyprland (`scripts/keybinds.sh`). `--no-ocr`, `--no-keys`.
- Capture grabs the screen with the standard Wayland capture protocol
  (ext-image-copy-capture) first: about 15 ms, against 0.7 s through
  COSMIC's screenshot portal. grim and the portal remain fallbacks.
- `tack doctor`: what capture and OCR can use on this desktop (overlay,
  screen grab, clipboard, toasts, OCR languages, config, keys).
  `TACK_DEBUG=1` prints capture timings.
- Draw on the region before capturing: arrows, pen, lines, shapes,
  marker, text, numbered counters, pixelate, and blur from the editor, with
  undo and the palette, in a row above the capture buttons.
- The capture overlay uses GTK's GL renderer unless `GSK_RENDERER` is set:
  it appears in about 0.3 s on Pop!_OS 26.04, against 1.1 s with Vulkan.
- `tack config get` (JSON) and `tack config set KEY VALUE…` for the
  capture and OCR settings, checked like the settings window, for other
  programs such as a desktop bar.
- Settings window (gear icon in the header, `tack settings`, or **Tack
  Settings** in the app launcher) with Editor, Capture, and OCR pages:
  default color, size, and view; capture folder, file name, toast,
  adjusting, and overlay keys (recorded by pressing them); OCR languages,
  copying, toast, and program. Saved to `config.toml` line by line.
- `install.sh` supports Ubuntu-based systems (Ubuntu, Pop!_OS, Mint,
  Debian): it installs packages with apt, Rust with rustup, and the icon
  font from the Nerd Fonts releases, and stops early on releases whose
  GTK is too old. It also checks the Rust version and the C compiler.

### Changed
- Capture's text-reading button and action are called OCR (`tack capture
  region ocr`; `text` still works), so they aren't confused with the Text
  drawing tool. Its default key is Ctrl+O; a key you set stays.
- Needs Rust 1.93 or newer and, where packaged, gtk4-layer-shell.

### Fixed
- Capture: moving the region shows a four-way arrow; it showed a plain
  arrow in most cursor themes.
- Editor: the pointer shows what a drag will do: a crosshair for the
  drawing tools and crop, a text cursor for Text, a four-way arrow over a
  mark with Select, and a hand while Space is held to pan.
- Editor: the bar scrolls sideways when the window is too narrow for it,
  so the window fits screens under about 1150 pixels wide instead of
  running past the edge. It opens wide enough for the whole bar when the
  screen allows, COSMIC included.
- Editor: sized for the smallest monitor, and no crash on a screen
  narrower than 1200 pixels.
- `tack capture screen` took the first monitor outside Hyprland. With
  several monitors it now selects the one under the pointer; click to
  capture it.
- Installer: the Symbols Nerd Font comes from a pinned release (v3.5.1)
  and is checked against its SHA-256; only the font files are unpacked.
- A pin's Copy uses `copy-command` from the config, as the editor and
  capture do; it always used wl-copy.
- Capture file names stay in the folder: `.`, `..`, and names whose date
  codes write a `/` (`%D`, `%x`) are refused, and checked again on save.
- Editor: one title bar on GNOME, COSMIC, and KDE. Tack's header is now
  the window's title bar; the desktop added a second one above it.
- Capture overlay: middle-click opens the color ring, as in the editor.
- Capture overlay: the cross, move, resize, and text cursors show; they
  were set on a widget the pointer is never over.
- Capture toolbar: no longer off the screen for a region on the right; it
  was measured while hidden, as 0 wide.
- `make install` no longer installs a stale binary: it rebuilds when the
  sources changed. Under `sudo` it asks you to run `make` first instead
  of building as root.

## [0.1.0] - 2026-11-06

First release.

### Added
- Editor with select and move, crop, pen, marker, line, arrow, rectangle,
  ellipse, text, numbered counters, pixelate, and blur; undo and redo; zoom
  and pan. Opens at 1:1.
- Middle-click color ring with the palette and a full color picker.
- Screen pins: borderless 1:1 windows you drag, fade, and close like any
  window. One small process holds every pin.
- Satty-compatible command line, plus a `pin` action and `tack pin`.
- `~/.config/tack/config.toml` for defaults and the palette.
- Desktop entry and icon, so images can be opened with Tack from a file
  manager. `install.sh`, `make install`, and an Arch `PKGBUILD`.
