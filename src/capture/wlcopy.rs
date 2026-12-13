//! Screen grab with the standard Wayland capture protocols
//! (ext-image-capture-source-v1 and ext-image-copy-capture-v1), which
//! replace wlroots' screencopy. COSMIC has them; a desktop without them
//! makes this fail at once and grab() moves on to grim, then the portal.
//!
//! Each monitor is copied into shared memory (a file in XDG_RUNTIME_DIR),
//! then painted at its logical place (xdg-output) into one image at the
//! highest monitor scale. Every wait has a deadline.

use super::select::Rect;
use gtk::cairo::{Context, Format, ImageSurface};
use rustix::event::Timespec;
use rustix::event::{PollFd, PollFlags, poll};
use std::os::fd::AsFd;
use std::os::unix::fs::FileExt;
use std::time::{Duration, Instant};
use wayland_client::globals::{GlobalListContents, registry_queue_init};
use wayland_client::protocol::{wl_buffer, wl_output, wl_registry, wl_shm, wl_shm_pool};
use wayland_client::{Connection, Dispatch, EventQueue, QueueHandle, WEnum, delegate_noop};
use wayland_protocols::ext::image_capture_source::v1::client::{
    ext_image_capture_source_v1 as source, ext_output_image_capture_source_manager_v1 as sources,
};
use wayland_protocols::ext::image_copy_capture::v1::client::{
    ext_image_copy_capture_frame_v1 as frame, ext_image_copy_capture_manager_v1 as copier,
    ext_image_copy_capture_session_v1 as session,
};
use wayland_protocols::xdg::xdg_output::zv1::client::{
    zxdg_output_manager_v1 as xdg_outputs, zxdg_output_v1 as xdg_output,
};

const WAIT: Duration = Duration::from_secs(3);

/// Formats we can read, best first. Cairo's layout (XRGB/ARGB, B G R A in
/// memory) needs no work; the BGR ones (R G B A in memory, which GPU
/// compositors such as COSMIC's offer) need red and blue swapped.
const PREFERRED: [wl_shm::Format; 4] = [
    wl_shm::Format::Xrgb8888,
    wl_shm::Format::Argb8888,
    wl_shm::Format::Xbgr8888,
    wl_shm::Format::Abgr8888,
];

fn is_bgr(f: wl_shm::Format) -> bool {
    matches!(f, wl_shm::Format::Xbgr8888 | wl_shm::Format::Abgr8888)
}

fn has_alpha(f: wl_shm::Format) -> bool {
    matches!(f, wl_shm::Format::Argb8888 | wl_shm::Format::Abgr8888)
}

/// R G B A → B G R A, in place.
fn swap_red_blue(data: &mut [u8]) {
    for px in data.as_chunks_mut::<4>().0 {
        px.swap(0, 2);
    }
}

/// A format code as its four letters (XR24), or argb8888/xrgb8888 for 0/1.
fn fourcc(code: u32) -> String {
    match code {
        0 => "argb8888".into(),
        1 => "xrgb8888".into(),
        c => {
            let b = c.to_le_bytes();
            if b.iter().all(|x| x.is_ascii_graphic() || *x == b' ') {
                String::from_utf8_lossy(&b).trim().to_string()
            } else {
                format!("{c:#x}")
            }
        }
    }
}

#[derive(Default)]
struct Monitor {
    logical: Option<Rect>,
    pos: (i32, i32),
    size: (i32, i32),
    buffer: (u32, u32),
    /// Offered shm formats, as raw codes (DRM fourcc, or 0/1 for ARGB/XRGB).
    formats: Vec<u32>,
    constraints_done: bool,
    stopped: bool,
    ready: bool,
    failed: Option<String>,
    transform_ok: bool,
}

#[derive(Default)]
struct State {
    monitors: Vec<Monitor>,
}

impl Dispatch<wl_registry::WlRegistry, GlobalListContents> for State {
    fn event(
        _: &mut Self,
        _: &wl_registry::WlRegistry,
        _: wl_registry::Event,
        _: &GlobalListContents,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<xdg_output::ZxdgOutputV1, usize> for State {
    fn event(
        st: &mut Self,
        _: &xdg_output::ZxdgOutputV1,
        ev: xdg_output::Event,
        i: &usize,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let m = &mut st.monitors[*i];
        match ev {
            xdg_output::Event::LogicalPosition { x, y } => m.pos = (x, y),
            xdg_output::Event::LogicalSize { width, height } => m.size = (width, height),
            xdg_output::Event::Done => {}
            _ => {}
        }
        if m.size.0 > 0 && m.size.1 > 0 {
            m.logical = Some(Rect::new(
                m.pos.0 as f64,
                m.pos.1 as f64,
                m.size.0 as f64,
                m.size.1 as f64,
            ));
        }
    }
}

impl Dispatch<session::ExtImageCopyCaptureSessionV1, usize> for State {
    fn event(
        st: &mut Self,
        _: &session::ExtImageCopyCaptureSessionV1,
        ev: session::Event,
        i: &usize,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let m = &mut st.monitors[*i];
        match ev {
            session::Event::BufferSize { width, height } => m.buffer = (width, height),
            session::Event::ShmFormat { format } => m.formats.push(match format {
                WEnum::Value(f) => f.into(),
                WEnum::Unknown(raw) => raw,
            }),
            session::Event::Done => m.constraints_done = true,
            session::Event::Stopped => m.stopped = true,
            _ => {}
        }
    }
}

impl Dispatch<frame::ExtImageCopyCaptureFrameV1, usize> for State {
    fn event(
        st: &mut Self,
        _: &frame::ExtImageCopyCaptureFrameV1,
        ev: frame::Event,
        i: &usize,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let m = &mut st.monitors[*i];
        match ev {
            frame::Event::Transform { transform } => {
                m.transform_ok = transform == WEnum::Value(wl_output::Transform::Normal);
            }
            frame::Event::Ready => m.ready = true,
            frame::Event::Failed { reason } => {
                m.failed = Some(
                    match reason {
                        WEnum::Value(frame::FailureReason::BufferConstraints) => {
                            "buffer constraints"
                        }
                        WEnum::Value(frame::FailureReason::Stopped) => "stopped",
                        _ => "unknown",
                    }
                    .into(),
                );
            }
            _ => {}
        }
    }
}

delegate_noop!(State: ignore wl_output::WlOutput);
delegate_noop!(State: ignore wl_shm::WlShm);
delegate_noop!(State: ignore wl_buffer::WlBuffer);
delegate_noop!(State: wl_shm_pool::WlShmPool);
delegate_noop!(State: xdg_outputs::ZxdgOutputManagerV1);
delegate_noop!(State: sources::ExtOutputImageCaptureSourceManagerV1);
delegate_noop!(State: source::ExtImageCaptureSourceV1);
delegate_noop!(State: copier::ExtImageCopyCaptureManagerV1);

/// Dispatches until `done` holds, or fails after WAIT.
fn wait(
    queue: &mut EventQueue<State>,
    st: &mut State,
    what: &str,
    done: impl Fn(&State) -> bool,
) -> Result<(), String> {
    let deadline = Instant::now() + WAIT;
    loop {
        queue.dispatch_pending(st).map_err(|e| e.to_string())?;
        if done(st) {
            return Ok(());
        }
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Err(format!("no answer while {what}"));
        }
        queue.flush().map_err(|e| e.to_string())?;
        if let Some(guard) = queue.prepare_read() {
            let fd = guard.connection_fd();
            let mut fds = [PollFd::new(&fd, PollFlags::IN)];
            let ts = Timespec {
                tv_sec: left.as_secs() as i64,
                tv_nsec: left.subsec_nanos() as i64,
            };
            match poll(&mut fds, Some(&ts)) {
                Ok(n) if n > 0 => {
                    guard.read().map_err(|e| e.to_string())?;
                }
                Ok(_) => drop(guard),
                Err(e) => return Err(e.to_string()),
            }
        }
    }
}

/// Every monitor, painted at its logical place into one image covering
/// `layout`.
pub fn grab(layout: Rect) -> Result<ImageSurface, String> {
    let conn = Connection::connect_to_env().map_err(|e| e.to_string())?;
    let (globals, mut queue) = registry_queue_init::<State>(&conn).map_err(|e| e.to_string())?;
    let qh = queue.handle();
    let missing = |what: &str| format!("the desktop has no {what}");
    let shm: wl_shm::WlShm = globals
        .bind(&qh, 1..=1, ())
        .map_err(|_| missing("wl_shm"))?;
    let sources: sources::ExtOutputImageCaptureSourceManagerV1 = globals
        .bind(&qh, 1..=1, ())
        .map_err(|_| missing("ext-image-capture-source"))?;
    let copier: copier::ExtImageCopyCaptureManagerV1 = globals
        .bind(&qh, 1..=1, ())
        .map_err(|_| missing("ext-image-copy-capture"))?;
    let xdg: xdg_outputs::ZxdgOutputManagerV1 = globals
        .bind(&qh, 1..=3, ())
        .map_err(|_| missing("xdg-output"))?;

    let mut st = State::default();
    let outputs: Vec<wl_output::WlOutput> = globals
        .contents()
        .clone_list()
        .into_iter()
        .filter(|g| g.interface == "wl_output")
        .map(|g| {
            st.monitors.push(Monitor {
                transform_ok: true,
                ..Default::default()
            });
            globals
                .registry()
                .bind::<wl_output::WlOutput, _, _>(g.name, g.version.min(4), &qh, ())
        })
        .collect();
    if outputs.is_empty() {
        return Err("no monitors".into());
    }
    for (i, out) in outputs.iter().enumerate() {
        xdg.get_xdg_output(out, &qh, i);
    }
    let n = outputs.len();
    wait(&mut queue, &mut st, "reading monitor places", |s| {
        s.monitors.iter().all(|m| m.logical.is_some())
    })?;

    let sessions: Vec<_> = outputs
        .iter()
        .enumerate()
        .map(|(i, out)| {
            let src = sources.create_source(out, &qh, ());
            copier.create_session(&src, copier::Options::empty(), &qh, i)
        })
        .collect();
    wait(&mut queue, &mut st, "asking for buffer sizes", |s| {
        s.monitors.iter().all(|m| m.constraints_done || m.stopped)
    })?;

    // One shared-memory file per monitor, read back after the copy.
    let dir = std::env::var_os("XDG_RUNTIME_DIR")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    let mut files = Vec::with_capacity(n);
    for (i, sess) in sessions.iter().enumerate() {
        let m = &st.monitors[i];
        if m.stopped {
            return Err("the desktop stopped the capture".into());
        }
        let format = PREFERRED
            .into_iter()
            .find(|f| m.formats.contains(&u32::from(*f)))
            .ok_or_else(|| {
                let offered: Vec<String> = m.formats.iter().map(|f| fourcc(*f)).collect();
                format!("no 8-bit RGB format among {}", offered.join(" "))
            })?;
        super::grab::debug(&format!(
            "monitor {i}: {}x{} offered {}, using {}",
            m.buffer.0,
            m.buffer.1,
            m.formats
                .iter()
                .map(|f| fourcc(*f))
                .collect::<Vec<_>>()
                .join(" "),
            fourcc(format.into())
        ));
        let (w, h) = m.buffer;
        if w == 0 || h == 0 || w > 32768 || h > 32768 {
            return Err(format!("odd buffer size {w}x{h}"));
        }
        let stride = w * 4;
        let path = dir.join(format!("tack-grab-{}-{i}", std::process::id()));
        let file = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .create_new(true)
            .open(&path)
            .map_err(|e| e.to_string())?;
        let _ = std::fs::remove_file(&path);
        file.set_len((stride * h) as u64)
            .map_err(|e| e.to_string())?;
        let pool = shm.create_pool(file.as_fd(), (stride * h) as i32, &qh, ());
        let buffer = pool.create_buffer(0, w as i32, h as i32, stride as i32, format, &qh, ());
        let fr = sess.create_frame(&qh, i);
        fr.attach_buffer(&buffer);
        fr.damage_buffer(0, 0, w as i32, h as i32);
        fr.capture();
        files.push((file, format, w, h, stride, fr, buffer, pool));
    }
    wait(&mut queue, &mut st, "copying the screen", |s| {
        s.monitors.iter().all(|m| m.ready || m.failed.is_some())
    })?;
    if let Some(why) = st.monitors.iter().find_map(|m| m.failed.clone()) {
        return Err(format!("copy failed: {why}"));
    }
    if st.monitors.iter().any(|m| !m.transform_ok) {
        return Err("a rotated monitor".into());
    }

    // One image at the highest scale; each monitor painted at its place.
    let scale = st
        .monitors
        .iter()
        .map(|m| m.buffer.0 as f64 / m.logical.map_or(1.0, |r| r.w))
        .fold(1.0_f64, f64::max);
    let out = ImageSurface::create(
        Format::Rgb24,
        (layout.w * scale).round().max(1.0) as i32,
        (layout.h * scale).round().max(1.0) as i32,
    )
    .map_err(|e| e.to_string())?;
    let cr = Context::new(&out).map_err(|e| e.to_string())?;
    for (i, (file, format, w, h, stride, fr, buffer, pool)) in files.into_iter().enumerate() {
        let mut data = vec![0u8; (stride * h) as usize];
        file.read_exact_at(&mut data, 0)
            .map_err(|e| e.to_string())?;
        fr.destroy();
        buffer.destroy();
        pool.destroy();
        if is_bgr(format) {
            swap_red_blue(&mut data);
        }
        let fmt = if has_alpha(format) {
            Format::ARgb32
        } else {
            Format::Rgb24
        };
        let img = ImageSurface::create_for_data(data, fmt, w as i32, h as i32, stride as i32)
            .map_err(|e| e.to_string())?;
        let r = st.monitors[i].logical.expect("waited for it");
        cr.save().map_err(|e| e.to_string())?;
        cr.translate((r.x - layout.x) * scale, (r.y - layout.y) * scale);
        cr.scale(r.w * scale / w as f64, r.h * scale / h as f64);
        cr.set_source_surface(&img, 0.0, 0.0)
            .map_err(|e| e.to_string())?;
        cr.paint().map_err(|e| e.to_string())?;
        cr.restore().map_err(|e| e.to_string())?;
    }
    for s in sessions {
        s.destroy();
    }
    drop(cr);
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bgr_becomes_cairo_order() {
        let mut px = vec![10, 20, 30, 255, 1, 2, 3, 4];
        swap_red_blue(&mut px);
        assert_eq!(px, [30, 20, 10, 255, 3, 2, 1, 4]);
    }

    #[test]
    fn format_names() {
        assert_eq!(fourcc(1), "xrgb8888");
        assert_eq!(fourcc(wl_shm::Format::Xbgr8888.into()), "XB24");
        assert_eq!(fourcc(wl_shm::Format::Xrgb2101010.into()), "XR30");
        assert!(is_bgr(wl_shm::Format::Abgr8888) && has_alpha(wl_shm::Format::Abgr8888));
    }
}
