# Usage

```sh
tack capture                           # select a region, adjust it, Enter
tack ocr                               # read a region's text and copy it
tack doctor                            # what capture can use on this desktop
tack keys                              # the capture keys, and how to bind them
tack shot.png                          # edit
tack pin shot.png                      # pin to the screen
```

## Capture

`tack capture [MODE] [ACTION]` freezes the screen and dims it. Drag a
region, or in smart mode click a window (Hyprland) or the screen. The
region stays up so you can fix it, or draw on it, before anything is
saved. Then a key or a button under the region finishes.

<p align="center">
  <img src="screenshots/capture-select.png" width="85%" alt="A region selected over a web page: its size above it, the tool row and the capture buttons below it">
</p>

| Mode | |
|---|---|
| `smart` (default) | Drag a region, or click a window or the screen |
| `region` | Drag a region |
| `window` | Same as smart |
| `screen` | A whole monitor: on Hyprland or with one monitor, the focused one at once; otherwise click the one to capture |
| `last` | Open the newest capture in the editor |

| Action (what Enter does) | |
|---|---|
| `both` (default) | Save to the folder, copy, and show the toast |
| `copy` | Copy only |
| `save` | Save, with the toast |
| `edit` | Save, then open it in the editor |
| `pin` | Pin it where it was; no file is kept |
| `ocr` | OCR: read the text and copy it (`text` works too) |

The toast ("Screenshot saved") has **Edit**, **Open**, and **Pin**.

| Overlay | |
|---|---|
| Drag inside / an edge or corner / outside | Move / resize / start again |
| Arrows, Shift+arrows | Move, resize by 1 pixel (Ctrl: 10) |
| Enter, double-click inside | The action |
| Ctrl+C, Ctrl+S, Ctrl+P, Ctrl+E, Ctrl+O | Copy, save, pin, edit, OCR |
| Esc, right-click | Cancel |

Hover over a button to see its key. The keys can be changed in
`[capture.keys]` (see [Configuration](configuration.md)).

### Drawing on the region

The row above the buttons has the editor's tools: arrow, pen, line,
rectangle, ellipse, marker, text, counter (numbered steps), pixelate, and
blur, then undo and your palette colors. Pick a tool and drag inside the
region; drags on its edges and outside still adjust it. Pick the tool
again, or the first button, to go back to adjusting. What you draw is in
the saved, copied, and pinned image; **OCR** reads the screen without it.

<p align="center">
  <img src="screenshots/capture-draw.png" width="85%" alt="The region with a purple box around a headline, an arrow and a label pointing at it, numbered steps 1 and 2, and a blurred author line">
</p>

Scrolling with a tool picked changes its size, and a badge by the pointer
shows the size and a bar for it:

<p align="center">
  <img src="screenshots/capture-size.png" width="50%" alt="A badge reading Size 9 with a bar a fifth full, next to the pointer">
</p>

| While drawing | |
|---|---|
| Scroll | Size (shown by the pointer, with a bar) |
| Middle-click | Color ring: your palette around the pointer; release or click on a color (Esc closes it) |
| Shift+drag | Straight lines, squares, circles |
| Ctrl+Z, Ctrl+Shift+Z or Ctrl+Y | Undo, redo |
| Typing text: Enter, Shift+Enter, Esc | Finish, new line, drop it |

Double-click doesn't finish while a tool is picked, so counters can sit
close together; use Enter or a button.

## OCR

`tack ocr` (the same as `tack capture region ocr`) reads the text in a
region with tesseract, copies it, and shows a toast with its start.
`[ocr]` sets the languages and can hand the text to a program on stdin.
The **OCR** button in `tack capture` does the same; it shows when
tesseract is installed.

### Languages

Tesseract reads English (`eng`) unless you add others. Install the data
for each language, then list them in **Settings → OCR** or with
`tack config set ocr.lang eng+deu` (codes joined with `+`):

| | Package for German (`deu`) | All languages |
|---|---|---|
| Arch | `tesseract-data-deu` | `pacman -Ss tesseract-data` |
| Ubuntu, Pop!_OS, Mint, Debian | `tesseract-ocr-deu` | `apt search tesseract-ocr-` |
| Fedora | `tesseract-langpack-deu` | `dnf search tesseract-langpack` |

`tesseract --list-langs` shows what is installed. More languages make
reading slower, so list only the ones you read.

### Doing more with the text

Tesseract always does the reading. **Program**, under **Then run** in
Settings → OCR (`command` under `[ocr]`), names a program that gets the
text afterwards: to keep a log of it, translate it, or open it in an
editor, for example.

How Tack runs it:

- The text arrives on the program's **standard input**, as UTF-8, with
  spaces and blank lines at the start and end removed. Nothing is passed as
  arguments.
- It runs after the text is copied (when copying is on) and before the
  toast. Tack doesn't wait for it, and the program keeps running after
  Tack exits. Its output is discarded.
- When no text was found, it isn't run.
- The value is one program: a name found on your `PATH`, or a path
  (`~/` works). No spaces or arguments; only letters, digits, and
  `. _ / ~ + -`. Anything else is ignored. To pass arguments, use a small
  script.
- The file must be executable (`chmod +x`). If it can't be found or run,
  a toast says so.

Set it in that field, or:

```sh
tack config set ocr.command ~/.local/bin/ocr-notes
```

Try a script by hand before binding it: `echo hello | ~/.local/bin/ocr-notes`.

Examples (save one, then `chmod +x` it):

```sh
#!/bin/sh
# ~/.local/bin/ocr-notes: add each result to a Markdown notes file.
notes=~/Documents/ocr-notes.md
{ printf '\n## %s\n\n' "$(date '+%Y-%m-%d %H:%M')"; cat; printf '\n'; } >> "$notes"
```

```sh
#!/bin/sh
# ~/.local/bin/ocr-open: open the text in your default text editor.
f=$(mktemp --suffix=.txt)
cat > "$f"
xdg-open "$f"
```

```sh
#!/bin/sh
# ~/.local/bin/ocr-translate: translate into English and show it in a
# notification. Needs translate-shell (the trans command).
notify-send -a OCR "Translation" "$(trans -brief :en)"
```

To send the text only to the program, turn off **Copy the text** (or
`tack config set ocr.copy false`); turn off the toast with `ocr.notify`.

Keybinds for Hyprland:

```lua
hl.bind("Print", hl.dsp.exec_cmd("tack capture smart both"))
hl.bind("SHIFT + Print", hl.dsp.exec_cmd("tack capture region copy"))
hl.bind("SUPER + Print", hl.dsp.exec_cmd("tack capture region edit"))
hl.bind("SUPER + SHIFT + Print", hl.dsp.exec_cmd("tack capture screen copy"))
hl.bind("CTRL + Print", hl.dsp.exec_cmd("tack ocr"))
```

**Coming from satty?** Change the program name and keep your flags:

```sh
tack --filename "$f" --output-filename "$f" \
     --actions-on-enter save-to-clipboard --save-after-copy --copy-command wl-copy
```

## Keys

| Editor | |
|---|---|
| V C P M L A R E T N X B | Select, Crop, Pen, Marker, Line, Arrow, Rectangle, Ellipse, Text, Counter, Pixelate, Blur |
| Middle-click | Color ring |
| Scroll / Ctrl+scroll | Zoom / size |
| Shift while drawing | Snap lines to 45°, make squares and circles |
| [ / ] | Smaller / larger |
| F | Fill shapes |
| Space+drag | Pan |
| Ctrl+plus, Ctrl+minus, Ctrl+0, Ctrl+1 | Zoom in, out, fit, 1:1 |
| Delete, Backspace | Delete the selected mark |
| Tab | Hide or show the tool bar |
| Scroll over the bar | Scroll it sideways, when the window is too narrow to show it all |
| Ctrl+Z, Ctrl+Shift+Z or Ctrl+Y | Undo, redo |
| Ctrl+C, Ctrl+S, Ctrl+Shift+S, Ctrl+P | Copy, save, save as, pin |
| Enter / Esc | Copy / close (both configurable) |
| Gear in the header | Settings: default color, size, and view |

| Pins | |
|---|---|
| Drag | Move |
| Scroll | Fade |
| Double-click, Esc, your close keybind | Close |
| Right-click | Copy, save to Pictures, edit, close, close all |
