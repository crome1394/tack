//! The selection overlay: one fullscreen window per monitor showing the
//! frozen screen. Drag a region, then adjust it (move, resize from an edge
//! or corner, arrows nudge). A key or a toolbar button under the region
//! finishes. The screen is drawn as one GPU texture and the shade, border,
//! and handles as GSK nodes, so dragging stays smooth on big monitors.
//! A row of the editor's tools draws on the region first (`marks.rs`).

use super::grab::Shot;
use super::keys::{self, Key};
use super::marks::{self, Marks};
use super::select::{Grab, Rect, Selection, smallest_at};
use crate::editor::doc::{Rgba, Tool};
use crate::editor::ring::{self, Pick, Ring};
use gtk::subclass::prelude::*;
use gtk::{gdk, glib, graphene, gsk, prelude::*};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

pub const APP_ID: &str = "io.github.crome1394.Tack.Capture";

/// What finished the overlay.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Choice {
    /// The command's own action (Enter, the main button, a double click).
    Default,
    Copy,
    Save,
    Pin,
    Edit,
    /// Read the text (OCR).
    Text,
}

pub struct Keys {
    pub capture: Key,
    pub copy: Key,
    pub save: Key,
    pub pin: Key,
    pub edit: Key,
    pub text: Key,
    pub cancel: Key,
}

impl Keys {
    /// Parses the configured keys. A key that is not understood falls back
    /// to its default, with a warning.
    pub fn from_config(k: &crate::config::CaptureKeys) -> Keys {
        let d = crate::config::CaptureKeys::default();
        let one = |spec: &str, def: &str, what: &str| {
            keys::parse(spec).unwrap_or_else(|| {
                eprintln!("tack: capture key {what} = {spec:?} is not understood; using {def}");
                keys::parse(def).expect("default keys parse")
            })
        };
        Keys {
            capture: one(&k.capture, &d.capture, "capture"),
            copy: one(&k.copy, &d.copy, "copy"),
            save: one(&k.save, &d.save, "save"),
            pin: one(&k.pin, &d.pin, "pin"),
            edit: one(&k.edit, &d.edit, "edit"),
            text: one(&k.text, &d.text, "text"),
            cancel: one(&k.cancel, &d.cancel, "cancel"),
        }
    }
}

pub struct Opts {
    pub keys: Keys,
    /// Keep the region up to adjust; false finishes when the drag ends.
    pub adjust: bool,
    /// A click without a drag picks the window (or monitor) under it.
    pub smart: bool,
    /// The main button's text, e.g. "Save + copy".
    pub main_label: String,
    /// The main button already does this; leave its own button out.
    pub main_is: Option<Choice>,
    /// Offer Text (tesseract is installed).
    pub ocr: bool,
    /// The hint before the first region.
    pub hint: String,
    /// Screen mode where the focused monitor isn't known: the monitor
    /// under the pointer is selected, and a click captures it.
    pub pick_screen: bool,
}

/// A monitor and its place in the desktop, in logical pixels.
pub struct Screen {
    pub monitor: gdk::Monitor,
    pub area: Rect,
}

/// Called once: the choice and the region in global logical pixels, or
/// None when cancelled.
pub type Done = Box<dyn Fn(Option<(Choice, Rect)>)>;

const ACCENT: (f32, f32, f32) = (0.298, 0.608, 1.0);
const SHADE: f32 = 0.45;
const HANDLE_SIZE: f32 = 8.0;
const BAR_GAP: i32 = 8;

/// One monitor's selection and what the canvas draws.
struct View {
    sel: Selection,
    /// Smart mode, before a drag: the window under the pointer.
    hover: Option<Rect>,
    /// Click targets, in this monitor's pixels.
    rects: Vec<Rect>,
    /// The pointer, for the size badge.
    pointer: (f64, f64),
    /// The tool size, shown by the pointer for a moment after a scroll.
    size_badge: Option<f64>,
    /// The middle-click color ring, while it is open on this monitor.
    ring: Option<Ring>,
    /// A left press that picked from the ring: its drag does nothing else.
    ring_click: bool,
}

/// How long the size badge stays after the last scroll.
const BADGE_MS: u64 = 1200;

struct ScreenUi {
    window: gtk::ApplicationWindow,
    canvas: Canvas,
    view: Rc<RefCell<View>>,
    fixed: gtk::Fixed,
    bar: gtk::Box,
    hint: gtk::Label,
    area: Rect,
    /// The tool buttons (None: adjust the region) and color swatches,
    /// marked "on" by sync_tools.
    tools: RefCell<Vec<(Option<Tool>, gtk::Button)>>,
    swatches: RefCell<Vec<gtk::Button>>,
}

struct Shared {
    screens: Vec<ScreenUi>,
    marks: Rc<Marks>,
    opts: Opts,
    done: Done,
    finished: Cell<bool>,
    /// Bumped on every scroll, so only the last one's timer hides the badge.
    badge_turn: Cell<u32>,
}

/// Keeps the overlay's state alive. The input handlers only hold weak
/// references, so drop this only after the app has quit.
pub struct Handle {
    _shared: Rc<Shared>,
}

pub fn open(
    app: &gtk::Application,
    shot: &Shot,
    screens: Vec<Screen>,
    rects: &[Rect],
    opts: Opts,
    marks: Rc<Marks>,
    done: Done,
) -> Option<Handle> {
    install_css(&marks.palette);
    let mut uis = Vec::new();
    for s in screens {
        let texture = match screen_texture(shot, s.area) {
            Ok(t) => t,
            Err(e) => {
                eprintln!("tack: {e}");
                continue;
            }
        };
        let local: Vec<Rect> = rects.iter().map(|r| r.offset(s.area.x, s.area.y)).collect();
        let view = Rc::new(RefCell::new(View {
            sel: Selection::new(s.area.w, s.area.h),
            hover: None,
            rects: local,
            pointer: (0.0, 0.0),
            size_badge: None,
            ring: None,
            ring_click: false,
        }));
        let canvas = Canvas::new(texture, view.clone(), shot.scale, marks.clone(), s.area);
        let overlay = gtk::Overlay::new();
        overlay.set_child(Some(&canvas));
        // A cross from the start (see set_cursor).
        overlay.set_cursor_from_name(Some("crosshair"));

        let hint = gtk::Label::new(Some(&format!(
            "{}  ·  {} to cancel",
            opts.hint, opts.keys.cancel.text
        )));
        hint.add_css_class("tack-capture-hint");
        hint.set_halign(gtk::Align::Center);
        hint.set_valign(gtk::Align::Start);
        hint.set_margin_top((s.area.h * 0.08) as i32);
        hint.set_can_target(false);
        overlay.add_overlay(&hint);

        let fixed = gtk::Fixed::new();
        let bar = gtk::Box::new(gtk::Orientation::Vertical, 4);
        bar.add_css_class("tack-capture-bar");
        bar.set_visible(false);
        fixed.put(&bar, 0.0, 0.0);
        overlay.add_overlay(&fixed);

        let window = gtk::ApplicationWindow::builder()
            .application(app)
            .title("Tack capture")
            .decorated(false)
            .child(&overlay)
            .build();
        window.add_css_class("tack-capture");
        place(&window, &s.monitor);
        uis.push(ScreenUi {
            window,
            canvas,
            view,
            fixed,
            bar,
            hint,
            area: s.area,
            tools: RefCell::new(Vec::new()),
            swatches: RefCell::new(Vec::new()),
        });
    }
    if uis.is_empty() {
        done(None);
        return None;
    }
    let shared = Rc::new(Shared {
        screens: uis,
        marks,
        opts,
        done,
        finished: Cell::new(false),
        badge_turn: Cell::new(0),
    });
    for i in 0..shared.screens.len() {
        build_tools(&shared, i);
        build_bar(&shared, i);
        wire_input(&shared, i);
        let window = &shared.screens[i].window;
        window.connect_realize(move |w| {
            let renderer = w
                .renderer()
                .map(|r| r.type_().name().to_string())
                .unwrap_or_default();
            super::grab::debug(&format!("overlay {i} realized, renderer {renderer}"));
        });
        window.connect_map(move |_| super::grab::debug(&format!("overlay {i} mapped")));
        super::grab::debug(&format!("overlay {i} built, presenting"));
        window.present();
    }
    sync_tools(&shared);
    super::grab::debug("overlay presented");
    Some(Handle { _shared: shared })
}

/// Covers the monitor: a layer above every window, with the keyboard,
/// where the compositor offers layer shell; else a fullscreen window.
#[cfg(feature = "layer-shell")]
fn place(window: &gtk::ApplicationWindow, monitor: &gdk::Monitor) {
    use gtk4_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};
    // is_supported() asserts on a display that isn't Wayland (X11).
    let wayland = monitor.display().type_().name() == "GdkWaylandDisplay";
    if !wayland || !gtk4_layer_shell::is_supported() {
        super::grab::debug("overlay: fullscreen window (no layer shell)");
        window.fullscreen_on_monitor(monitor);
        return;
    }
    super::grab::debug("overlay: layer shell");
    window.init_layer_shell();
    window.set_namespace(Some("tack-capture"));
    window.set_layer(Layer::Overlay);
    window.set_monitor(Some(monitor));
    for edge in [Edge::Left, Edge::Right, Edge::Top, Edge::Bottom] {
        window.set_anchor(edge, true);
    }
    window.set_exclusive_zone(-1);
    window.set_keyboard_mode(KeyboardMode::Exclusive);
}

#[cfg(not(feature = "layer-shell"))]
fn place(window: &gtk::ApplicationWindow, monitor: &gdk::Monitor) {
    super::grab::debug("overlay: fullscreen window (built without layer shell)");
    window.fullscreen_on_monitor(monitor);
}

/// The monitor's part of the shot as a texture, uploaded once.
fn screen_texture(shot: &Shot, area: Rect) -> Result<gdk::Texture, String> {
    let mut surface = shot.crop(area)?;
    surface.flush();
    let (w, h, stride) = (surface.width(), surface.height(), surface.stride() as usize);
    let data = surface.data().map_err(|e| e.to_string())?.to_vec();
    let format = if cfg!(target_endian = "little") {
        gdk::MemoryFormat::B8g8r8a8Premultiplied
    } else {
        gdk::MemoryFormat::A8r8g8b8Premultiplied
    };
    Ok(gdk::MemoryTexture::new(w, h, format, &glib::Bytes::from_owned(data), stride).upcast())
}

fn build_bar(shared: &Rc<Shared>, i: usize) {
    let ui = &shared.screens[i];
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 4);
    ui.bar.append(&row);
    let k = &shared.opts.keys;
    let mut items = vec![(Choice::Default, shared.opts.main_label.as_str(), &k.capture)];
    for (choice, label, key) in [
        (Choice::Copy, "Copy", &k.copy),
        (Choice::Save, "Save", &k.save),
        (Choice::Pin, "Pin", &k.pin),
        (Choice::Edit, "Edit", &k.edit),
        (Choice::Text, "OCR", &k.text),
    ] {
        let offered = choice != Choice::Text || shared.opts.ocr;
        if offered && shared.opts.main_is != Some(choice) {
            items.push((choice, label, key));
        }
    }
    for (choice, label, key) in items {
        let button = bar_button();
        button.set_label(label);
        let ocr = choice == Choice::Text
            || (choice == Choice::Default && shared.opts.main_is == Some(Choice::Text));
        let what = if ocr {
            "OCR: read the text and copy it"
        } else {
            label
        };
        button.set_tooltip_text(Some(&format!("{what} ({})", key.text)));
        if choice == Choice::Default {
            button.add_css_class("main");
        }
        on_press(&button, shared, move |shared| finish(shared, Some(choice)));
        row.append(&button);
    }
}

/// A toolbar button that never takes the keyboard.
fn bar_button() -> gtk::Button {
    let button = gtk::Button::new();
    button.set_can_focus(false);
    button.set_focus_on_click(false);
    button.set_cursor_from_name(Some("pointer"));
    button
}

/// Runs `act` when the button is pressed, not when it is released: a
/// click whose release lands a pixel off the button (a theme that shifts
/// a pressed button, a shaky hand) would otherwise do nothing.
fn on_press(button: &gtk::Button, shared: &Rc<Shared>, act: impl Fn(&Rc<Shared>) + 'static) {
    let press = gtk::GestureClick::new();
    press.set_button(gdk::BUTTON_PRIMARY);
    press.set_propagation_phase(gtk::PropagationPhase::Capture);
    let weak = Rc::downgrade(shared);
    press.connect_pressed(move |g, _, _, _| {
        g.set_state(gtk::EventSequenceState::Claimed);
        if let Some(shared) = weak.upgrade() {
            act(&shared);
        }
    });
    button.add_controller(press);
}

/// Icons are Material Design Icons from Symbols Nerd Font, as in the
/// editor's toolbar.
const ADJUST_ICON: &str = "\u{f0e47}";
const UNDO_ICON: &str = "\u{f054c}";

/// The row above the actions: adjust the region, the drawing tools,
/// undo, and the palette.
fn build_tools(shared: &Rc<Shared>, i: usize) {
    let ui = &shared.screens[i];
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 2);
    ui.bar.append(&row);
    let icon = |glyph: &str, tip: &str| {
        let b = bar_button();
        b.set_label(glyph);
        b.add_css_class("icon");
        b.set_tooltip_text(Some(tip));
        b
    };

    let mut tools = Vec::new();
    let adjust = icon(ADJUST_ICON, "Move and resize the region");
    on_press(&adjust, shared, |shared| pick_tool(shared, None));
    row.append(&adjust);
    tools.push((None, adjust));
    for tool in marks::TOOLS {
        let (glyph, name, _) = tool.info();
        let b = icon(
            glyph,
            &format!("{name}: draw in the region. Scroll for size"),
        );
        on_press(&b, shared, move |shared| {
            // The tool in use again goes back to adjusting.
            let again = shared.marks.tool.get() == Some(tool);
            pick_tool(shared, (!again).then_some(tool));
        });
        row.append(&b);
        tools.push((Some(tool), b));
    }
    *ui.tools.borrow_mut() = tools;

    let undo = icon(UNDO_ICON, "Undo (Ctrl+Z)");
    undo.set_margin_start(6);
    on_press(&undo, shared, |shared| {
        shared.marks.editor.borrow_mut().undo();
        redraw(shared);
    });
    row.append(&undo);

    let mut swatches = Vec::new();
    for (n, color) in shared.marks.palette.iter().copied().enumerate() {
        let dot = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        dot.add_css_class("dot");
        dot.add_css_class(&format!("c{n}"));
        let b = bar_button();
        b.set_child(Some(&dot));
        b.add_css_class("swatch");
        if n == 0 {
            b.set_margin_start(6);
        }
        on_press(&b, shared, move |shared| pick_color(shared, color));
        row.append(&b);
        swatches.push(b);
    }
    *ui.swatches.borrow_mut() = swatches;
}

/// The color for what is drawn next, from a swatch or the ring.
fn pick_color(shared: &Shared, color: Rgba) {
    shared.marks.editor.borrow_mut().set_color(color);
    sync_tools(shared);
    redraw(shared);
}

fn pick_tool(shared: &Rc<Shared>, tool: Option<Tool>) {
    {
        let mut e = shared.marks.editor.borrow_mut();
        e.finish_text();
        if let Some(t) = tool {
            e.set_tool(t);
        }
    }
    shared.marks.tool.set(tool);
    sync_tools(shared);
    redraw(shared);
}

/// Marks the tool in use and the current color on every monitor's bar.
fn sync_tools(shared: &Shared) {
    let tool = shared.marks.tool.get();
    let color = shared.marks.editor.borrow().color;
    let set = |b: &gtk::Button, on: bool| {
        if on {
            b.add_css_class("on");
        } else {
            b.remove_css_class("on");
        }
    };
    for ui in &shared.screens {
        for (t, b) in ui.tools.borrow().iter() {
            set(b, *t == tool);
        }
        for (b, c) in ui.swatches.borrow().iter().zip(&shared.marks.palette) {
            set(b, *c == color);
        }
    }
}

fn redraw(shared: &Shared) {
    for ui in &shared.screens {
        ui.canvas.queue_draw();
    }
}

/// Shows the size badge on monitor `i`, and hides it BADGE_MS after the
/// last scroll.
fn show_size(shared: &Rc<Shared>, i: usize, size: f64) {
    for (j, ui) in shared.screens.iter().enumerate() {
        ui.view.borrow_mut().size_badge = (j == i).then_some(size);
    }
    let turn = shared.badge_turn.get().wrapping_add(1);
    shared.badge_turn.set(turn);
    let weak = Rc::downgrade(shared);
    glib::timeout_add_local_once(std::time::Duration::from_millis(BADGE_MS), move || {
        let Some(shared) = weak.upgrade() else { return };
        if shared.badge_turn.get() != turn {
            return;
        }
        for ui in &shared.screens {
            ui.view.borrow_mut().size_badge = None;
        }
        redraw(&shared);
    });
}

/// With a tool in use, a press inside the region draws.
fn draws_at(shared: &Shared, ui: &ScreenUi, x: f64, y: f64) -> bool {
    shared.marks.tool.get().is_some() && ui.view.borrow().sel.rect.is_some_and(|r| r.contains(x, y))
}

/// Places the toolbar below the region (else above, else inside) and shows
/// the hint until the first region.
fn relayout(ui: &ScreenUi) {
    let view = ui.view.borrow();
    ui.hint.set_visible(view.sel.rect.is_none());
    match view.sel.rect.filter(|_| !view.sel.dragging) {
        Some(r) => {
            // GTK measures a hidden widget as 0 wide, which put the first
            // toolbar at the region's right edge, off a right-hand region.
            ui.bar.set_visible(true);
            let (_, bw, _, _) = ui.bar.measure(gtk::Orientation::Horizontal, -1);
            let (_, bh, _, _) = ui.bar.measure(gtk::Orientation::Vertical, bw);
            let (sw, sh) = (ui.area.w as i32, ui.area.h as i32);
            let x = ((r.right() as i32) - bw).clamp(4, (sw - bw - 4).max(4));
            let below = r.bottom() as i32 + BAR_GAP;
            let above = r.y as i32 - bh - BAR_GAP;
            let y = if below + bh <= sh - 4 {
                below
            } else if above >= 4 {
                above
            } else {
                r.bottom() as i32 - bh - BAR_GAP
            };
            ui.fixed.move_(&ui.bar, x as f64, y as f64);
        }
        None => ui.bar.set_visible(false),
    }
    ui.canvas.queue_draw();
}

fn bar_contains(ui: &ScreenUi, x: f64, y: f64) -> bool {
    ui.bar.is_visible()
        && ui
            .bar
            .compute_bounds(&ui.fixed)
            .is_some_and(|b| b.contains_point(&graphene::Point::new(x as f32, y as f32)))
}

/// Sets the pointer over the monitor. It goes on the gtk::Overlay, not the
/// canvas: the toolbar's full-screen Fixed lies on top of the canvas, so
/// the pointer is always over the Fixed, which takes its cursor from the
/// Overlay. A cursor on the canvas never showed.
fn set_cursor(ui: &ScreenUi, name: &str) {
    if let Some(overlay) = ui.canvas.parent() {
        overlay.set_cursor_from_name(Some(name));
    }
}

fn cursor_for(grab: Grab) -> &'static str {
    match grab {
        Grab::New => "crosshair",
        Grab::Move => "all-scroll",
        Grab::Resize {
            left,
            right,
            top,
            bottom,
        } => match (left || right, top || bottom) {
            (true, true) if (left && top) || (right && bottom) => "nwse-resize",
            (true, true) => "nesw-resize",
            (true, false) => "ew-resize",
            _ => "ns-resize",
        },
    }
}

/// The screen that holds a region, if any.
fn active(shared: &Shared) -> Option<&ScreenUi> {
    shared
        .screens
        .iter()
        .find(|ui| ui.view.borrow().sel.rect.is_some())
}

/// Screen mode without a known focused monitor: selects the whole of
/// monitor `i`, the one under the pointer, and clears the others.
fn pick_screen(shared: &Shared, i: usize) {
    if !shared.opts.pick_screen || shared.finished.get() {
        return;
    }
    let ui = &shared.screens[i];
    if ui.view.borrow().sel.rect.is_some() {
        return;
    }
    for (j, other) in shared.screens.iter().enumerate() {
        if j != i && other.view.borrow().sel.rect.is_some() {
            other.view.borrow_mut().sel.clear();
            relayout(other);
        }
    }
    ui.view
        .borrow_mut()
        .sel
        .set(Rect::new(0.0, 0.0, ui.area.w, ui.area.h));
    relayout(ui);
    // relayout hides the hint once there is a region; here it says what
    // a click does.
    ui.hint.set_visible(true);
}

fn finish(shared: &Shared, choice: Option<Choice>) {
    if shared.finished.get() {
        return;
    }
    let answer = match choice {
        None => None,
        Some(c) => {
            let Some(ui) = active(shared) else {
                return; // Nothing selected yet: a capture key does nothing.
            };
            let r = ui
                .view
                .borrow()
                .sel
                .rect
                .expect("active screen has a region");
            Some((c, Rect::new(r.x + ui.area.x, r.y + ui.area.y, r.w, r.h)))
        }
    };
    shared.finished.set(true);
    for ui in &shared.screens {
        ui.window.set_visible(false);
    }
    (shared.done)(answer);
    for ui in &shared.screens {
        ui.window.close();
    }
}

fn wire_input(shared: &Rc<Shared>, i: usize) {
    let ui = &shared.screens[i];
    let target = ui.canvas.parent().expect("canvas is in the overlay");

    let drag = gtk::GestureDrag::new();
    drag.set_button(gdk::BUTTON_PRIMARY);
    {
        let weak = Rc::downgrade(shared);
        drag.connect_drag_begin(move |g, x, y| {
            let Some(shared) = weak.upgrade() else { return };
            let ui = &shared.screens[i];
            let ring = ui.view.borrow_mut().ring.take();
            ui.view.borrow_mut().ring_click = ring.is_some();
            if let Some(ring) = ring {
                if let Some(Pick::Color(c)) = ring.node_at(x, y).and_then(|n| ring.pick(n)) {
                    pick_color(&shared, c);
                }
                ui.canvas.queue_draw();
                return;
            }
            if bar_contains(ui, x, y) {
                g.set_state(gtk::EventSequenceState::Denied);
                return;
            }
            let draw = draws_at(&shared, ui, x, y);
            shared.marks.drawing.set(draw);
            if draw {
                shared.marks.aim(ui.area);
                shared.marks.editor.borrow_mut().press(x, y);
                ui.canvas.queue_draw();
                return;
            }
            if shared.opts.pick_screen {
                // A press on the monitor captures it.
                pick_screen(&shared, i);
                g.set_state(gtk::EventSequenceState::Denied);
                finish(&shared, Some(Choice::Default));
                return;
            }
            shared.marks.editor.borrow_mut().finish_text();
            // One region at a time, on the monitor you press on.
            for (j, other) in shared.screens.iter().enumerate() {
                if j != i && other.view.borrow().sel.rect.is_some() {
                    other.view.borrow_mut().sel.clear();
                    relayout(other);
                }
            }
            {
                let mut v = ui.view.borrow_mut();
                v.sel.press(x, y);
                v.hover = None;
            }
            relayout(ui);
        });
    }
    {
        let weak = Rc::downgrade(shared);
        drag.connect_drag_update(move |g, dx, dy| {
            let Some(shared) = weak.upgrade() else { return };
            let ui = &shared.screens[i];
            let Some((x, y)) = g.start_point() else {
                return;
            };
            if ui.view.borrow().ring_click {
                return;
            }
            if shared.marks.drawing.get() {
                let square = g
                    .current_event_state()
                    .contains(gdk::ModifierType::SHIFT_MASK);
                shared
                    .marks
                    .editor
                    .borrow_mut()
                    .motion(x + dx, y + dy, square);
                ui.canvas.queue_draw();
                return;
            }
            ui.view.borrow_mut().sel.drag(x + dx, y + dy);
            relayout(ui);
        });
    }
    {
        let weak = Rc::downgrade(shared);
        drag.connect_drag_end(move |g, dx, dy| {
            let Some(shared) = weak.upgrade() else { return };
            let ui = &shared.screens[i];
            if std::mem::take(&mut ui.view.borrow_mut().ring_click) {
                return;
            }
            if shared.marks.drawing.replace(false) {
                if let Some((x, y)) = g.start_point() {
                    let square = g
                        .current_event_state()
                        .contains(gdk::ModifierType::SHIFT_MASK);
                    shared
                        .marks
                        .editor
                        .borrow_mut()
                        .release(x + dx, y + dy, square);
                }
                ui.canvas.queue_draw();
                return;
            }
            let picked = {
                let mut v = ui.view.borrow_mut();
                let grabbed = v.sel.grabbed();
                let dragged = v.sel.dragging;
                let click = v.sel.release();
                let mut snapped = false;
                if click
                    && grabbed == Some(Grab::New)
                    && shared.opts.smart
                    && let Some((x, y)) = g.start_point()
                {
                    let rects = v.rects.clone();
                    snapped = v.sel.snap(x, y, &rects);
                }
                (dragged || snapped) && v.sel.rect.is_some()
            };
            relayout(ui);
            if picked && !shared.opts.adjust {
                finish(&shared, Some(Choice::Default));
            }
        });
    }
    target.add_controller(drag);

    let click = gtk::GestureClick::new();
    click.set_button(0);
    {
        let weak = Rc::downgrade(shared);
        click.connect_pressed(move |g, n, x, y| {
            let Some(shared) = weak.upgrade() else { return };
            let ui = &shared.screens[i];
            if g.current_button() == gdk::BUTTON_SECONDARY {
                finish(&shared, None);
            } else if g.current_button() == gdk::BUTTON_PRIMARY
                && n == 2
                && shared.marks.tool.get().is_none()
                && ui.view.borrow().sel.hit(x, y) == Grab::Move
            {
                finish(&shared, Some(Choice::Default));
            }
        });
    }
    target.add_controller(click);

    let motion = gtk::EventControllerMotion::new();
    {
        let weak = Rc::downgrade(shared);
        motion.connect_enter(move |_, _, _| {
            if let Some(shared) = weak.upgrade() {
                pick_screen(&shared, i);
            }
        });
    }
    {
        let weak = Rc::downgrade(shared);
        motion.connect_motion(move |_, x, y| {
            let Some(shared) = weak.upgrade() else { return };
            pick_screen(&shared, i);
            let ui = &shared.screens[i];
            {
                let mut v = ui.view.borrow_mut();
                v.pointer = (x, y);
                let hover = v
                    .ring
                    .as_mut()
                    .is_some_and(|r| r.sticky && r.set_hover(x, y));
                if v.size_badge.is_some() || hover {
                    drop(v);
                    ui.canvas.queue_draw();
                }
            }
            if shared.marks.drawing.get() || draws_at(&shared, ui, x, y) {
                let text = shared.marks.tool.get() == Some(Tool::Text);
                set_cursor(ui, if text { "text" } else { "crosshair" });
                return;
            }
            let mut v = ui.view.borrow_mut();
            let grab = v.sel.grabbed().unwrap_or_else(|| v.sel.hit(x, y));
            set_cursor(ui, cursor_for(grab));
            if shared.opts.smart && v.sel.rect.is_none() && v.sel.grabbed().is_none() {
                let hover = smallest_at(x, y, &v.rects);
                if hover != v.hover {
                    v.hover = hover;
                    drop(v);
                    ui.canvas.queue_draw();
                }
            }
        });
    }
    target.add_controller(motion);

    // Middle button: the color ring, as in the editor. Release over a
    // color to pick it; release without moving to leave it open for a click.
    let middle = gtk::GestureDrag::new();
    middle.set_button(gdk::BUTTON_MIDDLE);
    {
        let weak = Rc::downgrade(shared);
        middle.connect_drag_begin(move |_, x, y| {
            let Some(shared) = weak.upgrade() else { return };
            let ui = &shared.screens[i];
            let (w, h) = (ui.canvas.width() as f64, ui.canvas.height() as f64);
            ui.view.borrow_mut().ring = Some(Ring::colors_only(x, y, &shared.marks.palette, w, h));
            ui.canvas.queue_draw();
        });
    }
    {
        let weak = Rc::downgrade(shared);
        middle.connect_drag_update(move |g, dx, dy| {
            let Some(shared) = weak.upgrade() else { return };
            let ui = &shared.screens[i];
            let Some((x, y)) = g.start_point() else {
                return;
            };
            let changed = ui
                .view
                .borrow_mut()
                .ring
                .as_mut()
                .is_some_and(|r| r.set_hover(x + dx, y + dy));
            if changed {
                ui.canvas.queue_draw();
            }
        });
    }
    {
        let weak = Rc::downgrade(shared);
        middle.connect_drag_end(move |g, dx, dy| {
            let Some(shared) = weak.upgrade() else { return };
            let ui = &shared.screens[i];
            let Some((x, y)) = g.start_point() else {
                return;
            };
            let pick = {
                let mut v = ui.view.borrow_mut();
                let Some(ring) = v.ring.as_mut() else { return };
                let over = ring.node_at(x + dx, y + dy).and_then(|n| ring.pick(n));
                if over.is_some() || dx.hypot(dy) >= ring::STICKY_SLOP {
                    v.ring = None;
                } else {
                    ring.sticky = true;
                }
                over
            };
            if let Some(Pick::Color(c)) = pick {
                pick_color(&shared, c);
            }
            ui.canvas.queue_draw();
        });
    }
    target.add_controller(middle);

    // Scroll: the size of what the tool draws.
    let scroll = gtk::EventControllerScroll::new(gtk::EventControllerScrollFlags::VERTICAL);
    {
        let weak = Rc::downgrade(shared);
        scroll.connect_scroll(move |_, _, dy| {
            let Some(shared) = weak.upgrade() else {
                return glib::Propagation::Proceed;
            };
            if dy == 0.0 || shared.marks.tool.get().is_none() {
                return glib::Propagation::Proceed;
            }
            let mut e = shared.marks.editor.borrow_mut();
            let size = e.size - dy.signum();
            e.set_size(size);
            let size = e.size;
            drop(e);
            show_size(&shared, i, size);
            redraw(&shared);
            glib::Propagation::Stop
        });
    }
    target.add_controller(scroll);

    let keys_ctl = gtk::EventControllerKey::new();
    keys_ctl.set_propagation_phase(gtk::PropagationPhase::Capture);
    {
        let weak = Rc::downgrade(shared);
        keys_ctl.connect_key_pressed(move |_, keyval, _, state| {
            let Some(shared) = weak.upgrade() else {
                return glib::Propagation::Proceed;
            };
            on_key(&shared, keyval, state);
            glib::Propagation::Stop
        });
    }
    ui.window.add_controller(keys_ctl);
}

fn on_key(shared: &Rc<Shared>, keyval: gdk::Key, state: gdk::ModifierType) {
    // Escape closes an open color ring before anything else.
    if keyval == gdk::Key::Escape {
        let mut closed = false;
        for ui in &shared.screens {
            closed |= ui.view.borrow_mut().ring.take().is_some();
        }
        if closed {
            redraw(shared);
            return;
        }
    }
    if marks_key(shared, keyval, state) {
        redraw(shared);
        return;
    }
    let k = &shared.opts.keys;
    if keys::matches(&k.cancel, keyval, state) {
        finish(shared, None);
        return;
    }
    for (key, choice) in [
        (&k.capture, Choice::Default),
        (&k.copy, Choice::Copy),
        (&k.save, Choice::Save),
        (&k.pin, Choice::Pin),
        (&k.edit, Choice::Edit),
        (&k.text, Choice::Text),
    ] {
        let offered = choice != Choice::Text || shared.opts.ocr;
        if offered && keys::matches(key, keyval, state) {
            finish(shared, Some(choice));
            return;
        }
    }
    let (dx, dy) = match keyval {
        gdk::Key::Left | gdk::Key::KP_Left => (-1.0, 0.0),
        gdk::Key::Right | gdk::Key::KP_Right => (1.0, 0.0),
        gdk::Key::Up | gdk::Key::KP_Up => (0.0, -1.0),
        gdk::Key::Down | gdk::Key::KP_Down => (0.0, 1.0),
        _ => return,
    };
    let step = if state.contains(gdk::ModifierType::CONTROL_MASK) {
        10.0
    } else {
        1.0
    };
    let grow = state.contains(gdk::ModifierType::SHIFT_MASK);
    if let Some(ui) = active(shared) {
        ui.view.borrow_mut().sel.nudge(dx * step, dy * step, grow);
        relayout(ui);
    }
}

/// Keys for the marks: typing text takes every key but Ctrl ones, as in
/// the editor; Ctrl+Z undoes and Ctrl+Shift+Z or Ctrl+Y redoes. True when
/// the key was used.
fn marks_key(shared: &Shared, keyval: gdk::Key, state: gdk::ModifierType) -> bool {
    let ctrl = state.contains(gdk::ModifierType::CONTROL_MASK);
    let shift = state.contains(gdk::ModifierType::SHIFT_MASK);
    let mut e = shared.marks.editor.borrow_mut();
    if e.editing_text() && !ctrl {
        match keyval {
            gdk::Key::Escape => e.cancel_text(),
            gdk::Key::Return | gdk::Key::KP_Enter if shift => e.type_text("\n"),
            gdk::Key::Return | gdk::Key::KP_Enter => e.finish_text(),
            gdk::Key::BackSpace => e.backspace(),
            _ => match keyval.to_unicode().filter(|c| !c.is_control()) {
                Some(c) => e.type_text(&c.to_string()),
                None => return false,
            },
        }
        return true;
    }
    if !ctrl {
        return false;
    }
    match keyval.to_lower() {
        gdk::Key::z if shift => e.redo(),
        gdk::Key::z => e.undo(),
        gdk::Key::y => e.redo(),
        _ => return false,
    };
    true
}

fn install_css(palette: &[crate::editor::doc::Rgba]) {
    let mut text = String::from(
        "window.tack-capture { background: black; }
         .tack-capture-hint, .tack-capture-bar {
             background: rgba(32, 34, 40, 0.92); color: #f0f0f0; border-radius: 8px; }
         .tack-capture-hint { padding: 7px 14px; }
         .tack-capture-bar { padding: 4px; }
         .tack-capture-bar button, .tack-capture-bar button:active,
         .tack-capture-bar button:checked, .tack-capture-bar button:focus {
             background: none; border: none; box-shadow: none; color: #f0f0f0;
             outline: none; transition: none; transform: none; margin: 0;
             padding: 3px 10px; border-radius: 6px; min-height: 0; min-width: 0; }
         .tack-capture-bar button:hover, .tack-capture-bar button:active { background: #4c9bff; }
         .tack-capture-bar button.main { background: alpha(white, 0.18); font-weight: bold; }
         .tack-capture-bar button.main:hover { background: #4c9bff; }
         .tack-capture-bar button.icon {
             font-family: \"Symbols Nerd Font\"; font-size: 17px; padding: 3px 7px; }
         .tack-capture-bar button.on { background: alpha(#4c9bff, 0.55); }
         .tack-capture-bar button.swatch { padding: 3px 4px; }
         .tack-capture-bar .dot {
             min-width: 14px; min-height: 14px; border-radius: 9px;
             border: 2px solid alpha(white, 0.25); }
         .tack-capture-bar button.on .dot { border-color: white; }
         .tack-capture-bar button.swatch.on { background: none; }",
    );
    text.push_str(&swatch_css(palette));
    let css = gtk::CssProvider::new();
    css.load_from_string(&text);
    if let Some(display) = gdk::Display::default() {
        gtk::style_context_add_provider_for_display(
            &display,
            &css,
            // Above the user's gtk.css (COSMIC writes one), which would
            // otherwise restyle and resize the toolbar. Only our classes.
            gtk::STYLE_PROVIDER_PRIORITY_USER + 1,
        );
    }
}

/// One class per palette color, from parsed colors (never the raw config
/// text, so a palette entry can't inject CSS).
fn swatch_css(palette: &[crate::editor::doc::Rgba]) -> String {
    let byte = |v: f64| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    palette
        .iter()
        .enumerate()
        .map(|(n, c)| {
            format!(
                "\n.tack-capture-bar .c{n} {{ background: rgba({}, {}, {}, {:.3}); }}",
                byte(c.r),
                byte(c.g),
                byte(c.b),
                c.a.clamp(0.0, 1.0)
            )
        })
        .collect()
}

// ── The canvas widget ────────────────────────────────────────────────────

mod imp {
    use super::*;

    #[derive(Default)]
    pub struct Canvas {
        pub(super) texture: RefCell<Option<gdk::Texture>>,
        pub(super) drawn: Cell<bool>,
        pub(super) view: RefCell<Option<Rc<RefCell<View>>>>,
        pub(super) scale: Cell<f64>,
        pub(super) marks: RefCell<Option<Rc<Marks>>>,
        pub(super) area: Cell<Rect>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Canvas {
        const NAME: &'static str = "TackCaptureCanvas";
        type Type = super::Canvas;
        type ParentType = gtk::Widget;
    }

    impl ObjectImpl for Canvas {}

    impl WidgetImpl for Canvas {
        fn snapshot(&self, snapshot: &gtk::Snapshot) {
            if !self.drawn.replace(true) {
                super::super::grab::debug("first frame drawn");
            }
            let widget = self.obj();
            let (w, h) = (widget.width() as f32, widget.height() as f32);
            if let Some(t) = self.texture.borrow().as_ref() {
                snapshot.append_texture(t, &graphene::Rect::new(0.0, 0.0, w, h));
            }
            let Some(view) = self.view.borrow().clone() else {
                return;
            };
            let v = view.borrow();
            let marks = self.marks.borrow();
            let marks = marks.as_deref().map(|m| (m, self.area.get()));
            draw_overlay(&widget, snapshot, &v, w, h, self.scale.get(), marks);
            if let (Some(ring), Some((m, _))) = (&v.ring, marks) {
                let cr = snapshot.append_cairo(&graphene::Rect::new(0.0, 0.0, w, h));
                ring.draw(&cr, m.editor.borrow().color);
            }
        }

        fn size_allocate(&self, width: i32, height: i32, baseline: i32) {
            self.parent_size_allocate(width, height, baseline);
            if let Some(view) = self.view.borrow().as_ref() {
                view.borrow_mut()
                    .sel
                    .resize_bounds(width as f64, height as f64);
            }
        }
    }
}

glib::wrapper! {
    pub struct Canvas(ObjectSubclass<imp::Canvas>)
        @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl Canvas {
    fn new(
        texture: gdk::Texture,
        view: Rc<RefCell<View>>,
        scale: f64,
        marks: Rc<Marks>,
        area: Rect,
    ) -> Canvas {
        let c: Canvas = glib::Object::new();
        c.set_hexpand(true);
        c.set_vexpand(true);
        c.imp().texture.replace(Some(texture));
        c.imp().view.replace(Some(view));
        c.imp().scale.set(scale);
        c.imp().marks.replace(Some(marks));
        c.imp().area.set(area);
        c
    }
}

fn rgba(r: f32, g: f32, b: f32, a: f32) -> gdk::RGBA {
    gdk::RGBA::new(r, g, b, a)
}

fn rect(x: f64, y: f64, w: f64, h: f64) -> graphene::Rect {
    graphene::Rect::new(x as f32, y as f32, w as f32, h as f32)
}

fn draw_overlay(
    widget: &Canvas,
    s: &gtk::Snapshot,
    v: &View,
    w: f32,
    h: f32,
    scale: f64,
    marks: Option<(&Marks, Rect)>,
) {
    let shade = rgba(0.0, 0.0, 0.0, SHADE);
    let (ar, ag, ab) = ACCENT;
    let accent = rgba(ar, ag, ab, 1.0);
    let (w64, h64) = (w as f64, h as f64);
    let Some(r) = v.sel.rect else {
        s.append_color(&shade, &graphene::Rect::new(0.0, 0.0, w, h));
        if let Some(hv) = v.hover {
            s.append_color(&rgba(ar, ag, ab, 0.12), &rect(hv.x, hv.y, hv.w, hv.h));
            outline(s, hv, 2.0, &accent);
        }
        return;
    };
    s.append_color(&shade, &rect(0.0, 0.0, w64, r.y));
    s.append_color(&shade, &rect(0.0, r.bottom(), w64, h64 - r.bottom()));
    s.append_color(&shade, &rect(0.0, r.y, r.x, r.h));
    s.append_color(&shade, &rect(r.right(), r.y, w64 - r.right(), r.h));
    // The marks, clipped to the region: what is outside isn't captured.
    if let Some((m, area)) = marks.filter(|(m, _)| m.any()) {
        let bounds = rect(r.x, r.y, r.w, r.h);
        let cr = s.append_cairo(&bounds);
        cr.rectangle(r.x, r.y, r.w, r.h);
        cr.clip();
        m.draw(&cr, area);
    }
    outline(
        s,
        Rect::new(r.x - 1.0, r.y - 1.0, r.w + 2.0, r.h + 2.0),
        1.0,
        &accent,
    );

    if !v.sel.dragging {
        let white = rgba(1.0, 1.0, 1.0, 1.0);
        for (fx, fy) in [
            (0.0, 0.0),
            (0.5, 0.0),
            (1.0, 0.0),
            (1.0, 0.5),
            (1.0, 1.0),
            (0.5, 1.0),
            (0.0, 1.0),
            (0.0, 0.5),
        ] {
            let cx = (r.x + r.w * fx) as f32;
            let cy = (r.y + r.h * fy) as f32;
            let half = HANDLE_SIZE / 2.0;
            s.append_color(
                &white,
                &graphene::Rect::new(
                    cx - half - 1.0,
                    cy - half - 1.0,
                    HANDLE_SIZE + 2.0,
                    HANDLE_SIZE + 2.0,
                ),
            );
            s.append_color(
                &accent,
                &graphene::Rect::new(cx - half, cy - half, HANDLE_SIZE, HANDLE_SIZE),
            );
        }
    }

    // The size in image pixels, above the region (inside when no room):
    // large, bold, white on the accent, so it reads at a glance.
    let text = format!("{} × {}", (r.w * scale).round(), (r.h * scale).round());
    let layout = widget.create_pango_layout(Some(&text));
    let mut font = layout
        .context()
        .font_description()
        .unwrap_or_else(gtk::pango::FontDescription::new);
    let base = if font.size() > 0 {
        font.size()
    } else {
        11 * gtk::pango::SCALE
    };
    font.set_size(base * 4 / 3);
    font.set_weight(gtk::pango::Weight::Bold);
    layout.set_font_description(Some(&font));
    let (lw, lh) = layout.pixel_size();
    let (px, py) = (10.0, 5.0);
    let (bw, bh) = (lw as f32 + 2.0 * px, lh as f32 + 2.0 * py);
    let bx = (r.x as f32).clamp(0.0, (w - bw).max(0.0));
    let by = if r.y as f32 >= bh + 6.0 {
        r.y as f32 - bh - 6.0
    } else {
        r.y as f32 + 6.0
    };
    let bounds = graphene::Rect::new(bx, by, bw, bh);
    s.push_rounded_clip(&gsk::RoundedRect::from_rect(bounds, 6.0));
    // A deeper shade of the accent, for white text that reads.
    s.append_color(&rgba(0.17, 0.45, 0.88, 1.0), &bounds);
    s.pop();
    s.save();
    s.translate(&graphene::Point::new(bx + px, by + py));
    s.append_layout(&layout, &rgba(1.0, 1.0, 1.0, 1.0));
    s.restore();

    if let Some(size) = v.size_badge {
        draw_size_badge(widget, s, v.pointer, size, w, h);
    }
}

/// "Size 7" and a bar filled to it, beside the pointer.
fn draw_size_badge(widget: &Canvas, s: &gtk::Snapshot, at: (f64, f64), size: f64, w: f32, h: f32) {
    use crate::config::{SIZE_MAX, SIZE_MIN};
    let layout = widget.create_pango_layout(Some(&format!("Size {size}")));
    let mut font = layout
        .context()
        .font_description()
        .unwrap_or_else(gtk::pango::FontDescription::new);
    font.set_weight(gtk::pango::Weight::Bold);
    layout.set_font_description(Some(&font));
    let (lw, lh) = layout.pixel_size();
    let (pad, bar_w, bar_h, gap) = (10.0_f32, 120.0_f32, 6.0_f32, 6.0_f32);
    let bw = (lw as f32).max(bar_w) + 2.0 * pad;
    let bh = lh as f32 + gap + bar_h + 2.0 * pad;
    // Below and right of the pointer, kept on the monitor.
    let bx = (at.0 as f32 + 20.0).min(w - bw - 4.0).max(4.0);
    let by = (at.1 as f32 + 20.0).min(h - bh - 4.0).max(4.0);
    let bounds = graphene::Rect::new(bx, by, bw, bh);
    s.push_rounded_clip(&gsk::RoundedRect::from_rect(bounds, 8.0));
    s.append_color(&rgba(0.125, 0.133, 0.157, 0.94), &bounds);
    s.pop();
    s.save();
    s.translate(&graphene::Point::new(bx + pad, by + pad));
    s.append_layout(&layout, &rgba(1.0, 1.0, 1.0, 1.0));
    s.restore();
    let track = graphene::Rect::new(bx + pad, by + pad + lh as f32 + gap, bw - 2.0 * pad, bar_h);
    let fraction = ((size - SIZE_MIN) / (SIZE_MAX - SIZE_MIN)).clamp(0.0, 1.0) as f32;
    let fill = graphene::Rect::new(
        track.x(),
        track.y(),
        (track.width() * fraction).max(bar_h),
        bar_h,
    );
    s.push_rounded_clip(&gsk::RoundedRect::from_rect(track, bar_h / 2.0));
    s.append_color(&rgba(1.0, 1.0, 1.0, 0.18), &track);
    s.pop();
    s.push_rounded_clip(&gsk::RoundedRect::from_rect(fill, bar_h / 2.0));
    let (ar, ag, ab) = ACCENT;
    s.append_color(&rgba(ar, ag, ab, 1.0), &fill);
    s.pop();
}

fn outline(s: &gtk::Snapshot, r: Rect, width: f32, color: &gdk::RGBA) {
    let bounds = rect(r.x, r.y, r.w, r.h);
    s.append_border(
        &gsk::RoundedRect::from_rect(bounds, 0.0),
        &[width; 4],
        &[*color, *color, *color, *color],
    );
}

#[cfg(test)]
#[path = "overlay_shots.rs"]
mod shots;
