//! Bookkeeping for the screen region that must be redrawn.

use crate::math::Rect;

#[derive(Clone, Debug, Default)]
pub struct DirtyRect {
    pub screen_width: i32,
    pub screen_height: i32,
    pub bounding_box: Rect,
}

impl DirtyRect {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn set_dimension(&mut self, w: i32, h: i32) {
        self.screen_width = w;
        self.screen_height = h;
    }

    /// Adds a rectangle to the dirty region, clipping it to the screen.
    ///
    /// Mirrors `DirtyRect::add`: rectangles that lie completely outside are
    /// ignored, otherwise the result is the bounding box of all added rects.
    pub fn add(&mut self, src: Rect) {
        if src.w == 0 || src.h == 0 {
            return;
        }
        let mut src = src;
        if src.x < 0 {
            if src.w < -src.x {
                return;
            }
            src.w += src.x;
            src.x = 0;
        }
        if src.y < 0 {
            if src.h < -src.y {
                return;
            }
            src.h += src.y;
            src.y = 0;
        }
        if src.x >= self.screen_width || src.y >= self.screen_height {
            return;
        }
        if src.right() >= self.screen_width {
            src.w = self.screen_width - src.x;
        }
        if src.bottom() >= self.screen_height {
            src.h = self.screen_height - src.y;
        }
        self.bounding_box = calc_bounding_box(self.bounding_box, src);
    }

    pub fn clear(&mut self) {
        self.bounding_box.w = 0;
        self.bounding_box.h = 0;
    }

    pub fn fill(&mut self, w: i32, h: i32) {
        self.bounding_box = Rect::new(0, 0, w, h);
    }
}

fn calc_bounding_box(src1: Rect, src2: Rect) -> Rect {
    if src2.w == 0 || src2.h == 0 {
        return src1;
    }
    if src1.w == 0 || src1.h == 0 {
        return src2;
    }
    let mut out = src1;
    if out.x > src2.x {
        out.w += out.x - src2.x;
        out.x = src2.x;
    }
    if out.y > src2.y {
        out.h += out.y - src2.y;
        out.y = src2.y;
    }
    if out.right() < src2.right() {
        out.w = src2.right() - out.x;
    }
    if out.bottom() < src2.bottom() {
        out.h = src2.bottom() - out.y;
    }
    out
}
