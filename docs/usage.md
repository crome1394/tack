# Usage

```sh
tack capture                           # select a region, adjust it, Enter
tack shot.png                          # edit
tack pin shot.png                      # pin to the screen
```

## Capture

`tack capture [MODE] [ACTION]` freezes the screen and dims it. Drag a
region, or in smart mode click a window (Hyprland) or the screen. The
region stays up so you can fix it before anything is saved. Then a key or
a button under the region finishes.

| Mode | |
|---|---|
| `smart` (default) | Drag a region, or click a window or the screen |
| `region` | Drag a region |
| `window` | Same as smart |
| `screen` | The focused monitor, at once |
| `last` | Open the newest capture in the editor |

| Action (what Enter does) | |
|---|---|
| `both` (default) | Save to the folder, copy, and show the toast |
| `copy` | Copy only |
| `save` | Save, with the toast |
| `edit` | Save, then open it in the editor |
| `pin` | Pin it where it was; no file is kept |

The toast ("Screenshot saved") has **Edit**, **Open**, and **Pin**.

| Overlay | |
|---|---|
| Drag inside / an edge or corner / outside | Move / resize / start again |
| Arrows, Shift+arrows | Move, resize by 1 pixel (Ctrl: 10) |
| Enter, double-click inside | The action |
| Ctrl+C, Ctrl+S, Ctrl+P, Ctrl+E | Copy, save, pin, edit |
| Esc, right-click | Cancel |

The keys can be changed in `[capture.keys]` (see
[Configuration](configuration.md)).

Keybinds for Hyprland:

```lua
hl.bind("Print", hl.dsp.exec_cmd("tack capture smart both"))
hl.bind("SHIFT + Print", hl.dsp.exec_cmd("tack capture region copy"))
hl.bind("SUPER + Print", hl.dsp.exec_cmd("tack capture region edit"))
hl.bind("SUPER + SHIFT + Print", hl.dsp.exec_cmd("tack capture screen copy"))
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
| F | Fill shapes |
| Space+drag | Pan |
| Ctrl+Z, Ctrl+Shift+Z | Undo, redo |
| Ctrl+C, Ctrl+S, Ctrl+P | Copy, save, pin |
| Enter / Esc | Copy (configurable) / close |
| Gear in the header | Settings: default color, size, and view |

| Pins | |
|---|---|
| Drag | Move |
| Scroll | Fade |
| Double-click, Esc, your close keybind | Close |
| Right-click | Copy, save, edit, close all |
