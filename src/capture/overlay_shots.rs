//! The capture screenshots in docs/screenshots, made from the real
//! overlay on GTK's headless Broadway display. Run scripts/screenshots.sh
//! (it starts the display and runs this ignored test).

use super::*;
use crate::cli::Cli;
use crate::editor::doc::Rgba;
use clap::Parser;
use gtk::cairo::{Format, ImageSurface};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// The "desktop": the page already shown in docs/screenshots/editor.png.
fn desktop() -> ImageSurface {
    let page = std::fs::File::open("docs/screenshots/editor.png").expect("editor.png");
    let full = ImageSurface::create_from_png(&mut std::io::BufReader::new(page)).expect("png");
    // Broadway's screen is 1024 wide; a wider shot would be squeezed.
    let (w, h) = (1024, 680);
    let out = ImageSurface::create(Format::Rgb24, w, h).unwrap();
    let cr = gtk::cairo::Context::new(&out).unwrap();
    cr.set_source_surface(&full, -22.0, -44.0).unwrap();
    cr.paint().unwrap();
    drop(cr);
    out
}

fn render(ui: &ScreenUi, path: &Path) {
    let widget = ui.window.child().expect("overlay");
    let (w, h) = (widget.width(), widget.height());
    // Snapshot the overlay straight from its window, as the window itself
    // does each frame (a WidgetPaintable shows only frames already drawn).
    // Lay it out now: Broadway without a browser attached doesn't keep
    // frames (and so layout) coming.
    widget.allocate(w, h, -1, None);
    let snap = gtk::Snapshot::new();
    ui.window.snapshot_child(&widget, &snap);
    let node = snap
        .to_node()
        .unwrap_or_else(|| panic!("nothing drawn at {w}x{h}, mapped {}", widget.is_mapped()));
    let renderer = ui.window.renderer().expect("realized");
    let bounds = graphene::Rect::new(0.0, 0.0, w as f32, h as f32);
    renderer
        .render_texture(&node, Some(&bounds))
        .save_to_png(path)
        .expect("write png");
    eprintln!("wrote {}", path.display());
}

/// Drags with the current tool, in the monitor's pixels.
fn drag(shared: &Shared, from: (f64, f64), to: (f64, f64)) {
    let mut e = shared.marks.editor.borrow_mut();
    e.press(from.0, from.1);
    e.motion((from.0 + to.0) / 2.0, (from.1 + to.1) / 2.0, false);
    e.release(to.0, to.1, false);
}

fn tool(shared: &Rc<Shared>, t: Tool) {
    pick_tool(shared, Some(t));
}

/// The scenes, one per step, each rendered after GTK has laid it out.
fn scene(shared: &Rc<Shared>, step: usize, dir: &Path) -> bool {
    let ui = &shared.screens[0];
    match step {
        0 => {
            ui.view
                .borrow_mut()
                .sel
                .set(Rect::new(382.0, 4.0, 374.0, 470.0));
            relayout(ui);
        }
        1 => render(ui, &dir.join("capture-select.png")),
        2 => {
            let m = &shared.marks;
            m.aim(ui.area);
            m.editor
                .borrow_mut()
                .set_color(Rgba::parse("#a855f7").unwrap());
            tool(shared, Tool::Rect);
            drag(shared, (394.0, 334.0), (716.0, 402.0));
            tool(shared, Tool::Blur);
            drag(shared, (398.0, 438.0), (576.0, 462.0));
            tool(shared, Tool::Counter);
            drag(shared, (722.0, 342.0), (722.0, 342.0));
            drag(shared, (588.0, 450.0), (588.0, 450.0));
            tool(shared, Tool::Text);
            m.editor.borrow_mut().set_size(6.0);
            drag(shared, (640.0, 14.0), (640.0, 14.0));
            m.editor.borrow_mut().type_text("This one");
            m.editor.borrow_mut().finish_text();
            m.editor.borrow_mut().set_size(4.0);
            tool(shared, Tool::Arrow);
            drag(shared, (690.0, 52.0), (600.0, 326.0));
            sync_tools(shared);
            redraw(shared);
        }
        3 => render(ui, &dir.join("capture-draw.png")),
        4 => {
            {
                let mut v = ui.view.borrow_mut();
                v.pointer = (560.0, 250.0);
                let mut e = shared.marks.editor.borrow_mut();
                e.set_size(9.0);
                v.size_badge = Some(e.size);
            }
            ui.canvas.queue_draw();
        }
        5 => render(ui, &dir.join("capture-size-full.png")),
        _ => return false,
    }
    true
}

#[test]
#[ignore = "needs the Broadway display: run scripts/screenshots.sh"]
fn capture_screenshots() {
    let dir = PathBuf::from(std::env::var("TACK_SHOTS").expect("TACK_SHOTS"));
    let app = gtk::Application::builder()
        .application_id("io.github.crome1394.Tack.Shots")
        .flags(gtk::gio::ApplicationFlags::NON_UNIQUE)
        .build();
    let held: Rc<RefCell<Option<Handle>>> = Rc::default();
    let keep = held.clone();
    app.connect_activate(move |app| {
        let surface = desktop();
        let (w, h) = (surface.width() as f64, surface.height() as f64);
        let shot = Shot {
            surface,
            scale: 1.0,
            origin: (0.0, 0.0),
        };
        let settings = crate::config::Settings::load(&Cli::parse_from([
            "tack",
            "-f",
            "x.png",
            "-c",
            "/nonexistent",
        ]));
        let marks = Rc::new(Marks::new(&shot, settings));
        let display = gdk::Display::default().unwrap();
        let monitor = display
            .monitors()
            .item(0)
            .and_downcast::<gdk::Monitor>()
            .unwrap();
        let keys = crate::config::CaptureKeys::default();
        let opts = Opts {
            keys: Keys::from_config(&keys),
            adjust: true,
            smart: true,
            main_label: "Save + copy".into(),
            main_is: None,
            ocr: true,
            hint: "Drag a region, or click a window".into(),
            pick_screen: false,
        };
        let screens = vec![Screen {
            monitor,
            area: Rect::new(0.0, 0.0, w, h),
        }];
        let handle = open(app, &shot, screens, &[], opts, marks, Box::new(|_| {})).unwrap();
        let shared = handle._shared.clone();
        for ui in &shared.screens {
            ui.window.unfullscreen();
            ui.window.set_default_size(w as i32, h as i32);
        }
        *keep.borrow_mut() = Some(handle);
        let dir = dir.clone();
        let app = app.clone();
        let step = Rc::new(Cell::new(0));
        glib::timeout_add_local(Duration::from_millis(500), move || {
            // Broadway maps the window in its own time.
            let shown = shared.screens[0].window.child().expect("overlay");
            let drawn = shared.screens[0].canvas.imp().drawn.get();
            if !shown.is_mapped() || shown.width() == 0 || !drawn {
                return glib::ControlFlow::Continue;
            }
            if scene(&shared, step.get(), &dir) {
                step.set(step.get() + 1);
                glib::ControlFlow::Continue
            } else {
                app.quit();
                glib::ControlFlow::Break
            }
        });
    });
    app.run_with_args(&["tack"]);
    drop(held.borrow_mut().take());
}
