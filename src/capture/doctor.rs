//! `tack doctor`: what capture and OCR can use on this desktop, so a
//! change after a system update shows in one command. It takes no
//! screenshot: grim's test grab is dropped, and the portal is only asked
//! for its version.

use super::{grab, hypr, ocr};
use crate::clipboard::find_program;
use crate::config;
use gtk::{gio, prelude::*};
use std::path::Path;
use std::process::{Command, ExitCode, Stdio};
use std::time::Instant;

#[derive(Clone, Copy, PartialEq)]
enum Mark {
    Ok,
    Note,
    Bad,
}

struct Report {
    bad: bool,
}

impl Report {
    fn line(&mut self, mark: Mark, what: &str, detail: &str) {
        let sign = match mark {
            Mark::Ok => "ok  ",
            Mark::Note => "note",
            Mark::Bad => "FAIL",
        };
        self.bad |= mark == Mark::Bad;
        say(&format!("{sign}  {what:<14} {detail}"));
    }
}

/// One line on stdout. A closed pipe (`tack doctor | head`) is not an error.
fn say(line: &str) {
    use std::io::Write;
    let _ = writeln!(std::io::stdout(), "{line}");
}

fn os_name() -> String {
    std::fs::read_to_string("/etc/os-release")
        .ok()
        .and_then(|t| {
            t.lines()
                .find_map(|l| l.strip_prefix("PRETTY_NAME="))
                .map(|v| v.trim_matches('"').to_string())
        })
        .unwrap_or_else(|| "unknown".into())
}

fn portal_version() -> Result<u32, String> {
    let conn = gio::bus_get_sync(gio::BusType::Session, gio::Cancellable::NONE)
        .map_err(|e| e.to_string())?;
    let reply = conn
        .call_sync(
            Some("org.freedesktop.portal.Desktop"),
            "/org/freedesktop/portal/desktop",
            "org.freedesktop.DBus.Properties",
            "Get",
            Some(&("org.freedesktop.portal.Screenshot", "version").to_variant()),
            None,
            gio::DBusCallFlags::NONE,
            5_000,
            gio::Cancellable::NONE,
        )
        .map_err(|e| e.to_string())?;
    reply
        .child_value(0)
        .as_variant()
        .and_then(|v| v.get::<u32>())
        .ok_or_else(|| "no Screenshot portal".into())
}

/// The logical box around every monitor.
fn layout() -> super::select::Rect {
    let mut b: Option<(i32, i32, i32, i32)> = None;
    if let Some(display) = gtk::gdk::Display::default() {
        let list = display.monitors();
        for i in 0..list.n_items() {
            if let Some(m) = list.item(i).and_downcast::<gtk::gdk::Monitor>() {
                let g = m.geometry();
                let (x, y, r, bt) = (g.x(), g.y(), g.x() + g.width(), g.y() + g.height());
                b = Some(match b {
                    None => (x, y, r, bt),
                    Some((a, c, d, e)) => (a.min(x), c.min(y), d.max(r), e.max(bt)),
                });
            }
        }
    }
    let (x, y, r, bt) = b.unwrap_or((0, 0, 1, 1));
    super::select::Rect::new(x as f64, y as f64, (r - x) as f64, (bt - y) as f64)
}

/// Files under `dir` (a few levels deep) that mention `needle`.
fn mentions(dir: &Path, needle: &str, depth: u32) -> Vec<String> {
    let mut out = Vec::new();
    let Ok(entries) = std::fs::read_dir(dir) else {
        return out;
    };
    for e in entries.flatten() {
        let p = e.path();
        // Not .git, backups, or other hidden files.
        let name = e.file_name().to_string_lossy().to_string();
        if name.starts_with('.') || name.ends_with(".bak") || name.ends_with('~') {
            continue;
        }
        if p.is_dir() && depth > 0 {
            out.extend(mentions(&p, needle, depth - 1));
        } else if p.is_file() && std::fs::read_to_string(&p).is_ok_and(|t| t.contains(needle)) {
            out.push(p.display().to_string());
        }
    }
    out
}

fn tesseract_langs() -> Vec<String> {
    Command::new("tesseract")
        .arg("--list-langs")
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .map(|o| {
            String::from_utf8_lossy(&o.stdout)
                .lines()
                .skip(1)
                .map(|l| l.trim().to_string())
                .filter(|l| !l.is_empty() && l != "osd")
                .collect()
        })
        .unwrap_or_default()
}

pub fn run(cli: &crate::cli::Cli) -> ExitCode {
    let mut r = Report { bad: false };
    let desktop = std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default();
    say(&format!(
        "Tack {} on {}",
        env!("CARGO_PKG_VERSION"),
        os_name()
    ));
    r.line(
        Mark::Ok,
        "desktop",
        if desktop.is_empty() {
            "unknown"
        } else {
            &desktop
        },
    );

    if std::env::var_os("WAYLAND_DISPLAY").is_none() {
        r.line(
            Mark::Bad,
            "wayland",
            "not a Wayland session: capture needs one",
        );
    }
    let gtk_ok = gtk::init().is_ok();
    if !gtk_ok {
        r.line(Mark::Bad, "gtk", "could not open the display");
    }

    // The overlay: a layer surface above everything, else fullscreen.
    #[cfg(feature = "layer-shell")]
    {
        if gtk_ok && gtk4_layer_shell::is_supported() {
            r.line(
                Mark::Ok,
                "overlay",
                "layer shell: above every window and panel",
            );
        } else {
            r.line(
                Mark::Note,
                "overlay",
                "no layer shell here: a fullscreen window (panels may show)",
            );
        }
    }
    #[cfg(not(feature = "layer-shell"))]
    r.line(
        Mark::Note,
        "overlay",
        "built without layer shell: a fullscreen window (panels may show)",
    );

    // Grabbing: grim first, else the portal.
    // Each way capture grabs the screen, in the order it tries them.
    let t = Instant::now();
    let copy = if gtk_ok {
        super::wlcopy::grab(layout()).map(|_| ())
    } else {
        Err("no display".to_string())
    };
    let copy_ms = t.elapsed().as_millis();
    let t = Instant::now();
    let grim = if copy.is_ok() {
        Ok(())
    } else if find_program("grim").is_none() {
        Err("not installed".to_string())
    } else {
        grab::grim().map(|_| ())
    };
    let grim_ms = t.elapsed().as_millis();
    let portal = portal_version();
    match (&copy, &grim, &portal) {
        (Ok(()), _, _) => r.line(
            Mark::Ok,
            "screen grab",
            &format!("capture protocol (ext-image-copy-capture), {copy_ms} ms"),
        ),
        (Err(c), Ok(()), _) => r.line(
            Mark::Ok,
            "screen grab",
            &format!("grim, {grim_ms} ms (capture protocol: {c})"),
        ),
        (Err(c), Err(g), Ok(v)) => r.line(
            Mark::Note,
            "screen grab",
            &format!(
                "screenshot portal (version {v}), the slow way. capture protocol: {c}; grim: {g}"
            ),
        ),
        (Err(c), Err(g), Err(p)) => r.line(
            Mark::Bad,
            "screen grab",
            &format!("nothing works. capture protocol: {c}; grim: {g}; portal: {p}"),
        ),
    }

    if hypr::active() {
        let n = hypr::window_rects().len();
        r.line(
            Mark::Ok,
            "windows",
            &format!("Hyprland: {n} windows to click in smart mode"),
        );
    } else {
        r.line(
            Mark::Note,
            "windows",
            "click-a-window needs Hyprland; smart mode is a region here",
        );
    }

    match find_program("wl-copy") {
        Some(_) => r.line(Mark::Ok, "clipboard", "wl-copy"),
        None => r.line(
            Mark::Note,
            "clipboard",
            "no wl-copy: a copy lasts only while Tack runs",
        ),
    }
    match find_program("notify-send") {
        Some(_) => r.line(Mark::Ok, "toasts", "notify-send"),
        None => r.line(Mark::Note, "toasts", "no notify-send: no toasts"),
    }

    let path = crate::settings::config_path(cli);
    let ocr_cfg = config::ocr(&path);
    if ocr::available() {
        let langs = tesseract_langs();
        let missing: Vec<&str> = ocr_cfg
            .lang
            .split('+')
            .filter(|c| !langs.iter().any(|l| l == c))
            .collect();
        if missing.is_empty() {
            r.line(
                Mark::Ok,
                "ocr",
                &format!("tesseract, using {}", ocr_cfg.lang),
            );
        } else {
            r.line(
                Mark::Bad,
                "ocr",
                &format!(
                    "chosen language not installed: {} (have: {})",
                    missing.join(", "),
                    langs.join(", ")
                ),
            );
        }
    } else {
        r.line(Mark::Note, "ocr", "tesseract not installed: no OCR");
    }

    match config::check(&path) {
        Ok(()) => r.line(Mark::Ok, "config", &path.display().to_string()),
        Err(e) => r.line(
            Mark::Bad,
            "config",
            &format!("can't be read, defaults used: {e}"),
        ),
    }

    // Keys: look for tack in the desktop's shortcut files.
    let conf = std::env::var_os("XDG_CONFIG_HOME")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| config::home().join(".config"));
    let cosmic = conf.join("cosmic/com.system76.CosmicSettings.Shortcuts");
    let hypr_dir = conf.join("hypr");
    let found: Vec<String> = [(&cosmic, 2), (&hypr_dir, 2)]
        .iter()
        .flat_map(|(d, depth)| mentions(d, "tack capture", *depth))
        .collect();
    if found.is_empty() {
        r.line(
            Mark::Note,
            "keys",
            "no key runs tack capture (see docs/install.md)",
        );
    } else {
        r.line(Mark::Ok, "keys", &found.join(", "));
    }

    if r.bad {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    }
}
