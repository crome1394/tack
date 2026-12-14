//! Drawing on the region before it is captured: the editor's arrows,
//! numbers, text, blur, and the rest, on the frozen screen.
//!
//! One `Editor` holds the whole shot, so marks live in shot pixels like
//! they do in the editor. Each monitor's canvas maps its own logical
//! pixels onto the shot through the editor's view, and the result is the
//! editor's own export, cropped to the region.

use super::grab::Shot;
use super::select::Rect;
use crate::config::Settings;
use crate::editor::doc::{self, Doc, Rgba, Tool};
use crate::editor::state::Editor;
use gtk::cairo::{Context, ImageSurface};
use std::cell::{Cell, RefCell};

/// The tools offered over the region, in toolbar order. Select and Crop
/// stay in the editor: moving and resizing the region is the crop here.
pub const TOOLS: [Tool; 10] = [
    Tool::Arrow,
    Tool::Pen,
    Tool::Line,
    Tool::Rect,
    Tool::Ellipse,
    Tool::Marker,
    Tool::Text,
    Tool::Counter,
    Tool::Pixelate,
    Tool::Blur,
];

pub struct Marks {
    pub editor: RefCell<Editor>,
    /// The tool in use; None while the region is being adjusted.
    pub tool: Cell<Option<Tool>>,
    /// A drag that draws, not one that adjusts the region.
    pub drawing: Cell<bool>,
    pub palette: Vec<Rgba>,
    /// Shot pixels per logical pixel.
    scale: f64,
    /// Logical position of the shot's top-left corner.
    origin: (f64, f64),
}

impl Marks {
    pub fn new(shot: &Shot, settings: Settings) -> Marks {
        let palette = settings
            .palette
            .iter()
            .filter_map(|c| Rgba::parse(c))
            .collect();
        let mut editor = Editor::new(Doc::new(shot.surface.clone()), settings);
        editor.view.zoom = 1.0 / shot.scale;
        Marks {
            editor: RefCell::new(editor),
            tool: Cell::new(None),
            drawing: Cell::new(false),
            palette,
            scale: shot.scale,
            origin: shot.origin,
        }
    }

    /// Where the shot's corner sits on the monitor at `area`, in its
    /// logical pixels: screen = shot pixel / scale + offset.
    fn offset(&self, area: Rect) -> (f64, f64) {
        (self.origin.0 - area.x, self.origin.1 - area.y)
    }

    /// Points the editor at the monitor at `area`, before input there.
    pub fn aim(&self, area: Rect) {
        let (ox, oy) = self.offset(area);
        let mut e = self.editor.borrow_mut();
        e.view.ox = ox;
        e.view.oy = oy;
    }

    /// Anything to draw: marks, a shape being drawn, or text being typed.
    pub fn any(&self) -> bool {
        let e = self.editor.borrow();
        !e.doc.items.is_empty() || e.active.is_some() || e.editing_text()
    }

    /// Draws the marks on the canvas of the monitor at `area`.
    pub fn draw(&self, cr: &Context, area: Rect) {
        let (ox, oy) = self.offset(area);
        cr.translate(ox, oy);
        cr.scale(1.0 / self.scale, 1.0 / self.scale);
        self.editor.borrow().draw_marks(cr);
    }

    /// The region (global logical pixels) in shot pixels, rounded like
    /// `Shot::crop` so a marked and an unmarked capture are the same size.
    fn shot_rect(&self, r: Rect) -> doc::Rect {
        let s = self.scale;
        doc::Rect {
            x: ((r.x - self.origin.0) * s).round(),
            y: ((r.y - self.origin.1) * s).round(),
            w: (r.w * s).round().max(1.0),
            h: (r.h * s).round().max(1.0),
        }
    }

    /// The region with its marks, or None when nothing was drawn.
    pub fn export(&self, r: Rect) -> Option<Result<ImageSurface, String>> {
        let mut e = self.editor.borrow_mut();
        e.finish_text();
        if e.doc.items.is_empty() {
            return None;
        }
        e.doc.crop = Some(self.shot_rect(r));
        Some(e.export())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cli::Cli;
    use clap::Parser;
    use gtk::cairo::Format;

    fn marks(scale: f64, origin: (f64, f64)) -> Marks {
        let w = (400.0 * scale) as i32;
        let h = (200.0 * scale) as i32;
        let shot = Shot {
            surface: ImageSurface::create(Format::Rgb24, w, h).unwrap(),
            scale,
            origin,
        };
        let settings = Settings::load(&Cli::parse_from([
            "tack",
            "-f",
            "x.png",
            "-c",
            "/nonexistent",
        ]));
        Marks::new(&shot, settings)
    }

    #[test]
    fn nothing_drawn_exports_nothing() {
        let m = marks(1.0, (0.0, 0.0));
        assert!(m.export(Rect::new(10.0, 10.0, 50.0, 40.0)).is_none());
    }

    #[test]
    fn a_mark_lands_in_shot_pixels_and_the_export_is_the_region() {
        // Two monitors side by side, at 2x; draw on the right one.
        let m = marks(2.0, (0.0, 0.0));
        let right = Rect::new(200.0, 0.0, 200.0, 200.0);
        m.aim(right);
        {
            let mut e = m.editor.borrow_mut();
            e.set_tool(Tool::Rect);
            e.press(10.0, 10.0);
            e.release(60.0, 40.0, false);
            let doc::Shape::Rect { a, b, .. } = &e.doc.items[0].shape else {
                panic!("a rectangle");
            };
            // Logical (210, 10) on the desktop is shot pixel (420, 20).
            assert_eq!((a.x, a.y, b.x, b.y), (420.0, 20.0, 520.0, 80.0));
        }
        let out = m
            .export(Rect::new(205.0, 5.0, 100.0, 50.0))
            .unwrap()
            .unwrap();
        assert_eq!((out.width(), out.height()), (200, 100));
    }
}
