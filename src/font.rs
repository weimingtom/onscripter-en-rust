//! TrueType font loading and glyph rasterisation.
//!
//! SDL_ttf is replaced by `ab_glyph`; a [`Font`] is an immutable font face at a
//! fixed pixel size, shared through an `Arc`.

use crate::math::{argb, Rect};
use crate::surface::Surface;
use ab_glyph::{Font as _, FontVec, PxScale, ScaleFont};
use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Arc;

thread_local! {
    static CACHE: RefCell<HashMap<(String, i32), Arc<Font>>> = RefCell::new(HashMap::new());
}

/// A rasterised glyph plus the metrics needed to place it on a baseline.
#[derive(Clone, Debug)]
pub struct GlyphBitmap {
    pub surface: Surface,
    pub advance: i32,
    /// Offset of the bitmap's left edge from the pen position.
    pub bearing_x: i32,
    /// Offset of the bitmap's top edge from the baseline (negative = above).
    pub bearing_y: i32,
}

/// A font face scaled to a fixed pixel size.
pub struct Font {
    face: FontVec,
    size: f32,
    ascent: i32,
    descent: i32,
    height: i32,
    glyph_cache: RefCell<HashMap<char, Option<Arc<GlyphBitmap>>>>,
}

impl std::fmt::Debug for Font {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Font").field("size", &self.size).finish()
    }
}

impl Font {
    fn new(data: Vec<u8>, size: f32) -> Option<Font> {
        let face = FontVec::try_from_vec(data).ok()?;
        let scaled = face.as_scaled(PxScale::from(size));
        let ascent = scaled.ascent().round() as i32;
        let descent = scaled.descent().round() as i32;
        let height = (scaled.height()).round() as i32;
        Some(Font {
            face,
            size,
            ascent,
            descent,
            height,
            glyph_cache: RefCell::new(HashMap::new()),
        })
    }

    pub fn size(&self) -> f32 {
        self.size
    }

    pub fn ascent(&self) -> i32 {
        self.ascent
    }

    pub fn descent(&self) -> i32 {
        self.descent
    }

    pub fn height(&self) -> i32 {
        self.height
    }

    pub fn advance(&self, ch: char) -> i32 {
        let scaled = self.face.as_scaled(PxScale::from(self.size));
        let id = scaled.glyph_id(ch);
        scaled.h_advance(id).round() as i32
    }

    /// Rasterises a glyph into a small ARGB surface (white with coverage in
    /// the alpha channel).  Returns `None` for whitespace/unknown glyphs.
    pub fn glyph(&self, ch: char) -> Option<Arc<GlyphBitmap>> {
        if let Some(cached) = self.glyph_cache.borrow().get(&ch) {
            return cached.clone();
        }
        let bitmap = self.rasterize(ch).map(Arc::new);
        self.glyph_cache.borrow_mut().insert(ch, bitmap.clone());
        bitmap
    }

    fn rasterize(&self, ch: char) -> Option<GlyphBitmap> {
        let scale = PxScale::from(self.size);
        let scaled = self.face.as_scaled(scale);
        let id = scaled.glyph_id(ch);
        let advance = scaled.h_advance(id).round() as i32;
        let glyph = id.with_scale_and_position(scale, ab_glyph::point(0.0, 0.0));
        let outline = self.face.outline_glyph(glyph)?;
        let bounds = outline.px_bounds();
        // `draw` reports coordinates relative to the glyph's pixel bounds, so
        // the bitmap has no extra margin.
        let w = (bounds.width().ceil() as i32).max(1);
        let h = (bounds.height().ceil() as i32).max(1);
        if bounds.width() <= 0.0 || bounds.height() <= 0.0 {
            return Some(GlyphBitmap {
                surface: Surface::new(1, 1),
                advance,
                bearing_x: 0,
                bearing_y: 0,
            });
        }
        let mut surface = Surface::new(w, h);
        outline.draw(|x, y, c| {
            let px = x as i32;
            let py = y as i32;
            if px >= 0 && py >= 0 && px < surface.w && py < surface.h {
                let a = (c.clamp(0.0, 1.0) * 255.0).round() as u8;
                if a > 0 {
                    surface.set_pixel(px, py, argb(a, 255, 255, 255));
                }
            }
        });
        Some(GlyphBitmap {
            surface,
            advance,
            bearing_x: bounds.min.x.floor() as i32,
            bearing_y: bounds.min.y.floor() as i32,
        })
    }

    /// Draws a glyph onto `dst` at the given pen position and baseline.
    pub fn draw_glyph(
        &self,
        dst: &mut Surface,
        ch: char,
        pen_x: i32,
        baseline: i32,
        color: [u8; 3],
    ) {
        if let Some(g) = self.glyph(ch) {
            draw_glyph_bitmap(dst, &g, pen_x, baseline, color);
        }
    }
}

/// Blends a rasterised glyph onto a surface.  Useful for cached glyphs.
pub fn draw_glyph_bitmap(
    dst: &mut Surface,
    g: &GlyphBitmap,
    pen_x: i32,
    baseline: i32,
    color: [u8; 3],
) {
    let x = pen_x + g.bearing_x;
    let y = baseline + g.bearing_y;
    let rgb = ((color[0] as u32) << 16) | ((color[1] as u32) << 8) | color[2] as u32;
    for row in 0..g.surface.h {
        for col in 0..g.surface.w {
            let a = g.surface.pixel(col, row) >> 24;
            if a == 0 {
                continue;
            }
            let dx = x + col;
            let dy = y + row;
            if dx < dst.clip.x
                || dy < dst.clip.y
                || dx >= dst.clip.right()
                || dy >= dst.clip.bottom()
            {
                continue;
            }
            let p = dst.pixel(dx, dy);
            let da = p >> 24;
            if da == 0 {
                // Transparent destination: store the colour with the glyph's
                // coverage as alpha, so later compositing keeps it bright.
                dst.set_pixel(dx, dy, argb(a as u8, color[0], color[1], color[2]));
                continue;
            }
            // Straight-alpha source-over.
            let sa = a as i32;
            let da = da as i32;
            let out_a = sa + da * (255 - sa) / 255;
            if out_a == 0 {
                continue;
            }
            let mix = |s: u32, d: u32| -> u8 {
                let s = s as i32;
                let d = d as i32;
                ((s * sa + d * da * (255 - sa) / 255) / out_a).clamp(0, 255) as u8
            };
            let r = mix((rgb >> 16) & 0xff, (p >> 16) & 0xff);
            let gg = mix((rgb >> 8) & 0xff, (p >> 8) & 0xff);
            let b = mix(rgb & 0xff, p & 0xff);
            dst.set_pixel(dx, dy, argb(out_a as u8, r, gg, b));
        }
    }
}

/// Loads (and caches) a font from a filesystem path.
pub fn load_font(path: &[u8], size: i32) -> Option<Arc<Font>> {
    if size <= 0 {
        return None;
    }
    let path = crate::script_handler::bytes_to_string(path);
    CACHE.with(|cache| {
        if let Some(f) = cache.borrow().get(&(path.clone(), size)) {
            return Some(f.clone());
        }
        let data = std::fs::read(&path).ok()?;
        let font = Arc::new(Font::new(data, size as f32)?);
        cache.borrow_mut().insert((path, size), font.clone());
        Some(font)
    })
}

/// Loads a font from an in-memory TTF/OTF blob.
pub fn font_from_bytes(data: Vec<u8>, size: i32) -> Option<Arc<Font>> {
    if size <= 0 {
        return None;
    }
    Some(Arc::new(Font::new(data, size as f32)?))
}

/// Decodes a byte string into characters.
///
/// The English fork predominantly uses UTF-8; Japanese scripts are Shift-JIS.
/// Invalid UTF-8 falls back to Shift-JIS, matching the original engine's
/// language selection heuristics.
pub fn decode_text(bytes: &[u8]) -> Vec<char> {
    if let Ok(s) = std::str::from_utf8(bytes) {
        return s.chars().collect();
    }
    let (cow, _, _) = encoding_rs::SHIFT_JIS.decode(bytes);
    cow.chars().collect()
}

/// Returns the display width (in pixels) of a string at this font's size.
pub fn text_width(font: &Font, text: &[u8]) -> i32 {
    decode_text(text).into_iter().map(|c| font.advance(c)).sum()
}

/// Bounding box of a string rendered with the given font.
pub fn text_bounds(font: &Font, text: &[u8]) -> Rect {
    Rect::new(0, 0, text_width(font, text), font.height())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decode_ascii() {
        assert_eq!(decode_text(b"hello"), vec!['h', 'e', 'l', 'l', 'o']);
    }
}
