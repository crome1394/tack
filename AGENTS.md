# AGENTS.md

Tack: a screenshot editor and image pinner for Wayland (Hyprland, CachyOS;
also Ubuntu-based systems from 24.04),
written in Rust with GTK4. It replaces satty (same command-line flags) and
brings flameshot's editor tools and screen pins.

Goals, in priority order:
1. Lean: fast startup, low memory, nothing running when no editor or pin is open.
2. Easy to change: small modules with one job each.
3. Correct and safe: no shell, no command built from untrusted text, atomic
   saves, clear errors when a program or file is missing.
4. Satty compatibility for the flags a capture script uses.

## Layout
- `src/main.rs`: picks the editor, capture, OCR, pins, or a helper
  (`settings`, `doctor`, `config`, `keys`, `toast`) from the command line.
- `src/cli.rs`: flags (satty-compatible) and the subcommands.
- `src/config.rs`: `~/.config/tack/config.toml`, merged under the flags.
- `src/editor/`: the editor. `doc.rs` holds the image, annotations, and undo
  history; `shapes.rs` draws annotations; `effects.rs` pixelates and blurs;
  `state.rs` applies tools, input, and the view; `toolbar.rs` builds the controls;
  `actions.rs` copies, saves, and pins; `mod.rs` builds the window.
- `src/editor/ring.rs`: the middle-click color ring.
- `src/settings/`: the settings window (`tack settings`, or the editor's
  gear). One file per page (`general.rs`, `capture.rs`, `ocr.rs`) and
  `keybutton.rs` for recording keys. Save writes keys with
  `config::set_keys`, keeping the rest of the file as it is.
- `src/capture/`: `tack capture`. `grab.rs` grabs the screen (the
  ext-image-copy-capture protocol in `wlcopy.rs`, else grim, else the
  screenshot portal; `TACK_GRAB` forces one); `select.rs` is the region geometry; `keys.rs`
  parses overlay keys; `overlay.rs` is the overlay (layer shell when the
  `layer-shell` feature is on); `hypr.rs` asks hyprctl for windows;
  `ocr.rs` reads text with tesseract (`tack ocr`); `marks.rs` lets the
  editor's tools draw on the region (one `Editor` over the whole shot);
  `mod.rs` runs the actions and the toast (`tack toast FILE`).
- `src/config_cmd.rs`: `tack config get` / `set` for other programs. Its
  JSON has `format`; raise `config_cmd::FORMAT` only when a field changes
  meaning or goes away (the Quickshell bar refuses a newer format).
- `src/capture/doctor.rs`: `tack doctor`. Add a line when capture gains a
  new outside dependency.
- `src/pin.rs`: the pin service. Pins are normal borderless windows (a
  Hyprland window rule floats them). One process holds every pin and exits
  when the last one closes. A second `tack pin` hands its files to the
  running one.
- `src/image_io.rs`: loading and saving images.
- `data/`: the desktop entry (`.desktop.in`, `@BINDIR@` is filled in by
  `make install`) and the app icon. `packaging/arch/`: the PKGBUILD.
- `install.sh`: checks dependencies (pacman, apt, or dnf), builds, and runs
  `make install`. Arch-based, Ubuntu-based, and Fedora are supported.
- `scripts/screenshots.sh`: remakes the capture screenshots in
  `docs/screenshots` from the real overlay on GTK's headless Broadway
  display (`capture/overlay_shots.rs`, an ignored test). Run it after
  changing how the overlay looks.
- `scripts/keybinds.sh`: the capture keys. Lists them, prints Hyprland
  lines, and adds or removes them in COSMIC's custom shortcuts (RON, between
  `// tack: begin` and `// tack: end`). Keep it passing shellcheck.

## Rules
- `cargo clippy --all-targets -- -D warnings` and `cargo fmt --check` pass.
- External programs run with an argument list (`std::process::Command`),
  never through a shell. The copy command is split on whitespace.
- Annotations live in image pixels. The view (zoom and pan) is applied only
  when drawing on screen; export draws at 1:1.
- Pins show the image at 1:1 physical pixels with no border.
- Keep user-visible text short and plain.
