//! Takes one still image of every monitor before the overlay opens, so the
//! overlay shows a frozen screen and the capture is cut from the same pixels.
//! `grim` first (Hyprland and other wlroots-style compositors, COSMIC when
//! it offers screencopy), then the desktop's screenshot portal (COSMIC,
//! GNOME, KDE).

use super::select::Rect;
use crate::clipboard::find_program;
use gtk::cairo::{Format, ImageSurface};
use gtk::{gio, glib, prelude::*};
use std::cell::RefCell;
use std::process::{Command, Stdio};
use std::rc::Rc;
use std::time::{Duration, Instant};

/// The whole desktop as one image.
pub struct Shot {
    pub surface: ImageSurface,
    /// Image pixels per logical pixel.
    pub scale: f64,
    /// Logical position of the image's top-left corner.
    pub origin: (f64, f64),
}

impl Shot {
    /// The part of the image under `r` (global logical pixels), at full
    /// resolution.
    pub fn crop(&self, r: Rect) -> Result<ImageSurface, String> {
        let s = self.scale;
        let x = ((r.x - self.origin.0) * s).round();
        let y = ((r.y - self.origin.1) * s).round();
        let w = ((r.w * s).round() as i32).max(1);
        let h = ((r.h * s).round() as i32).max(1);
        let out = ImageSurface::create(Format::ARgb32, w, h).map_err(|e| e.to_string())?;
        let cr = gtk::cairo::Context::new(&out).map_err(|e| e.to_string())?;
        cr.set_source_surface(&self.surface, -x, -y)
            .map_err(|e| e.to_string())?;
        cr.paint().map_err(|e| e.to_string())?;
        drop(cr);
        Ok(out)
    }
}

/// One way to grab the whole desktop.
type Method<'a> = dyn Fn() -> Result<ImageSurface, String> + 'a;

/// Grabs the desktop. `layout` is the logical box around every monitor.
///
/// In order: the standard capture protocol (ext-image-copy-capture:
/// COSMIC, newer wlroots desktops), grim (wlroots screencopy), then the
/// desktop's screenshot portal (GNOME, older COSMIC; slowest, since it
/// writes a PNG). TACK_GRAB=copy, grim, or portal uses only that one.
pub fn grab(layout: Rect) -> Result<Shot, String> {
    let only = std::env::var("TACK_GRAB").ok();
    let wanted = |m: &str| only.as_deref().is_none_or(|o| o == m);
    let mut why = Vec::new();
    let mut surface = None;
    let methods: [(&str, &Method); 3] = [
        ("copy", &|| super::wlcopy::grab(layout)),
        ("grim", &grim),
        ("portal", &portal),
    ];
    for (name, method) in methods {
        if !wanted(name) {
            continue;
        }
        let t = Instant::now();
        match method() {
            Ok(s) => {
                debug(&format!("{name}: {} ms", t.elapsed().as_millis()));
                surface = Some(s);
                break;
            }
            Err(e) => {
                debug(&format!(
                    "{name} failed in {} ms: {e}",
                    t.elapsed().as_millis()
                ));
                why.push(format!("{name}: {e}"));
            }
        }
    }
    let surface = surface.ok_or_else(|| why.join("; "))?;
    let scale = if layout.w > 0.0 {
        surface.width() as f64 / layout.w
    } else {
        1.0
    };
    Ok(Shot {
        surface,
        scale,
        origin: (layout.x, layout.y),
    })
}

/// `grim -t ppm -`: every output, uncompressed, so no time goes to PNG.
pub(super) fn grim() -> Result<ImageSurface, String> {
    if std::env::var_os("WAYLAND_DISPLAY").is_none() {
        return Err("grim needs Wayland".into());
    }
    let grim = find_program("grim").ok_or("grim is not installed")?;
    let out = Command::new(grim)
        .args(["-t", "ppm", "-"])
        .stdin(Stdio::null())
        .stderr(Stdio::piped())
        .output()
        .map_err(|e| format!("grim: {e}"))?;
    if !out.status.success() {
        let why = String::from_utf8_lossy(&out.stderr);
        return Err(format!("grim: {}", why.trim()));
    }
    parse_ppm(&out.stdout)
}

/// A binary PPM (P6, 8 bits) into a cairo surface.
fn parse_ppm(data: &[u8]) -> Result<ImageSurface, String> {
    // Header: P6, width, height, maxval, each after whitespace; comments
    // run from # to the end of the line.
    let mut pos = 0;
    let mut fields = Vec::new();
    while fields.len() < 4 {
        while pos < data.len() && (data[pos].is_ascii_whitespace() || data[pos] == b'#') {
            if data[pos] == b'#' {
                while pos < data.len() && data[pos] != b'\n' {
                    pos += 1;
                }
            } else {
                pos += 1;
            }
        }
        let start = pos;
        while pos < data.len() && !data[pos].is_ascii_whitespace() {
            pos += 1;
        }
        if start == pos {
            return Err("grim: short image header".into());
        }
        fields.push(String::from_utf8_lossy(&data[start..pos]).into_owned());
    }
    pos += 1; // the single whitespace byte after maxval
    let bad = || "grim: not an 8-bit PPM image".to_string();
    if fields[0] != "P6" || fields[3] != "255" {
        return Err(bad());
    }
    let w: i32 = fields[1].parse().map_err(|_| bad())?;
    let h: i32 = fields[2].parse().map_err(|_| bad())?;
    if w <= 0 || h <= 0 || data.len() < pos + (w as usize * h as usize * 3) {
        return Err(bad());
    }
    let mut surface = ImageSurface::create(Format::ARgb32, w, h).map_err(|e| e.to_string())?;
    let stride = surface.stride() as usize;
    {
        let mut dst = surface.data().map_err(|e| e.to_string())?;
        let src = &data[pos..];
        for y in 0..h as usize {
            let row = &src[y * w as usize * 3..(y + 1) * w as usize * 3];
            let out = &mut dst[y * stride..y * stride + w as usize * 4];
            for (px, rgb) in out
                .as_chunks_mut::<4>()
                .0
                .iter_mut()
                .zip(row.as_chunks::<3>().0)
            {
                // Cairo ARGB32 is BGRA in memory on little-endian machines.
                px.copy_from_slice(
                    &u32::from_be_bytes([255, rgb[0], rgb[1], rgb[2]]).to_ne_bytes(),
                );
            }
        }
    }
    Ok(surface)
}

/// org.freedesktop.portal.Screenshot, not interactive. The portal saves a
/// file and answers with its URI; we read it and delete it.
fn portal() -> Result<ImageSurface, String> {
    let conn = gio::bus_get_sync(gio::BusType::Session, gio::Cancellable::NONE)
        .map_err(|e| e.to_string())?;
    let unique = conn.unique_name().ok_or("no D-Bus name")?;
    let sender = unique.trim_start_matches(':').replace('.', "_");
    let token = format!("tack{}", std::process::id());
    let t = Instant::now();
    let handle = format!("/org/freedesktop/portal/desktop/request/{sender}/{token}");

    // Every Response, by request path. The path is normally `handle`, but
    // a portal may name another in its reply (older ones always did), and
    // the answer can come before the reply, so keep them all.
    let answers: Rc<RefCell<Vec<Answer>>> = Rc::default();
    let _sub = {
        let answers = answers.clone();
        conn.subscribe_to_signal(
            Some("org.freedesktop.portal.Desktop"),
            Some("org.freedesktop.portal.Request"),
            Some("Response"),
            None,
            None,
            gio::DBusSignalFlags::NONE,
            move |sig| {
                let p = sig.parameters;
                let code = p.child_value(0).get::<u32>().unwrap_or(2);
                let results = glib::VariantDict::new(Some(&p.child_value(1)));
                let uri = results.lookup::<String>("uri").ok().flatten();
                answers.borrow_mut().push((
                    sig.object_path.to_string(),
                    match (code, uri) {
                        (0, Some(uri)) => Ok(uri),
                        (1, _) => Err("cancelled".into()),
                        _ => Err("the portal gave no image".into()),
                    },
                ));
            },
        )
    };

    let reply = conn
        .call_sync(
            Some("org.freedesktop.portal.Desktop"),
            "/org/freedesktop/portal/desktop",
            "org.freedesktop.portal.Screenshot",
            "Screenshot",
            Some(&screenshot_args(&token)),
            None,
            gio::DBusCallFlags::NONE,
            30_000,
            gio::Cancellable::NONE,
        )
        .map_err(|e| e.to_string())?;
    let named = reply
        .child_value(0)
        .str()
        .map(str::to_string)
        .unwrap_or_else(|| handle.clone());
    let mine = |path: &str| path == handle || path == named;

    // The answer comes as a signal. A desktop may ask for permission the
    // first time, so wait a while for it.
    let ctx = glib::MainContext::default();
    let deadline = Instant::now() + Duration::from_secs(60);
    let answer = loop {
        let found = answers.borrow().iter().position(|(p, _)| mine(p));
        if let Some(i) = found {
            break answers.borrow_mut().swap_remove(i).1;
        }
        if Instant::now() > deadline {
            return Err("no answer from the screenshot portal".into());
        }
        if !ctx.iteration(false) {
            std::thread::sleep(Duration::from_millis(5));
        }
    };
    debug(&format!(
        "portal answered in {} ms",
        t.elapsed().as_millis()
    ));
    let uri = answer?;
    let file = gio::File::for_uri(&uri);
    let path = file
        .path()
        .ok_or("the portal's image is not a local file")?;
    let t = Instant::now();
    let pixbuf = gtk::gdk_pixbuf::Pixbuf::from_file(&path).map_err(|e| e.to_string());
    let _ = std::fs::remove_file(&path);
    let surface = crate::image_io::pixbuf_to_surface(&pixbuf?);
    debug(&format!(
        "read the portal's image in {} ms",
        t.elapsed().as_millis()
    ));
    surface
}

/// A portal Response: its request path, and the image URI or why not.
type Answer = (String, Result<String, String>);

/// When the capture started, for the time stamps debug() prints.
static START: std::sync::LazyLock<Instant> = std::sync::LazyLock::new(Instant::now);

/// Starts the clock debug() measures from; call it first thing.
pub fn start_clock() {
    std::sync::LazyLock::force(&START);
}

/// TACK_DEBUG=1: timings and choices on stderr, for "why is it slow".
/// Each line starts with the milliseconds since start_clock().
pub fn debug(msg: &str) {
    if std::env::var_os("TACK_DEBUG").is_some() {
        eprintln!("tack: [{:>4} ms] {msg}", START.elapsed().as_millis());
    }
}

/// Screenshot(s parent_window, a{sv} options). The options dict must go
/// in as itself: wrapping it with to_variant() makes it a "v", which the
/// portal refuses.
fn screenshot_args(token: &str) -> glib::Variant {
    let options = glib::VariantDict::new(None);
    options.insert("handle_token", token);
    options.insert("interactive", false);
    glib::Variant::tuple_from_iter(["".to_variant(), options.end()])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn portal_args_have_the_portal_type() {
        assert_eq!(screenshot_args("t").type_().as_str(), "(sa{sv})");
    }

    #[test]
    fn ppm_parses() {
        let mut data = b"P6\n# grim\n2 1\n255\n".to_vec();
        data.extend_from_slice(&[255, 0, 0, 0, 0, 255]);
        let mut s = parse_ppm(&data).unwrap();
        assert_eq!((s.width(), s.height()), (2, 1));
        let px = s.data().unwrap();
        let first = u32::from_ne_bytes([px[0], px[1], px[2], px[3]]);
        let second = u32::from_ne_bytes([px[4], px[5], px[6], px[7]]);
        assert_eq!(first, 0xffff0000);
        assert_eq!(second, 0xff0000ff);
    }

    #[test]
    fn bad_ppm_is_refused() {
        assert!(parse_ppm(b"P5\n1 1\n255\n\0").is_err());
        assert!(parse_ppm(b"P6\n2 2\n255\n\0\0\0").is_err());
        assert!(parse_ppm(b"P6").is_err());
    }

    #[test]
    fn crop_uses_the_scale() {
        let surface = ImageSurface::create(Format::ARgb32, 200, 100).unwrap();
        let shot = Shot {
            surface,
            scale: 2.0,
            origin: (-50.0, 0.0),
        };
        let c = shot.crop(Rect::new(0.0, 10.0, 30.0, 20.0)).unwrap();
        assert_eq!((c.width(), c.height()), (60, 40));
    }
}
