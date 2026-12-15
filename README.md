# Tack

<img src="data/io.github.crome1394.Tack.svg" width="96" align="right" alt="">

**Mark up a screenshot. Pin it to your screen. Get back to work.**

<p>
  <a href="CHANGELOG.md"><img src="https://img.shields.io/badge/version-1.0.0-blue" alt="Version 1.0.0"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-green" alt="MIT license"></a>
  <img src="https://img.shields.io/badge/rust-1.93%2B-orange?logo=rust" alt="Rust 1.93+">
  <img src="https://img.shields.io/badge/GTK-4.14%2B-4a86cf?logo=gtk" alt="GTK 4.14+">
  <img src="https://img.shields.io/badge/Wayland-Hyprland%20%7C%20COSMIC%20%7C%20KDE%20%7C%20GNOME-ffbc00?logo=wayland" alt="Wayland: Hyprland, COSMIC, KDE, and GNOME">
  <img src="https://img.shields.io/badge/Arch-supported-1793d1?logo=archlinux" alt="Arch supported">
  <img src="https://img.shields.io/badge/Ubuntu-24.04%2B-e95420?logo=ubuntu" alt="Ubuntu 24.04+">
  <img src="https://img.shields.io/badge/Fedora-45%2B-51a2da?logo=fedora" alt="Fedora 45+">
</p>

Tack is a fast screenshot tool for Wayland, written in Rust and GTK4.
Capture a region, draw on it, then save it, copy it, **pin it over your
work**, or read its text (OCR). It runs on Hyprland, COSMIC, KDE Plasma, and
GNOME, and it speaks satty's command line, so it drops into the capture
script you already have.

<p align="center">
  <img src="docs/screenshots/editor.png" width="49%" alt="The Tack editor with its tool bar under the image">
  <img src="docs/screenshots/capture-draw.png" width="49%" alt="Capturing a region: a box, an arrow, numbered steps, and a blur drawn on it before saving">
</p>

## Features

| | |
|---|---|
| **Capture** | `tack capture` freezes the screen; drag a region or click a window, then adjust it and draw on it before saving. Save, copy, pin, edit, or read the text (OCR) from a toolbar or keys. See [Capture](docs/usage.md#capture). |
| **Screen pins** | The image at 1:1, with no border or window chrome. Drag, scroll to fade, close with your usual keybind. Pins stay open after the editor closes. |
| **Markup tools** | Arrow, line, rectangle, ellipse, pen, highlighter, text, numbered steps, pixelate, blur, and crop. Undo, redo, and zoom. The same tools work on the region while capturing. |
| **Color ring** | Middle-click for your palette in a ring around the pointer, plus a full color picker. |
| **Settings** | A settings window (the gear, `tack settings`, or Tack Settings in your launcher) for the editor defaults, capture folder and keys, and OCR languages. |
| **Satty-compatible** | Swap `satty` for `tack` and keep your flags. |
| **Lean** | A 2.3 MB binary that opens instantly. Nothing runs when no editor or pin is open. |

## Quick start

Download a release (x86_64, nothing to build):

```sh
curl -LO https://github.com/crome1394/tack/releases/latest/download/tack-1.0.0-x86_64-linux.tar.gz
tar -xzf tack-1.0.0-x86_64-linux.tar.gz && cd tack-1.0.0-x86_64-linux
./install.sh                           # to ~/.local, no root needed
```

On Debian and Ubuntu there are also `.deb` packages on the
[releases page](https://github.com/crome1394/tack/releases): see
[Install](docs/install.md#quick-install). Or build from source (any
architecture; needs Rust 1.93+, which the installer sets up):

```sh
git clone https://github.com/crome1394/tack.git && cd tack
./install.sh
```

Then:

```sh
tack capture                           # select, adjust, Enter: save + copy
tack ocr                               # read a region's text and copy it
tack pin shot.png                      # pin to the screen
```

Works on Wayland: Arch-based systems, Ubuntu-based ones from 24.04
(Pop!_OS 26.04, Mint, Debian 13), and Fedora, on Hyprland, COSMIC, KDE
Plasma, and GNOME. `install.sh` installs what's missing with pacman, apt,
or dnf. Releases are on the [releases page](https://github.com/crome1394/tack/releases).
See [Install](docs/install.md) for dependencies and desktop notes.

## Documentation

| Document | What's in it |
|---|---|
| [Install](docs/install.md) | Supported distributions, dependencies, `install.sh`, desktop notes |
| [Usage](docs/usage.md) | Commands, satty flags, keyboard and mouse shortcuts |
| [Configuration](docs/configuration.md) | Settings window, `config.toml` keys, Hyprland window rules |
| [Architecture](ARCHITECTURE.md) | How the code fits together |
| [Changelog](CHANGELOG.md) | What changed in each release |
| [Contributing](CONTRIBUTING.md) | Building, checks, and code rules |

## License

[MIT](LICENSE)
