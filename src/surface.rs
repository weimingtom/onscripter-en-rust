//! A small software 32bpp ARGB surface.
//!
//! ONScripter renders everything into SDL software surfaces; this module is the
//! Rust replacement.  Pixels are `0xAARRGGBB`, rows are stored top-to-bottom
//! without padding.

use crate::math::{argb, blend_argb, Rect};
use std::io;
use std::path::Path;

/// An owned software surface.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Surface {
    pub w: i32,
    pub h: i32,
    pub pixels: Vec<u32>,
    /// Active clipping rectangle. Drawing operations honour it, like
    /// `SDL_SetClipRect` does in SDL 1.2.
    pub clip: Rect,
}

impl Surface {
    /// Creates a fully transparent surface.
    pub fn new(w: i32, h: i32) -> Surface {
        let w = w.max(0);
        let h = h.max(0);
        Surface {
            w,
            h,
            pixels: vec![0; (w as usize).saturating_mul(h as usize)],
            clip: Rect::new(0, 0, w, h),
        }
    }

    /// Creates a surface filled with a single pixel value.
    pub fn filled(w: i32, h: i32, color: u32) -> Surface {
        let mut s = Surface::new(w, h);
        s.pixels.fill(color);
        s
    }

    /// Creates an opaque black surface.
    pub fn black(w: i32, h: i32) -> Surface {
        Surface::filled(w, h, argb(255, 0, 0, 0))
    }

    /// Builds a surface from tightly packed RGBA8 bytes.
    pub fn from_rgba8(w: i32, h: i32, data: &[u8]) -> Option<Surface> {
        let n = (w as usize).checked_mul(h as usize)?;
        if data.len() < n.checked_mul(4)? {
            return None;
        }
        let mut pixels = Vec::with_capacity(n);
        for c in data.chunks_exact(4).take(n) {
            pixels.push(argb(c[3], c[0], c[1], c[2]));
        }
        Some(Surface {
            w,
            h,
            pixels,
            clip: Rect::new(0, 0, w, h),
        })
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.w <= 0 || self.h <= 0
    }

    #[inline]
    pub fn len(&self) -> usize {
        self.pixels.len()
    }

    #[inline]
    pub fn index(&self, x: i32, y: i32) -> Option<usize> {
        if x < 0 || y < 0 || x >= self.w || y >= self.h {
            None
        } else {
            Some(y as usize * self.w as usize + x as usize)
        }
    }

    #[inline]
    pub fn pixel(&self, x: i32, y: i32) -> u32 {
        match self.index(x, y) {
            Some(i) => self.pixels[i],
            None => 0,
        }
    }

    #[inline]
    pub fn set_pixel(&mut self, x: i32, y: i32, color: u32) {
        if let Some(i) = self.index(x, y) {
            self.pixels[i] = color;
        }
    }

    #[inline]
    pub fn set_clip(&mut self, rect: Rect) {
        let mut r = rect;
        r.clip_to_surface(self.w, self.h);
        self.clip = r;
    }

    #[inline]
    pub fn reset_clip(&mut self) {
        self.clip = Rect::new(0, 0, self.w, self.h);
    }

    /// Fills the whole surface (clipped to its bounds).
    pub fn fill(&mut self, color: u32) {
        self.pixels.fill(color);
    }

    /// Fills an axis-aligned rectangle, honouring the surface clip.
    pub fn fill_rect(&mut self, rect: Rect, color: u32) {
        let mut r = rect;
        if !r.clip_to(&self.clip) {
            return;
        }
        for y in r.y..r.bottom() {
            let start = y as usize * self.w as usize + r.x as usize;
            let end = start + r.w as usize;
            self.pixels[start..end].fill(color);
        }
    }

    /// Alpha-fills a rectangle (source alpha is multiplied by `alpha` / 255).
    pub fn fill_rect_alpha(&mut self, rect: Rect, color: u32, alpha: u8) {
        let mut r = rect;
        if !r.clip_to(&self.clip) {
            return;
        }
        let a = ((color >> 24 & 0xff) * alpha as u32) / 255;
        let src = color & 0x00ff_ffff;
        if a == 0 {
            return;
        }
        if a == 255 {
            for y in r.y..r.bottom() {
                let start = y as usize * self.w as usize + r.x as usize;
                let end = start + r.w as usize;
                self.pixels[start..end].fill(src);
            }
            return;
        }
        for y in r.y..r.bottom() {
            let start = y as usize * self.w as usize + r.x as usize;
            for px in &mut self.pixels[start..start + r.w as usize] {
                *px = blend_argb(src, *px, a);
            }
        }
    }

    /// Copies a rectangle from `src` (including alpha), no scaling.
    pub fn blit_from(&mut self, src: &Surface, src_rect: Rect, dst_x: i32, dst_y: i32) {
        let mut r = src_rect;
        if r.x < 0 {
            r.w += r.x;
            r.x = 0;
        }
        if r.y < 0 {
            r.h += r.y;
            r.y = 0;
        }
        if r.right() > src.w {
            r.w = src.w - r.x;
        }
        if r.bottom() > src.h {
            r.h = src.h - r.y;
        }
        if r.is_empty() {
            return;
        }
        let mut dst = Rect::new(dst_x, dst_y, r.w, r.h);
        if !dst.clip_to(&self.clip) {
            return;
        }
        let dx = dst.x - dst_x;
        let dy = dst.y - dst_y;
        for row in 0..dst.h {
            let s = (r.y + dy + row) as usize * src.w as usize + (r.x + dx) as usize;
            let d = (dst.y + row) as usize * self.w as usize + dst.x as usize;
            let n = dst.w as usize;
            self.pixels[d..d + n].copy_from_slice(&src.pixels[s..s + n]);
        }
    }

    /// Blits the whole source surface at `(x, y)`.
    pub fn blit(&mut self, src: &Surface, x: i32, y: i32) {
        self.blit_from(src, Rect::new(0, 0, src.w, src.h), x, y);
    }

    /// Blits `src` treating `key` as transparent.
    pub fn blit_colorkey(
        &mut self,
        src: &Surface,
        src_rect: Rect,
        dst_x: i32,
        dst_y: i32,
        key: u32,
    ) {
        let mut r = src_rect;
        let mut dst = Rect::new(dst_x, dst_y, r.w, r.h);
        if !dst.clip_to(&self.clip) || !r.clip_to_surface(src.w, src.h) {
            return;
        }
        let dx = dst.x - dst_x;
        let dy = dst.y - dst_y;
        for row in 0..dst.h {
            let sy = r.y + dy + row;
            let dyi = dst.y + row;
            for col in 0..dst.w {
                let sx = r.x + dx + col;
                let p = src.pixels[sy as usize * src.w as usize + sx as usize];
                if (p & 0x00ff_ffff) != (key & 0x00ff_ffff) {
                    self.pixels[dyi as usize * self.w as usize + (dst.x + col) as usize] = p;
                }
            }
        }
    }

    /// Alpha-blends a source rectangle onto this surface.
    ///
    /// If `alpha_buf` is supplied it must cover the source surface at
    /// `src_rect`'s origin (one byte per pixel, stride = src.w); otherwise the
    /// source pixel's alpha channel is used.  `alpha` is a 0..=256 multiplier
    /// like the original `AnimationInfo::blendOnSurface`.
    pub fn blend_from(
        &mut self,
        src: &Surface,
        src_rect: Rect,
        dst_x: i32,
        dst_y: i32,
        clip: Option<Rect>,
        alpha: i32,
        alpha_buf: Option<&[u8]>,
    ) {
        let clip = clip.unwrap_or(self.clip);
        let mut dst = Rect::new(dst_x, dst_y, src_rect.w, src_rect.h);
        if !dst.clip_to(&clip) || !dst.clip_to_surface(self.w, self.h) {
            return;
        }
        let dx = dst.x - dst_x;
        let dy = dst.y - dst_y;
        let alpha = alpha.clamp(0, 256);
        for row in 0..dst.h {
            let sy = src_rect.y + dy + row;
            if sy < 0 || sy >= src.h {
                continue;
            }
            let dyi = dst.y + row;
            for col in 0..dst.w {
                let sx = src_rect.x + dx + col;
                if sx < 0 || sx >= src.w {
                    continue;
                }
                let si = sy as usize * src.w as usize + sx as usize;
                let sp = src.pixels[si];
                let mut a = match alpha_buf {
                    Some(buf) => buf.get(si).copied().unwrap_or(0) as i32,
                    None => (sp >> 24) as i32,
                };
                a = (a * alpha) >> 8;
                if a <= 0 {
                    continue;
                }
                let di = dyi as usize * self.w as usize + (dst.x + col) as usize;
                self.pixels[di] = blend_argb(sp, self.pixels[di], a as u32);
            }
        }
    }

    /// Blends a whole surface at `(x, y)`.
    pub fn blend(&mut self, src: &Surface, x: i32, y: i32, alpha: i32) {
        self.blend_from(src, Rect::new(0, 0, src.w, src.h), x, y, None, alpha, None);
    }

    /// Nearest-neighbour resize.
    pub fn resize_nearest(&self, w: i32, h: i32) -> Surface {
        if w <= 0 || h <= 0 {
            return Surface::new(w.max(0), h.max(0));
        }
        let mut out = Surface::new(w, h);
        for y in 0..h {
            let sy = (y as i64 * self.h as i64 / h as i64) as i32;
            for x in 0..w {
                let sx = (x as i64 * self.w as i64 / w as i64) as i32;
                out.pixels[y as usize * w as usize + x as usize] = self.pixel(sx, sy);
            }
        }
        out
    }

    /// Bilinear resize, used for scaling art to the window.
    pub fn resize_bilinear(&self, w: i32, h: i32) -> Surface {
        if w <= 0 || h <= 0 || self.w <= 0 || self.h <= 0 {
            return Surface::new(w.max(0), h.max(0));
        }
        if w == self.w && h == self.h {
            return self.clone();
        }
        let mut out = Surface::new(w, h);
        let sx_scale = (self.w as f32) / (w as f32);
        let sy_scale = (self.h as f32) / (h as f32);
        for y in 0..h {
            let fy = ((y as f32 + 0.5) * sy_scale - 0.5).max(0.0);
            let y0 = fy.floor() as i32;
            let y1 = (y0 + 1).min(self.h - 1);
            let ty = fy - y0 as f32;
            for x in 0..w {
                let fx = ((x as f32 + 0.5) * sx_scale - 0.5).max(0.0);
                let x0 = fx.floor() as i32;
                let x1 = (x0 + 1).min(self.w - 1);
                let tx = fx - x0 as f32;
                let p00 = self.pixel(x0, y0);
                let p10 = self.pixel(x1, y0);
                let p01 = self.pixel(x0, y1);
                let p11 = self.pixel(x1, y1);
                let mut c = [0u8; 4];
                for k in 0..4 {
                    let sh = 24 - k * 8;
                    let a = ((p00 >> sh) & 0xff) as f32;
                    let b = ((p10 >> sh) & 0xff) as f32;
                    let d = ((p01 >> sh) & 0xff) as f32;
                    let e = ((p11 >> sh) & 0xff) as f32;
                    let top = a + (b - a) * tx;
                    let bot = d + (e - d) * tx;
                    c[k] = (top + (bot - top) * ty).round().clamp(0.0, 255.0) as u8;
                }
                out.pixels[y as usize * w as usize + x as usize] = argb(c[0], c[1], c[2], c[3]);
            }
        }
        out
    }

    /// Returns tightly packed RGBA8 bytes.
    pub fn to_rgba8(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(self.pixels.len() * 4);
        for p in &self.pixels {
            out.push((p >> 16) as u8);
            out.push((p >> 8) as u8);
            out.push(*p as u8);
            out.push((p >> 24) as u8);
        }
        out
    }

    /// Writes a 32bpp BMP (the format used by `savescreenshot`).
    pub fn save_bmp(&self, path: &Path) -> io::Result<()> {
        use std::io::Write;
        let w = self.w.max(0) as u32;
        let h = self.h.max(0) as u32;
        let row_bytes = w * 4;
        let image_size = row_bytes
            .checked_mul(h)
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "surface too large"))?;
        let file_size = 14 + 40 + image_size;
        let mut f = std::fs::File::create(path)?;
        let mut header = Vec::with_capacity(54);
        header.extend_from_slice(b"BM");
        header.extend_from_slice(&file_size.to_le_bytes());
        header.extend_from_slice(&[0u8; 4]);
        header.extend_from_slice(&54u32.to_le_bytes());
        header.extend_from_slice(&40u32.to_le_bytes());
        header.extend_from_slice(&(w as i32).to_le_bytes());
        header.extend_from_slice(&(h as i32).to_le_bytes());
        header.extend_from_slice(&1u16.to_le_bytes());
        header.extend_from_slice(&32u16.to_le_bytes());
        header.extend_from_slice(&0u32.to_le_bytes());
        header.extend_from_slice(&image_size.to_le_bytes());
        header.extend_from_slice(&[0u8; 16]);
        f.write_all(&header)?;
        let mut row = Vec::with_capacity(row_bytes as usize);
        for y in (0..h).rev() {
            row.clear();
            for x in 0..w {
                let p = self.pixels[(y * w + x) as usize];
                // BMP 32bpp BI_RGB stores BGRA.
                row.extend_from_slice(&[p as u8, (p >> 8) as u8, (p >> 16) as u8, (p >> 24) as u8]);
            }
            f.write_all(&row)?;
        }
        Ok(())
    }

    /// Multiplies the RGB channels of a rectangle by `(color + 1) / 256`,
    /// which is how ONScripter tints a transparent text window.
    pub fn multiply_rect(&mut self, rect: Rect, color: [u8; 3]) {
        let mut r = rect;
        if !r.clip_to(&self.clip) {
            return;
        }
        for y in r.y..r.bottom() {
            for x in r.x..r.right() {
                let i = y as usize * self.w as usize + x as usize;
                let p = self.pixels[i];
                let cr = ((p >> 16) & 0xff) * (color[0] as u32 + 1) >> 8;
                let cg = ((p >> 8) & 0xff) * (color[1] as u32 + 1) >> 8;
                let cb = (p & 0xff) * (color[2] as u32 + 1) >> 8;
                self.pixels[i] = (p & 0xff00_0000) | (cr << 16) | (cg << 8) | cb;
            }
        }
    }

    /// Draws a 1px rectangle outline.
    pub fn draw_rect(&mut self, rect: Rect, color: u32) {
        if rect.w <= 0 || rect.h <= 0 {
            return;
        }
        self.fill_rect(Rect::new(rect.x, rect.y, rect.w, 1), color);
        self.fill_rect(Rect::new(rect.x, rect.bottom() - 1, rect.w, 1), color);
        self.fill_rect(Rect::new(rect.x, rect.y, 1, rect.h), color);
        self.fill_rect(Rect::new(rect.right() - 1, rect.y, 1, rect.h), color);
    }
}
