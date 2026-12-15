# Configuration

Optional settings live in `~/.config/tack/config.toml`; command-line flags win.

## Settings window

Click the gear in the editor's header, run `tack settings [editor|capture|ocr]`,
or open **Tack Settings** from your app launcher. Three pages:

| Page | Sets | Config keys |
|---|---|---|
| Editor | Default color, size, and whether images open at 1:1 or fit. The color, size, and `[colors]` palette also apply to drawing while capturing | `[general]` `default-color`, `default-size`, `default-view` |
| Capture | Save folder, file name, the toast, adjusting the region, and the overlay keys (click a key, then press the new one) | `[capture]`, `[capture.keys]` |
| OCR | Languages (from `tesseract --list-langs`), copying, the toast, and a program for the text | `[ocr]` |

Save checks every page, then writes only those keys, line by line, and
leaves the rest of the file (comments too) as it is. Editor settings also
apply to the open editor right away.

## Config file

```toml
[general]
output-filename = "~/Pictures/Screenshots/tack-%Y-%m-%d_%H-%M-%S.png"
copy-command = "wl-copy"
actions-on-enter = ["save-to-clipboard"]
early-exit = ["copy"]
initial-tool = "arrow"
font-family = "Inter"
default-color = "#ef4444"
default-size = 4
default-view = "actual"

[colors]
palette = ["#ef4444", "#f97316", "#facc15", "#22c55e", "#3b82f6", "#a855f7", "#ffffff", "#000000"]

[capture]
folder = "~/Pictures/Screenshots"        # default: your Pictures folder
file-name = "screenshot-%Y-%m-%d_%H-%M-%S.png"
notify = true                            # the "Screenshot saved" toast
adjust = true                            # false: capture when the drag ends

[capture.keys]
capture = "Return"                       # the command's action
copy = "Ctrl+C"
save = "Ctrl+S"
pin = "Ctrl+P"
edit = "Ctrl+E"
text = "Ctrl+O"                          # OCR: read the text
cancel = "Escape"

[ocr]
lang = "eng"                             # tesseract languages, e.g. "eng+deu"
copy = true
notify = true                            # a toast with the start of the text
command = "~/bin/append-note"            # optional: gets the text on stdin
```

`file-name` takes strftime codes (`%Y`, `%m`, `%d`, `%H`, `%M`, `%S`, …).
With the codes filled in it must be one file name: not empty, `.` or `..`,
and no `/`. `%D` and `%x` write slashes, so use `%m-%d-%y`. A name that
breaks this is refused by the settings window and `tack config set`, and
ignored (the default is used) if written into the file by hand.

`command` is one program name or path with no arguments; put arguments in
a small script. It gets the text on stdin: see
[Doing more with the text](usage.md#doing-more-with-the-text) for how it
runs and example scripts. Languages need their tesseract data:
`tesseract-data-deu` on Arch, `tesseract-ocr-deu` on Ubuntu,
`tesseract-langpack-deu` on Fedora (see [Languages](usage.md#languages)).

Capture keys are a letter, digit, F1–F12, or Return, Enter, Space, Tab,
Backspace, Escape, Delete, Insert, Home, End, after up to three of Ctrl,
Shift, Alt, Super. A key that isn't understood falls back to its default.
Capture and OCR settings missing here are read from `~/.config/hypr/capture.conf`
when it exists (the older Quickshell capture script).

All keys: `output-filename`, `copy-command`, `actions-on-enter`,
`actions-on-escape`, `actions-on-right-click`, `early-exit`,
`save-after-copy`, `auto-copy`, `initial-tool`, `annotation-size-factor`,
`corner-roundness`, `font-family`, `font-style`, `default-fill-shapes`,
`default-hide-toolbars`, `disable-notifications`, `zoom-factor`,
`pin-save-dir`, `default-color`, `default-size`, `default-view`. Actions: `save-to-clipboard`, `save-to-file`,
`save-to-file-as`, `copy-filepath-to-clipboard`, `pin`, `exit`.

## From other programs

`tack config get` prints the capture and OCR settings as JSON (missing
keys show their defaults). Its `format` is 1; it goes up only when a
field changes meaning or goes away, not when one is added. `tack config set` takes `KEY VALUE` pairs,
checks every one, and writes them like the settings window does; if one
is refused it writes nothing and exits with status 2:

```sh
tack config set capture.keys.pin P ocr.lang eng+deu capture.adjust false
```

Keys: `capture.folder`, `capture.file-name`, `capture.notify`,
`capture.adjust`, `capture.keys.{capture,copy,save,pin,edit,text,cancel}`,
`ocr.lang`, `ocr.copy`, `ocr.notify`, `ocr.command`. The Quickshell bar's
Capture tab uses these.

## Hyprland

Float the editor, and give pins no border, shadow, or animation, on every
workspace:

```lua
hl.window_rule({ name = "Tack", match = { class = "^(io\\.github\\.crome1394\\.Tack)$" },
    float = true, center = true })
hl.window_rule({ name = "Tack pins", match = { class = "^(io\\.github\\.crome1394\\.Tack\\.Pins)$" },
    float = true, pin = true, center = true, border_size = 0, rounding = 0,
    no_shadow = true, no_blur = true, no_anim = true, decorate = false })
```

`tack pin --at X,Y` places a pin through `hyprctl`.

The capture overlay is a layer surface (namespace `tack-capture`), so it
needs no window rule.
