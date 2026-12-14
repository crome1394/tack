//! The selection overlay: one fullscreen window per monitor showing the
//! frozen screen. Drag a region, then adjust it (move, resize from an edge
//! or corner, arrows nudge). A key or a toolbar button under the region
//! finishes. The screen is drawn as one GPU texture and the shade, border,
//! and handles as GSK nodes, so dragging stays smooth on big monitors.

use super::grab::Shot;
use super::keys::{self, Key};
use super::select::{Grab, Rect, Selection, smallest_at};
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
}

struct ScreenUi {
    window: gtk::ApplicationWindow,
    canvas: Canvas,
    view: Rc<RefCell<View>>,
    fixed: gtk::Fixed,
    bar: gtk::Box,
    hint: gtk::Label,
    area: Rect,
}

struct Shared {
    screens: Vec<ScreenUi>,
    opts: Opts,
    done: Done,
    finished: Cell<bool>,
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
    done: Done,
) -> Option<Handle> {
    install_css();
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
        }));
        let canvas = Canvas::new(texture, view.clone(), shot.scale);
        let overlay = gtk::Overlay::new();
        overlay.set_child(Some(&canvas));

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
        let bar = gtk::Box::new(gtk::Orientation::Horizontal, 4);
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
        });
    }
    if uis.is_empty() {
        done(None);
        return None;
    }
    let shared = Rc::new(Shared {
        screens: uis,
        opts,
        done,
        finished: Cell::new(false),
    });
    for i in 0..shared.screens.len() {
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
    super::grab::debug("overlay presented");
    Some(Handle { _shared: shared })
}

/// Covers the monitor: a layer above every window, with the keyboard,
/// where the compositor offers layer shell; else a fullscreen window.
#[cfg(feature = "layer-shell")]
fn place(window: &gtk::ApplicationWindow, monitor: &gdk::Monitor) {
    use gtk4_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};
    if !gtk4_layer_shell::is_supported() {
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
    let k = &shared.opts.keys;
    let mut items = vec![(Choice::Default, shared.opts.main_label.as_str(), &k.capture)];
    for (choice, label, key) in [
        (Choice::Copy, "Copy", &k.copy),
        (Choice::Save, "Save", &k.save),
        (Choice::Pin, "Pin", &k.pin),
        (Choice::Edit, "Edit", &k.edit),
        (Choice::Text, "Text", &k.text),
    ] {
        let offered = choice != Choice::Text || shared.opts.ocr;
        if offered && shared.opts.main_is != Some(choice) {
            items.push((choice, label, key));
        }
    }
    for (choice, label, key) in items {
        let col = gtk::Box::new(gtk::Orientation::Vertical, 0);
        col.append(&gtk::Label::new(Some(label)));
        let key_label = gtk::Label::new(Some(&key.text));
        key_label.add_css_class("key");
        col.append(&key_label);
        let button = gtk::Button::new();
        button.set_child(Some(&col));
        button.set_can_focus(false);
        button.set_focus_on_click(false);
        button.set_cursor_from_name(Some("pointer"));
        if choice == Choice::Default {
            button.add_css_class("main");
        }
        // Acts on press, not on release: a click whose release lands a
        // pixel off the button (a theme that shifts a pressed button, a
        // shaky hand) would otherwise do nothing.
        let press = gtk::GestureClick::new();
        press.set_button(gdk::BUTTON_PRIMARY);
        press.set_propagation_phase(gtk::PropagationPhase::Capture);
        let weak = Rc::downgrade(shared);
        press.connect_pressed(move |g, _, _, _| {
            g.set_state(gtk::EventSequenceState::Claimed);
            if let Some(shared) = weak.upgrade() {
                finish(&shared, Some(choice));
            }
        });
        button.add_controller(press);
        ui.bar.append(&button);
    }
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

fn cursor_for(grab: Grab) -> &'static str {
    match grab {
        Grab::New => "crosshair",
        Grab::Move => "move",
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
            if bar_contains(ui, x, y) {
                g.set_state(gtk::EventSequenceState::Denied);
                return;
            }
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
            ui.view.borrow_mut().sel.drag(x + dx, y + dy);
            relayout(ui);
        });
    }
    {
        let weak = Rc::downgrade(shared);
        drag.connect_drag_end(move |g, _, _| {
            let Some(shared) = weak.upgrade() else { return };
            let ui = &shared.screens[i];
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
        motion.connect_motion(move |_, x, y| {
            let Some(shared) = weak.upgrade() else { return };
            let ui = &shared.screens[i];
            let mut v = ui.view.borrow_mut();
            let grab = v.sel.grabbed().unwrap_or_else(|| v.sel.hit(x, y));
            ui.canvas.set_cursor_from_name(Some(cursor_for(grab)));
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

fn install_css() {
    let css = gtk::CssProvider::new();
    css.load_from_string(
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
         .tack-capture-bar .key { font-size: 0.75em; color: #a0a4ad; font-weight: normal; }
         .tack-capture-bar button:hover .key { color: #f0f0f0; }",
    );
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

// ── The canvas widget ────────────────────────────────────────────────────

mod imp {
    use super::*;

    #[derive(Default)]
    pub struct Canvas {
        pub(super) texture: RefCell<Option<gdk::Texture>>,
        pub(super) drawn: Cell<bool>,
        pub(super) view: RefCell<Option<Rc<RefCell<View>>>>,
        pub(super) scale: Cell<f64>,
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
            draw_overlay(&widget, snapshot, &v, w, h, self.scale.get());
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
    fn new(texture: gdk::Texture, view: Rc<RefCell<View>>, scale: f64) -> Canvas {
        let c: Canvas = glib::Object::new();
        c.set_hexpand(true);
        c.set_vexpand(true);
        c.imp().texture.replace(Some(texture));
        c.imp().view.replace(Some(view));
        c.imp().scale.set(scale);
        c
    }
}

fn rgba(r: f32, g: f32, b: f32, a: f32) -> gdk::RGBA {
    gdk::RGBA::new(r, g, b, a)
}

fn rect(x: f64, y: f64, w: f64, h: f64) -> graphene::Rect {
    graphene::Rect::new(x as f32, y as f32, w as f32, h as f32)
}

fn draw_overlay(widget: &Canvas, s: &gtk::Snapshot, v: &View, w: f32, h: f32, scale: f64) {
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

    // The size in image pixels, above the region (inside when no room).
    let text = format!("{} × {}", (r.w * scale).round(), (r.h * scale).round());
    let layout = widget.create_pango_layout(Some(&text));
    let (lw, lh) = layout.pixel_size();
    let (bw, bh) = (lw as f32 + 12.0, lh as f32 + 6.0);
    let bx = (r.x as f32).clamp(0.0, (w - bw).max(0.0));
    let by = if r.y as f32 >= bh + 6.0 {
        r.y as f32 - bh - 6.0
    } else {
        r.y as f32 + 6.0
    };
    let bounds = graphene::Rect::new(bx, by, bw, bh);
    s.push_rounded_clip(&gsk::RoundedRect::from_rect(bounds, 4.0));
    s.append_color(&rgba(0.125, 0.133, 0.157, 0.92), &bounds);
    s.pop();
    s.save();
    s.translate(&graphene::Point::new(bx + 6.0, by + 3.0));
    s.append_layout(&layout, &rgba(0.94, 0.94, 0.94, 1.0));
    s.restore();
}

fn outline(s: &gtk::Snapshot, r: Rect, width: f32, color: &gdk::RGBA) {
    let bounds = rect(r.x, r.y, r.w, r.h);
    s.append_border(
        &gsk::RoundedRect::from_rect(bounds, 0.0),
        &[width; 4],
        &[*color, *color, *color, *color],
    );
}
