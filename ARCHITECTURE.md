# Architecture

Tack is one Rust binary. The command picks what it does: the **editor**
(`tack -f shot.png`), **capture** (`tack capture`, `tack ocr`), the **pin
service** (`tack pin shot.png`), and small helpers (`tack settings`,
`tack doctor`, `tack config`, `tack keys`, and `tack toast`, which capture starts).
They use GTK4 and cairo. Nothing runs in the background when no editor,
capture, or pin is open.

```
                  ┌──────────────── tack ─────────────────┐
 command line ───▶│ main.rs → cli.rs (clap) → config.rs   │
                  │           (flags > file > defaults)   │
                  └───┬───────────────┬───────────────┬───┘
                      │ -f FILE       │ capture, ocr  │ pin
                      ▼               ▼               ▼
                   editor/ ◀─Edit── capture/ ──Pin──▶ pin.rs
                      │          grab, overlay,      one process per session;
                      │          marks (editor       more `tack pin` calls hand
                      │          tools), ocr         their files over D-Bus
          ┌───────────┼──────────────┐
     image_io.rs  clipboard.rs   notify.rs
   (load, atomic  (copy command, (notify-send)
     save)         wl-copy, GTK)
```

The editor's Pin action and capture's Pin both save a PNG to
`$XDG_RUNTIME_DIR/tack` and hand it to the pin service.

## Modules

| Module | Job |
|---|---|
| `main.rs` | Picks the editor, capture, OCR, pins, or a helper from the command line. |
| `cli.rs` | Satty-compatible flags and the subcommands (`capture`, `ocr`, `pin`, `settings`, `doctor`, `config`, `keys`, `toast`). |
| `config.rs` | Reads `~/.config/tack/config.toml` and merges it under the flags into `Settings`. Writes the settings window's keys back. |
| `image_io.rs` | Loads images through gdk-pixbuf; encodes and writes them atomically (temp file, then rename). |
| `clipboard.rs` | Copies images and text: the configured command, else `wl-copy`, else GTK's clipboard. |
| `notify.rs` | Desktop notifications, when `notify-send` is installed. |
| `runtime.rs` | The private folder pinned images live in while they are on screen. |
| `capture/doctor.rs` | `tack doctor`: checks the overlay, grab (capture protocol, grim, portal), clipboard, toasts, OCR, config, and keys. |
| `keys.rs` | `tack keys`: shows the capture keys for the desktop, or adds them to COSMIC's shortcuts, through `keybinds.sh` (installed in `PREFIX/share/tack`). |
| `config_cmd.rs` | `tack config get` (JSON) and `set KEY VALUE…`: checked, written with `config::set_keys`. |
| `capture/mod.rs` | `tack capture`: grab, overlay, then save, copy, pin, or edit. The toast runs as `tack toast FILE`. |
| `capture/grab.rs` | One still image of the desktop: `wlcopy.rs`, else `grim -t ppm`, else the screenshot portal. Crops regions at full resolution. |
| `capture/wlcopy.rs` | The standard Wayland capture protocols (ext-image-capture-source, ext-image-copy-capture): each monitor into shared memory, painted at its xdg-output place. Pure Rust (wayland-client), deadlines on every wait. |
| `capture/overlay.rs` | The overlay: a layer surface per monitor (fullscreen window without layer shell). The screen is one texture; shade, border, and handles are GSK nodes. |
| `capture/marks.rs` | Drawing on the region: one editor `Editor` over the whole shot, a view per monitor, exported cropped to the region. |
| `capture/select.rs` | Region geometry: new, move, resize, nudge, snap. Tested without a display. |
| `capture/keys.rs` | Overlay keys like `Ctrl+C`. |
| `capture/ocr.rs` | `tack ocr` and the OCR button: tesseract, then copy, the toast, and an optional program. |
| `capture/hypr.rs` | Hyprland extras: window rectangles, focused monitor, hardware cursor during the grab. |
| `pin.rs` | Pins: borderless 1:1 windows. Drag, fade, close, right-click menu. |
| `editor/mod.rs` | Builds the window (header, canvas, bar) and wires input and keys. |
| `editor/state.rs` | The `Editor`: current tool, color, size, view (zoom and pan), and what a press, drag, or release does. |
| `editor/doc.rs` | The `Doc`: the screenshot, annotations, crop, and undo history. |
| `editor/shapes.rs` | Draws annotations with cairo; bounds and hit tests for Select. |
| `editor/effects.rs` | Pixelate and blur, rendered once when a drag ends. |
| `editor/toolbar.rs` | The bar under the image. Sends `Request`s; `sync` mirrors the editor. |
| `editor/ring.rs` | The middle-click color ring. |
| `settings/` | The settings window: Editor, Capture, and OCR pages. `tack settings` opens it alone. Save writes each table with `config::set_keys`. |
| `editor/actions.rs` | Copy, save, save as, pin, exit, and satty's early-exit rules. |

## How the editor works

- **One state object.** `Editor` sits in an `Rc<RefCell<…>>`. Input
  handlers change it, then call `refresh`, which redraws the canvas and
  calls `Toolbar::sync`. While `sync` runs, the bar's own change signals
  are ignored, so nothing loops.
- **Image pixels everywhere.** Annotations are stored in image
  coordinates. The view (zoom and offset) is applied only when drawing on
  screen. Export draws the document at 1:1, so output never depends on
  the zoom.
- **Undo is a list of edits** in `Doc`. Effects keep their rendered
  surface, so undo and redo don't recompute blurs.
- **The starting view** comes from `default-view`: `actual` centers the
  image at 1:1, `fit` scales it down to the window. Either one keeps
  following window resizes until you zoom or pan.

## Settings

Flags win over the config file, which wins over built-in defaults. A
broken config file is reported on stderr and ignored, so the editor still
opens. The settings window writes only the keys of its pages
(`[general]` defaults, `[capture]`, `[capture.keys]`, `[ocr]`), line by
line, so your comments and other keys stay as they are. It checks that
the result still parses before it writes. Capture and OCR keys missing
from the file are read from the older `~/.config/hypr/capture.conf`.

## Pins

All pins live in one GTK application (`io.github.crome1394.Tack.Pins`). A
second `tack pin` finds the running one over D-Bus, hands it the files,
and exits. The service exits when its last pin closes. Pins use GTK's
cairo renderer, which saves about 40 MB over the GPU renderer for still
images. Pin files made by the editor or by capture are deleted when their
pin closes.

## Rules that shape the code

- External programs run with an argument list, never through a shell.
- Saves are atomic.
- Small modules with one job each. See [AGENTS.md](AGENTS.md).
