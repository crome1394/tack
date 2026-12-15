# Install

Tack runs on **Arch-based** systems (Arch, CachyOS, EndeavourOS, Manjaro),
**Ubuntu-based** systems (Ubuntu, Pop!_OS, Linux Mint, Debian), and
**Fedora**. It needs a Wayland session and GTK 4.14 or newer; X11 isn't
supported.

| Distribution | Works from |
|---|---|
| Arch, CachyOS, EndeavourOS, Manjaro | Any current install |
| Ubuntu, Kubuntu, Xubuntu | 24.04 |
| Pop!_OS (COSMIC) | 26.04 |
| Fedora (Workstation, KDE) | 45 |
| Linux Mint | 22 |
| Debian | 13 (trixie) |

Older releases (Ubuntu 22.04, Pop!_OS 22.04, Debian 12) ship an older GTK
and can't run Tack.

## Quick install

There are three ways in: a package on Debian and Ubuntu, a download that
installs anywhere, or building from source. All give the same Tack.

**A .deb package** (Debian, Ubuntu, Pop!_OS, Mint; x86_64): from the
[releases page](https://github.com/crome1394/tack/releases), pick the one
for your system, then install it with apt, which brings in what Tack needs
(the icon font is in the package):

| Package | For |
|---|---|
| `tack_1.0.0_amd64_ubuntu-24.04.deb` | Ubuntu 24.04, Linux Mint 22 |
| `tack_1.0.0_amd64_debian-13-ubuntu-26.04.deb` | Debian 13, Ubuntu 26.04, Pop!_OS 26.04, and newer |

```sh
sudo apt install ./tack_1.0.0_amd64_ubuntu-24.04.deb
tack keys          # the capture keys for your desktop (tack keys add on COSMIC)
```

`sudo apt remove tack` removes it. Updates aren't automatic: install the
next release's package the same way.

**Download a release** (x86_64): nothing to build, so no Rust or compiler.

```sh
curl -LO https://github.com/crome1394/tack/releases/latest/download/tack-1.0.0-x86_64-linux.tar.gz
tar -xzf tack-1.0.0-x86_64-linux.tar.gz
cd tack-1.0.0-x86_64-linux
./install.sh            # to ~/.local, no root needed
./install.sh --system   # or system-wide, to /usr
```

Or download it from the [releases page](https://github.com/crome1394/tack/releases),
where each download's `.sha256` lets you check it
(`sha256sum -c tack-*.sha256`). The download holds two builds: one with
gtk4-layer-shell, for Arch, Fedora, Debian 13, and Ubuntu 26.04 (Pop!_OS
26.04), and one without it, for Ubuntu 24.04 and Mint 22. The installer
uses the one that starts on your system. The download and building from
source both use `install.sh`, with the same options.

**Build from source**: any architecture, and the newest code.

```sh
git clone https://github.com/crome1394/tack.git
cd tack
./install.sh            # to ~/.local, no root needed
./install.sh --system   # or system-wide, to /usr
```

The script checks what's missing, asks, installs it, then (from source)
builds Tack and installs it. It asks separately about the optional packages and about
OCR (`--no-ocr` skips that), then sets up the capture keys (`--no-keys`
skips that). Add `--yes` to skip the questions. `./install.sh --uninstall`
removes Tack again, and its COSMIC keys.

| | Arch-based | Ubuntu-based |
|---|---|---|
| Packages | `pacman` | `apt` |
| Rust (from source only) | the `rust` package (or your rustup) | rustup, for your user (apt's Rust is too old) |
| Icon font | `ttf-nerd-fonts-symbols` | downloaded from the Nerd Fonts releases to `~/.local/share/fonts` |

## Capture keys

The same keys everywhere. `tack keys` lists them for your desktop, with
how to bind them there:

| Key | Does |
|---|---|
| Print | `tack capture`: a region or window, saved and copied |
| Shift+Print | a region, copied only |
| Super+Print | a region, saved and opened in Tack |
| Super+Shift+Print | a whole monitor, copied only |
| Alt+Print | a window, copied only |
| Super+Alt+, | edit the latest screenshot |
| Ctrl+Print | `tack ocr`: read a region's text and copy it |

- **COSMIC (Pop!_OS):** the installer asks (or run `tack keys add`), then adds them to
  `~/.config/cosmic/com.system76.CosmicSettings.Shortcuts/v1/custom`
  (backed up to `custom.bak`). Print then opens Tack instead of the COSMIC
  screenshot tool. A key you already bound is left alone. Change them in
  **Settings → Input Devices → Keyboard → Keyboard shortcuts**. If a
  future COSMIC stores shortcuts in a newer format than v1, the installer
  doesn't write the file and lists the commands to add there instead.
  `tack keys remove` takes them out again.
- **Hyprland:** the installer (and `tack keys`) prints the lines (Lua or
  `hyprland.conf` style) for you to paste into your config.
- **GNOME:** add them in **Settings → Keyboard → View and Customize
  Shortcuts → Custom Shortcuts**. Print is GNOME's own screenshot key:
  remove it under **Screenshots** first, or use another key.
- **KDE Plasma:** add them in **System Settings → Keyboard → Shortcuts →
  Add New → Command or Script**. Print belongs to Spectacle until you
  clear it there.
- **Elsewhere:** bind the commands in your desktop's keyboard settings.

## Dependencies

To install by hand instead of with the script:

| | Arch-based | Ubuntu-based | |
|---|---|---|---|
| GTK 4.14+ | `gtk4` | `libgtk-4-dev` | required |
| Layer shell (capture overlay above every window) | `gtk4-layer-shell` | `libgtk4-layer-shell-dev` (24.10+, e.g. Pop!_OS 26.04) | required where packaged |
| C compiler, make, pkg-config | `base-devel` | `build-essential pkg-config` | to build |
| Rust 1.93+ | `rust` | [rustup](https://rustup.rs) | to build |
| Toolbar icons | `ttf-nerd-fonts-symbols` | [Symbols Nerd Font](https://github.com/ryanoasis/nerd-fonts/releases/latest) (`NerdFontsSymbolsOnly`) | required |
| Clipboard that outlives the app | `wl-clipboard` | `wl-clipboard` | recommended |
| Notifications | `libnotify` | `libnotify-bin` | optional |
| Screen grabs on older wlroots desktops | `grim` | `grim` | optional: Tack uses the standard capture protocol first, then grim, then the screenshot portal |
| OCR (`tack ocr`, the OCR button) | `tesseract tesseract-data-eng` | `tesseract-ocr` | optional |
| WebP images | `webp-pixbuf-loader` | `webp-pixbuf-loader` | optional |

Ubuntu-based, in one go:

```sh
sudo apt install build-essential pkg-config libgtk-4-dev wl-clipboard libnotify-bin
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
```

Fedora, in one go (the font isn't packaged: `install.sh` downloads it):

```sh
sudo dnf install rust cargo gcc make pkgconf-pkg-config gtk4-devel gtk4-layer-shell-devel wl-clipboard libnotify
```

## Build by hand

```sh
make                             # build
make install                     # to ~/.local
sudo make install PREFIX=/usr    # or system-wide (run `make` first)
```

This installs the `tack` binary, an app icon, and a desktop entry, so
**Open With → Tack** shows up for images in any file manager.
`make uninstall` removes them again.

Arch users can also build a package with `packaging/arch/PKGBUILD`
(`makepkg -si`).

## Desktops

Tack is developed on Hyprland. It works on other Wayland desktops, with
these differences:

| | Hyprland, Sway, other wlroots | GNOME, KDE Plasma, COSMIC |
|---|---|---|
| Editor, tools, settings, copy, save | Yes | Yes |
| `tack capture`, `tack ocr` | Yes | Yes. Click-a-window is Hyprland only: elsewhere smart is a region. GNOME and KDE grab through the screenshot portal, which asks once for permission |
| Pins float without a border | With the [window rules](configuration.md#hyprland) | Pins open as normal windows. Use the window menu's **Always on Top** if it has one |
| `tack pin --at X,Y` | Hyprland only | Ignored: the pin opens where the desktop puts it |

### Tested

Tack is developed on CachyOS. The others were fresh installs in a VM, then
`install.sh`, `tack doctor`, and a capture
with drawing, the color ring, save, copy, the toast, and the editor.

| System | Overlay | Screen grab |
|---|---|---|
| CachyOS, Hyprland | layer shell | capture protocol |
| Pop!_OS 26.04, COSMIC | layer shell | capture protocol, about 15 ms |
| Fedora 45, KDE Plasma | layer shell | portal (asks once) |
| Fedora 45, GNOME | fullscreen window | portal (asks once), about 60 ms |
| Ubuntu 24.04, GNOME | fullscreen window (no layer shell package) | portal (asks once), about 90 ms |

GNOME has no layer shell, so its overlay is a fullscreen window, and its
first capture shows **Allow Apps to Take Screenshots?**: choose Allow.

## After a system update

Run `tack doctor`. It checks what capture and OCR can use on this desktop
(overlay, screen grab, clipboard, toasts, OCR languages, the config file,
and your capture keys) and exits non-zero if something is broken. It saves
nothing: its test grabs of the screen are thrown away.

If capturing is slow, `TACK_DEBUG=1 tack capture` prints how the screen
was grabbed and how long each step took, up to the overlay's first frame.
The overlay draws with GTK's GL renderer: the default Vulkan renderer took
almost a second to start on Pop!_OS 26.04. To try another, set it yourself,
for example `GSK_RENDERER=cairo tack capture`; Tack keeps yours.

Tack leans on standard interfaces so updates don't break it: the
wlr-layer-shell protocol (checked at run time, else a fullscreen
window), the standard ext-image-copy-capture protocol (the successor to
wlroots screencopy, on COSMIC and Hyprland), then grim, then the
freedesktop screenshot portal, and COSMIC's v1 shortcuts format (a newer
one is detected, not overwritten). `TACK_GRAB=copy`, `grim`, or `portal`
forces one way of grabbing, to compare.
