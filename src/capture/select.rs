//! The region selection on one monitor, in logical pixels of that monitor.
//! Pure geometry, so it is tested without a display: a press grabs a new
//! region, the inside (move), or edges (resize); drags follow the pointer;
//! arrows nudge.

/// A rectangle; x, y is the top-left corner.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

impl Rect {
    pub fn new(x: f64, y: f64, w: f64, h: f64) -> Rect {
        Rect { x, y, w, h }
    }

    /// The rectangle between two corners, in any order.
    pub fn from_corners(x1: f64, y1: f64, x2: f64, y2: f64) -> Rect {
        Rect::new(x1.min(x2), y1.min(y2), (x2 - x1).abs(), (y2 - y1).abs())
    }

    pub fn right(&self) -> f64 {
        self.x + self.w
    }

    pub fn bottom(&self) -> f64 {
        self.y + self.h
    }

    pub fn contains(&self, x: f64, y: f64) -> bool {
        x >= self.x && y >= self.y && x < self.right() && y < self.bottom()
    }

    pub fn area(&self) -> f64 {
        self.w * self.h
    }

    /// This rectangle moved by -dx, -dy (global to monitor coordinates).
    pub fn offset(&self, dx: f64, dy: f64) -> Rect {
        Rect::new(self.x - dx, self.y - dy, self.w, self.h)
    }
}

/// What a press took hold of.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Grab {
    /// Outside the selection: start a new one.
    New,
    /// Inside it: move it.
    Move,
    /// On an edge or corner: resize those edges.
    Resize {
        left: bool,
        right: bool,
        top: bool,
        bottom: bool,
    },
}

/// How close (pixels) to an edge counts as grabbing it.
pub const HANDLE: f64 = 8.0;
/// A press that moves less than this is a click, not a drag.
pub const DRAG_START: f64 = 3.0;

struct Press {
    grab: Grab,
    x: f64,
    y: f64,
    start: Option<Rect>,
}

pub struct Selection {
    /// The selection, whole pixels, inside the monitor. None before a drag.
    pub rect: Option<Rect>,
    width: f64,
    height: f64,
    press: Option<Press>,
    /// A press has moved far enough to be a drag.
    pub dragging: bool,
}

impl Selection {
    pub fn new(width: f64, height: f64) -> Selection {
        Selection {
            rect: None,
            width,
            height,
            press: None,
            dragging: false,
        }
    }

    pub fn resize_bounds(&mut self, width: f64, height: f64) {
        self.width = width;
        self.height = height;
    }

    pub fn clear(&mut self) {
        self.rect = None;
        self.press = None;
        self.dragging = false;
    }

    /// Clamped to the monitor and rounded to whole pixels; empty → None.
    pub fn set(&mut self, r: Rect) {
        let l = r.x.max(0.0).round();
        let t = r.y.max(0.0).round();
        let rr = r.right().min(self.width).round();
        let b = r.bottom().min(self.height).round();
        self.rect = (rr - l >= 1.0 && b - t >= 1.0).then(|| Rect::new(l, t, rr - l, b - t));
    }

    pub fn hit(&self, x: f64, y: f64) -> Grab {
        let Some(r) = self.rect else {
            return Grab::New;
        };
        let near_x = x >= r.x - HANDLE && x <= r.right() + HANDLE;
        let near_y = y >= r.y - HANDLE && y <= r.bottom() + HANDLE;
        if !near_x || !near_y {
            return Grab::New;
        }
        let left = (x - r.x).abs() <= HANDLE;
        let right = !left && (x - r.right()).abs() <= HANDLE;
        let top = (y - r.y).abs() <= HANDLE;
        let bottom = !top && (y - r.bottom()).abs() <= HANDLE;
        if left || right || top || bottom {
            Grab::Resize {
                left,
                right,
                top,
                bottom,
            }
        } else {
            Grab::Move
        }
    }

    pub fn press(&mut self, x: f64, y: f64) {
        self.press = Some(Press {
            grab: self.hit(x, y),
            x,
            y,
            start: self.rect,
        });
        self.dragging = false;
    }

    /// What the current press holds, if any.
    pub fn grabbed(&self) -> Option<Grab> {
        self.press.as_ref().map(|p| p.grab)
    }

    /// The pointer is at x, y with the button held.
    pub fn drag(&mut self, x: f64, y: f64) {
        let Some(p) = &self.press else {
            return;
        };
        let (dx, dy) = (x - p.x, y - p.y);
        if !self.dragging && dx.abs() < DRAG_START && dy.abs() < DRAG_START {
            return;
        }
        self.dragging = true;
        let (grab, px, py, start) = (p.grab, p.x, p.y, p.start);
        match (grab, start) {
            (Grab::New, _) | (_, None) => self.set(Rect::from_corners(px, py, x, y)),
            (Grab::Move, Some(s)) => {
                let nx = (s.x + dx).clamp(0.0, (self.width - s.w).max(0.0));
                let ny = (s.y + dy).clamp(0.0, (self.height - s.h).max(0.0));
                self.set(Rect::new(nx, ny, s.w, s.h));
            }
            (
                Grab::Resize {
                    left,
                    right,
                    top,
                    bottom,
                },
                Some(s),
            ) => {
                let (mut l, mut t, mut r, mut b) = (s.x, s.y, s.right(), s.bottom());
                if left {
                    l += dx;
                }
                if right {
                    r += dx;
                }
                if top {
                    t += dy;
                }
                if bottom {
                    b += dy;
                }
                // Dragging an edge past the other one flips the region.
                self.set(Rect::from_corners(l, t, r, b));
            }
        }
    }

    /// The button is up. True when the press never became a drag.
    pub fn release(&mut self) -> bool {
        let click = self.press.is_some() && !self.dragging;
        self.press = None;
        self.dragging = false;
        click
    }

    /// Selects the smallest rectangle under x, y. False when none is there.
    pub fn snap(&mut self, x: f64, y: f64, rects: &[Rect]) -> bool {
        match smallest_at(x, y, rects) {
            Some(r) => {
                self.set(r);
                self.rect.is_some()
            }
            None => false,
        }
    }

    /// Arrow keys: move by dx, dy, or with `grow` change the size.
    pub fn nudge(&mut self, dx: f64, dy: f64, grow: bool) {
        let Some(r) = self.rect else {
            return;
        };
        if grow {
            self.set(Rect::new(
                r.x,
                r.y,
                (r.w + dx).max(1.0),
                (r.h + dy).max(1.0),
            ));
        } else {
            let nx = (r.x + dx).clamp(0.0, (self.width - r.w).max(0.0));
            let ny = (r.y + dy).clamp(0.0, (self.height - r.h).max(0.0));
            self.set(Rect::new(nx, ny, r.w, r.h));
        }
    }
}

/// The smallest rectangle containing x, y: a window wins over the monitor.
pub fn smallest_at(x: f64, y: f64, rects: &[Rect]) -> Option<Rect> {
    rects
        .iter()
        .filter(|r| r.contains(x, y))
        .min_by(|a, b| a.area().total_cmp(&b.area()))
        .copied()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sel() -> Selection {
        Selection::new(1000.0, 800.0)
    }

    #[test]
    fn a_drag_makes_a_region_in_any_direction() {
        let mut s = sel();
        s.press(300.0, 200.0);
        s.drag(100.0, 50.0);
        assert!(!s.release());
        assert_eq!(s.rect, Some(Rect::new(100.0, 50.0, 200.0, 150.0)));
    }

    #[test]
    fn a_small_wobble_is_a_click() {
        let mut s = sel();
        s.press(10.0, 10.0);
        s.drag(12.0, 11.0);
        assert!(s.release());
        assert_eq!(s.rect, None);
    }

    #[test]
    fn the_region_stays_on_the_monitor() {
        let mut s = sel();
        s.press(900.0, 700.0);
        s.drag(1200.0, 900.0);
        s.release();
        assert_eq!(s.rect, Some(Rect::new(900.0, 700.0, 100.0, 100.0)));
    }

    #[test]
    fn inside_moves_and_stops_at_the_edge() {
        let mut s = sel();
        s.set(Rect::new(100.0, 100.0, 200.0, 100.0));
        assert_eq!(s.hit(200.0, 150.0), Grab::Move);
        s.press(200.0, 150.0);
        s.drag(1000.0, 160.0);
        s.release();
        assert_eq!(s.rect, Some(Rect::new(800.0, 110.0, 200.0, 100.0)));
    }

    #[test]
    fn edges_and_corners_resize() {
        let mut s = sel();
        s.set(Rect::new(100.0, 100.0, 200.0, 100.0));
        assert_eq!(
            s.hit(300.0, 200.0),
            Grab::Resize {
                left: false,
                right: true,
                top: false,
                bottom: true
            }
        );
        s.press(300.0, 200.0);
        s.drag(350.0, 260.0);
        s.release();
        assert_eq!(s.rect, Some(Rect::new(100.0, 100.0, 250.0, 160.0)));

        // The left edge only changes x and width, and flips past the right.
        s.press(100.0, 150.0);
        s.drag(400.0, 999.0);
        s.release();
        assert_eq!(s.rect, Some(Rect::new(350.0, 100.0, 50.0, 160.0)));
    }

    #[test]
    fn outside_starts_again() {
        let mut s = sel();
        s.set(Rect::new(100.0, 100.0, 50.0, 50.0));
        assert_eq!(s.hit(500.0, 500.0), Grab::New);
        s.press(500.0, 500.0);
        s.drag(520.0, 530.0);
        s.release();
        assert_eq!(s.rect, Some(Rect::new(500.0, 500.0, 20.0, 30.0)));
    }

    #[test]
    fn a_click_snaps_to_the_smallest_rect() {
        let mut s = sel();
        let rects = [
            Rect::new(0.0, 0.0, 1000.0, 800.0),
            Rect::new(50.0, 50.0, 400.0, 300.0),
        ];
        assert!(s.snap(60.0, 60.0, &rects));
        assert_eq!(s.rect, Some(rects[1]));
        assert!(s.snap(900.0, 700.0, &rects));
        assert_eq!(s.rect, Some(rects[0]));
        assert!(!sel().snap(5.0, 5.0, &[]));
    }

    #[test]
    fn arrows_move_and_grow() {
        let mut s = sel();
        s.set(Rect::new(10.0, 10.0, 20.0, 20.0));
        s.nudge(-1.0, 0.0, false);
        s.nudge(0.0, 10.0, true);
        assert_eq!(s.rect, Some(Rect::new(9.0, 10.0, 20.0, 30.0)));
        s.nudge(-100.0, 0.0, false);
        assert_eq!(s.rect.unwrap().x, 0.0);
        s.nudge(-100.0, 0.0, true);
        assert_eq!(s.rect.unwrap().w, 1.0);
    }
}
