//! `tack capture`: take a screenshot of a region, a window, or a monitor.
//!
//! The screen is grabbed first, so the overlay shows it frozen and the
//! capture is cut from those same pixels. Then the action runs:
//!
//!   both  save to the folder, copy, and show the toast (default)
//!   copy  copy only
//!   save  save, with the toast
//!   edit  save, then open it in the editor
//!   pin   pin it on screen where it was (no file is kept)
//!
//! The toast ("Screenshot saved") has Edit, Open, and Pin. It runs in its
//! own small process (`tack toast FILE`) so the capture can exit at once.

pub mod doctor;
mod grab;
mod hypr;
pub(crate) mod keys;
mod marks;
mod ocr;
mod overlay;
mod select;
mod wlcopy;

use crate::cli::{CaptureAction, CaptureMode, Cli};
use crate::config::{self, Capture, Settings};
use crate::{clipboard, image_io, notify, runtime};
use gtk::cairo::ImageSurface;
use gtk::{gdk, gio, prelude::*};
use overlay::{Choice, Opts, Screen};
use select::Rect;
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};

pub fn run(cli: &Cli, mode: CaptureMode, action: CaptureAction) -> ExitCode {
    grab::start_clock();
    choose_renderer();
    let path = cli
        .config
        .clone()
        .unwrap_or_else(|| config::config_dir().join("config.toml"));
    let cfg = config::capture(&path);
    let ocr_cfg = config::ocr(&path);
    if action == CaptureAction::Text && !ocr::available() {
        return fail(
            "tesseract is not installed (Arch: tesseract tesseract-data-eng; Ubuntu: tesseract-ocr)",
        );
    }
    if mode == CaptureMode::Last {
        return match edit_latest(&cfg) {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => fail(&e),
        };
    }
    if gtk::init().is_err() {
        return fail("no display to capture");
    }
    grab::debug("gtk ready");
    let settings = Settings::load(cli);
    let copy_command = settings.copy_command.clone();
    let screens = monitors();
    if screens.is_empty() {
        return fail("no monitors found");
    }

    let hyprland = hypr::active();
    let shot = {
        let _cursor = hyprland.then(hypr::HardwareCursor::on);
        match grab::grab(bounds(&screens)) {
            Ok(s) => Rc::new(s),
            Err(e) => return fail(&format!("could not grab the screen: {e}")),
        }
    };

    let marks = Rc::new(marks::Marks::new(&shot, settings));
    // Screen mode: Hyprland names the focused monitor, and one monitor is
    // the only choice. Otherwise Wayland doesn't say where the pointer is
    // until it is over a window of ours, so the overlay asks for a click.
    let focused = (mode == CaptureMode::Screen && hyprland)
        .then(hypr::focused_monitor)
        .flatten()
        .and_then(|name| {
            screens
                .iter()
                .find(|s| s.monitor.connector().map(|c| c.to_string()) == Some(name.clone()))
        })
        .or_else(|| (screens.len() == 1).then(|| &screens[0]));
    let picked = if mode == CaptureMode::Screen && focused.is_some() {
        focused.map(|s| (Choice::Default, s.area))
    } else if mode == CaptureMode::Screen {
        select_region(
            shot.clone(),
            screens,
            &[],
            &cfg,
            action,
            Pick::Screen,
            marks.clone(),
        )
    } else {
        let smart = matches!(mode, CaptureMode::Smart | CaptureMode::Window);
        let mut rects = if smart && hyprland {
            hypr::window_rects()
        } else {
            Vec::new()
        };
        if smart {
            rects.extend(screens.iter().map(|s| s.area));
        }
        select_region(
            shot.clone(),
            screens,
            &rects,
            &cfg,
            action,
            if smart { Pick::Smart } else { Pick::Region },
            marks.clone(),
        )
    };
    let Some((choice, rect)) = picked else {
        return ExitCode::SUCCESS; // cancelled
    };
    let action = match choice {
        Choice::Default => action,
        Choice::Copy => CaptureAction::Copy,
        Choice::Save => CaptureAction::Save,
        Choice::Pin => CaptureAction::Pin,
        Choice::Edit => CaptureAction::Edit,
        Choice::Text => CaptureAction::Text,
    };
    // Text reads the screen itself: marks would only confuse tesseract.
    let marked = (action != CaptureAction::Text)
        .then(|| marks.export(rect))
        .flatten();
    let image = match marked.unwrap_or_else(|| shot.crop(rect)) {
        Ok(i) => i,
        Err(e) => return fail(&e),
    };
    match finish(action, image, rect, &cfg, &ocr_cfg, copy_command.as_deref()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => fail(&e),
    }
}

/// Set when choose_renderer() picked the renderer, so the programs we
/// start get GTK's own choice back.
static RENDERER_SET: AtomicBool = AtomicBool::new(false);

/// The overlay must appear at once. GTK's Vulkan renderer can take most
/// of a second to start (885 ms on Pop!_OS 26.04) where GL takes about
/// 100 ms, and GL still draws a large monitor smoothly while dragging.
/// GSK_RENDERER set by the user wins.
fn choose_renderer() {
    if std::env::var_os("GSK_RENDERER").is_some() {
        return;
    }
    // SAFETY: called before GTK starts, while this is the only thread.
    unsafe { std::env::set_var("GSK_RENDERER", "gl") };
    RENDERER_SET.store(true, Ordering::Relaxed);
}

/// A command for a program that should use GTK's default renderer.
fn child(program: impl AsRef<std::ffi::OsStr>) -> Command {
    let mut cmd = Command::new(program);
    if RENDERER_SET.load(Ordering::Relaxed) {
        cmd.env_remove("GSK_RENDERER");
    }
    cmd
}

/// Every monitor and where it sits, in logical pixels.
fn monitors() -> Vec<Screen> {
    let Some(display) = gdk::Display::default() else {
        return Vec::new();
    };
    let list = display.monitors();
    (0..list.n_items())
        .filter_map(|i| list.item(i)?.downcast::<gdk::Monitor>().ok())
        .map(|monitor| {
            let g = monitor.geometry();
            let area = Rect::new(
                g.x() as f64,
                g.y() as f64,
                g.width() as f64,
                g.height() as f64,
            );
            Screen { monitor, area }
        })
        .collect()
}

fn bounds(screens: &[Screen]) -> Rect {
    let l = screens
        .iter()
        .map(|s| s.area.x)
        .fold(f64::INFINITY, f64::min);
    let t = screens
        .iter()
        .map(|s| s.area.y)
        .fold(f64::INFINITY, f64::min);
    let r = screens
        .iter()
        .map(|s| s.area.right())
        .fold(f64::NEG_INFINITY, f64::max);
    let b = screens
        .iter()
        .map(|s| s.area.bottom())
        .fold(f64::NEG_INFINITY, f64::max);
    Rect::new(l, t, r - l, b - t)
}

fn main_label(action: CaptureAction) -> (&'static str, Option<Choice>) {
    match action {
        CaptureAction::Both => ("Save + copy", None),
        CaptureAction::Copy => ("Copy", Some(Choice::Copy)),
        CaptureAction::Save => ("Save", Some(Choice::Save)),
        CaptureAction::Edit => ("Edit", Some(Choice::Edit)),
        CaptureAction::Pin => ("Pin", Some(Choice::Pin)),
        CaptureAction::Text => ("OCR", Some(Choice::Text)),
    }
}

/// Runs the overlay until a choice or a cancel.
/// What the overlay lets you pick.
#[derive(Clone, Copy, PartialEq)]
enum Pick {
    Region,
    /// A region, or click a window or monitor.
    Smart,
    /// A whole monitor: the one under the pointer.
    Screen,
}

fn select_region(
    shot: Rc<grab::Shot>,
    screens: Vec<Screen>,
    rects: &[Rect],
    cfg: &Capture,
    action: CaptureAction,
    pick: Pick,
    marks: Rc<marks::Marks>,
) -> Option<(Choice, Rect)> {
    let (label, main_is) = main_label(action);
    let opts = Opts {
        keys: overlay::Keys::from_config(&cfg.keys),
        adjust: cfg.adjust,
        smart: pick == Pick::Smart,
        main_label: label.to_string(),
        main_is,
        ocr: action == CaptureAction::Text || ocr::available(),
        hint: match (action, pick) {
            (_, Pick::Screen) => "Move onto a monitor, then click".into(),
            (CaptureAction::Text, _) => "Drag over the text".into(),
            (_, Pick::Smart) => "Drag a region, or click a window".into(),
            (_, Pick::Region) => "Drag a region".into(),
        },
        pick_screen: pick == Pick::Screen,
    };
    let answer: Rc<RefCell<Option<(Choice, Rect)>>> = Rc::new(RefCell::new(None));
    let app = gtk::Application::builder()
        .application_id(overlay::APP_ID)
        .flags(gio::ApplicationFlags::NON_UNIQUE)
        .build();
    let parts = Rc::new(RefCell::new(Some((screens, opts))));
    // Holds the overlay until app.run() returns.
    let handle: Rc<RefCell<Option<overlay::Handle>>> = Rc::new(RefCell::new(None));
    {
        let answer = answer.clone();
        let rects = rects.to_vec();
        let handle = handle.clone();
        app.connect_activate(move |app| {
            let Some((screens, opts)) = parts.borrow_mut().take() else {
                return;
            };
            let answer = answer.clone();
            let quit = app.clone();
            let opened = overlay::open(
                app,
                &shot,
                screens,
                &rects,
                opts,
                marks.clone(),
                Box::new(move |a| {
                    *answer.borrow_mut() = a;
                    quit.quit();
                }),
            );
            *handle.borrow_mut() = opened;
        });
    }
    grab::debug("overlay app starting");
    app.run_with_args(&["tack"]);
    drop(handle.borrow_mut().take());
    answer.borrow_mut().take()
}

fn finish(
    action: CaptureAction,
    mut image: ImageSurface,
    rect: Rect,
    cfg: &Capture,
    ocr_cfg: &config::Ocr,
    copy_command: Option<&str>,
) -> Result<(), String> {
    match action {
        CaptureAction::Text => {
            let text = ocr::read(&image_io::png_bytes(&image)?, &ocr_cfg.lang)?;
            ocr::deliver(&text, ocr_cfg, copy_command)
        }
        CaptureAction::Copy => clipboard::copy_png(&image_io::png_bytes(&image)?, copy_command),
        CaptureAction::Pin => {
            let path = runtime::new_pin_path()?;
            image_io::write_atomic(&path, &image_io::png_bytes(&image)?)?;
            let at = format!("{},{}", rect.x.round() as i32, rect.y.round() as i32);
            spawn_self(&["pin", "--at", &at], &path)
        }
        CaptureAction::Both | CaptureAction::Save | CaptureAction::Edit => {
            let path = save(&mut image, cfg)?;
            println!("{}", path.display());
            if action == CaptureAction::Both
                && let Err(e) = clipboard::copy_png(&image_io::png_bytes(&image)?, copy_command)
            {
                eprintln!("tack: copy: {e}");
            }
            if action == CaptureAction::Edit {
                open_editor(&path)
            } else {
                if cfg.notify {
                    spawn_self(&["toast"], &path)?;
                }
                Ok(())
            }
        }
    }
}

/// Saves into the capture folder under a fresh name.
fn save(image: &mut ImageSurface, cfg: &Capture) -> Result<PathBuf, String> {
    std::fs::create_dir_all(&cfg.folder).map_err(|e| format!("{}: {e}", cfg.folder.display()))?;
    let mut name = crate::editor::actions::format_name(&cfg.file_name);
    // The config is checked on load; this catches what slips past it,
    // so a save never leaves the folder.
    if !config::single_name(&name) {
        eprintln!("tack: file name {name:?} isn't one name; using the default");
        name = crate::editor::actions::format_name(config::CAPTURE_FILE_NAME);
    }
    let mut path = cfg.folder.join(&name);
    if path.exists() {
        let stem = path
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        let ext = path.extension().map(|e| e.to_string_lossy().into_owned());
        let millis = chrono::Local::now().format("%3f");
        let unique = match ext {
            Some(ext) => format!("{stem}-{millis}.{ext}"),
            None => format!("{stem}-{millis}"),
        };
        path = cfg.folder.join(unique);
    }
    let bytes = image_io::encode_for(&path, image)?;
    image_io::write_atomic(&path, &bytes)?;
    remember(&path);
    Ok(path)
}

fn state_file() -> PathBuf {
    std::env::var_os("XDG_STATE_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .unwrap_or_else(|| config::home().join(".local/state"))
        .join("tack/last-capture")
}

fn remember(path: &Path) {
    let file = state_file();
    if let Some(dir) = file.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let _ = image_io::write_atomic(&file, format!("{}\n", path.display()).as_bytes());
}

/// `tack capture last`: the newest capture in the editor.
fn edit_latest(cfg: &Capture) -> Result<(), String> {
    let remembered = std::fs::read_to_string(state_file())
        .ok()
        .map(|t| PathBuf::from(t.trim()))
        .filter(|p| p.is_file());
    let newest = || {
        std::fs::read_dir(&cfg.folder)
            .ok()?
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("png")))
            .max_by_key(|p| p.metadata().and_then(|m| m.modified()).ok())
    };
    let path = remembered
        .or_else(newest)
        .ok_or("no screenshot found: take one first")?;
    open_editor(&path)
}

/// The editor on `path`: Save writes back to it, Enter copies and saves.
fn open_editor(path: &Path) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    child(exe)
        .arg("--filename")
        .arg(path)
        .arg("--output-filename")
        .arg(path)
        .args([
            "--actions-on-enter",
            "save-to-clipboard",
            "--save-after-copy",
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("editor: {e}"))
}

fn spawn_self(args: &[&str], path: &Path) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    child(exe)
        .args(args)
        .arg(path)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map(|_| ())
        .map_err(|e| e.to_string())
}

fn fail(why: &str) -> ExitCode {
    eprintln!("tack: {why}");
    notify::send("Screenshot failed", why, None);
    ExitCode::FAILURE
}

/// `tack toast FILE`: "Screenshot saved" with Edit, Open, and Pin. Waits
/// for the answer (notify-send -A), then does it.
pub fn toast(file: &Path) -> ExitCode {
    let Some(notify_send) = clipboard::find_program("notify-send") else {
        return ExitCode::SUCCESS;
    };
    let out = Command::new(notify_send)
        .args(["-a", "Screenshot", "-u", "normal", "-t", "12000", "-i"])
        .arg(file)
        .arg(format!("--hint=string:image-path:{}", file.display()))
        .args([
            "-A",
            "default=Edit",
            "-A",
            "edit=Edit",
            "-A",
            "open=Open",
            "-A",
            "pin=Pin",
        ])
        .args(["--", "Screenshot saved", "Click to edit"])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output();
    let Ok(out) = out else {
        return ExitCode::SUCCESS;
    };
    let result = match String::from_utf8_lossy(&out.stdout).trim() {
        "default" | "edit" => open_editor(file),
        "open" => gio::AppInfo::launch_default_for_uri(
            &gio::File::for_path(file).uri(),
            None::<&gio::AppLaunchContext>,
        )
        .map_err(|e| e.to_string()),
        "pin" => spawn_self(&["pin"], file),
        _ => Ok(()),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("tack: {e}");
            ExitCode::FAILURE
        }
    }
}
