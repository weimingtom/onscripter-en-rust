//! Small geometry/colour helpers shared by the renderer and the engine.
//!
//! The C++ engine uses `SDL_Rect` everywhere; [`Rect`] is the equivalent.
//! Pixels are stored as `0xAARRGGBB`, matching the 32bpp surfaces of the
//! original SDL build.

/// A rectangle in surface coordinates (`x`, `y`, width, height).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl Rect {
    pub const ZERO: Rect = Rect {
        x: 0,
        y: 0,
        w: 0,
        h: 0,
    };

    #[inline]
    pub const fn new(x: i32, y: i32, w: i32, h: i32) -> Self {
        Rect { x, y, w, h }
    }

    #[inline]
    pub const fn from_size(w: i32, h: i32) -> Self {
        Rect { x: 0, y: 0, w, h }
    }

    #[inline]
    pub const fn right(&self) -> i32 {
        self.x + self.w
    }

    #[inline]
    pub const fn bottom(&self) -> i32 {
        self.y + self.h
    }

    #[inline]
    pub const fn is_empty(&self) -> bool {
        self.w <= 0 || self.h <= 0
    }

    #[inline]
    pub const fn contains_point(&self, x: i32, y: i32) -> bool {
        x >= self.x && x < self.right() && y >= self.y && y < self.bottom()
    }

    /// Intersection of two rectangles; `None` when they do not overlap.
    pub fn intersect(&self, other: &Rect) -> Option<Rect> {
        let x0 = self.x.max(other.x);
        let y0 = self.y.max(other.y);
        let x1 = self.right().min(other.right());
        let y1 = self.bottom().min(other.bottom());
        if x1 <= x0 || y1 <= y0 {
            None
        } else {
            Some(Rect::new(x0, y0, x1 - x0, y1 - y0))
        }
    }

    /// Intersects in place. Returns `false` if the result is empty.
    pub fn clip_to(&mut self, other: &Rect) -> bool {
        match self.intersect(other) {
            Some(r) => {
                *self = r;
                true
            }
            None => {
                *self = Rect::new(self.x, self.y, 0, 0);
                false
            }
        }
    }

    /// Clips the rectangle to a surface of `w` x `h` pixels.
    pub fn clip_to_surface(&mut self, w: i32, h: i32) -> bool {
        self.clip_to(&Rect::new(0, 0, w, h))
    }

    #[inline]
    pub fn offset(&self, dx: i32, dy: i32) -> Rect {
        Rect::new(self.x + dx, self.y + dy, self.w, self.h)
    }

    #[inline]
    pub fn with_size(&self, w: i32, h: i32) -> Rect {
        Rect::new(self.x, self.y, w, h)
    }

    pub fn union(&self, other: &Rect) -> Rect {
        if self.is_empty() {
            return *other;
        }
        if other.is_empty() {
            return *self;
        }
        let x0 = self.x.min(other.x);
        let y0 = self.y.min(other.y);
        let x1 = self.right().max(other.right());
        let y1 = self.bottom().max(other.bottom());
        Rect::new(x0, y0, x1 - x0, y1 - y0)
    }
}

/// RGB colour triple as used by `uchar3` in the original engine.
pub type Color = [u8; 3];

#[inline]
pub const fn argb(a: u8, r: u8, g: u8, b: u8) -> u32 {
    ((a as u32) << 24) | ((r as u32) << 16) | ((g as u32) << 8) | b as u32
}

#[inline]
pub const fn rgb(r: u8, g: u8, b: u8) -> u32 {
    argb(0xff, r, g, b)
}

#[inline]
pub const fn color3_to_rgb(c: Color) -> u32 {
    rgb(c[0], c[1], c[2])
}

#[inline]
pub const fn pixel_a(p: u32) -> u8 {
    (p >> 24) as u8
}

#[inline]
pub const fn pixel_r(p: u32) -> u8 {
    (p >> 16) as u8
}

#[inline]
pub const fn pixel_g(p: u32) -> u8 {
    (p >> 8) as u8
}

#[inline]
pub const fn pixel_b(p: u32) -> u8 {
    p as u8
}

#[inline]
pub const fn with_alpha(p: u32, a: u8) -> u32 {
    (p & 0x00ff_ffff) | ((a as u32) << 24)
}

/// Blend `src` over `dst` with an 8-bit alpha (0 = transparent, 255 = opaque).
#[inline]
pub fn blend_argb(src: u32, dst: u32, alpha: u32) -> u32 {
    if alpha == 0 {
        return dst;
    }
    if alpha >= 255 {
        return src | 0xff00_0000;
    }
    let inv = 255 - alpha;
    let r = ((src >> 16 & 0xff) * alpha + (dst >> 16 & 0xff) * inv) / 255;
    let g = ((src >> 8 & 0xff) * alpha + (dst >> 8 & 0xff) * inv) / 255;
    let b = ((src & 0xff) * alpha + (dst & 0xff) * inv) / 255;
    let a = ((src >> 24 & 0xff) * alpha + (dst >> 24 & 0xff) * inv) / 255;
    0xff00_0000 | (r << 16) | (g << 8) | b | ((a & 0xff) << 24)
}

/// Interpolate two colours; `a` in 0..=256 (the original engine uses 256 for
/// fully saturated blends).
#[inline]
pub fn blend_color(src: Color, dst: Color, a: i32) -> Color {
    let a = a.clamp(0, 256) as i64;
    let inv = 256 - a;
    [
        ((src[0] as i64 * a + dst[0] as i64 * inv) >> 8) as u8,
        ((src[1] as i64 * a + dst[1] as i64 * inv) >> 8) as u8,
        ((src[2] as i64 * a + dst[2] as i64 * inv) >> 8) as u8,
    ]
}

#[inline]
pub fn clamp_i32(v: i32, lo: i32, hi: i32) -> i32 {
    v.clamp(lo, hi)
}

/// Integer division rounding towards positive infinity, used by the scaling
/// code (`ExpandPos`).
#[inline]
pub fn scale_pos(val: i32, ratio1: i32, ratio2: i32) -> i32 {
    if ratio2 == 0 {
        return val;
    }
    ((val as f32) * (ratio1 as f32) / (ratio2 as f32) + 0.5) as i32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rect_intersection() {
        let a = Rect::new(0, 0, 10, 10);
        let b = Rect::new(5, 5, 10, 10);
        assert_eq!(a.intersect(&b), Some(Rect::new(5, 5, 5, 5)));
        assert_eq!(a.intersect(&Rect::new(20, 20, 1, 1)), None);
    }

    #[test]
    fn blending() {
        assert_eq!(blend_argb(0x00ff_0000, 0x0000_00ff, 255), 0xffff_0000);
        assert_eq!(blend_argb(0x00ff_0000, 0x0000_00ff, 0), 0x0000_00ff);
    }
}
