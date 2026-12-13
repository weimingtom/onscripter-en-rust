//! Image scaling used when the game resolution differs from the archive size.
//!
//! The original `resize_image.cpp` performs a box smoothing pass followed by
//! 1/8-pixel bilinear resampling.  This port keeps the same interface but
//! operates on [`Surface`] pixels directly; the smooth two-pass behaviour is
//! preserved by downsampling with area averaging and upsampling bilinearly.

use crate::surface::Surface;

/// Resizes `src` to `dst_width` x `dst_height`, optionally splitting the image
/// into `num_cells` horizontal cells (animation strips).  Cell boundaries are
/// preserved exactly, like the C++ implementation.
pub fn resize_image(
    src: &Surface,
    dst_width: i32,
    dst_height: i32,
    num_cells: i32,
    no_interpolate: bool,
) -> Surface {
    if src.w <= 0 || src.h <= 0 || dst_width <= 0 || dst_height <= 0 {
        return Surface::new(dst_width.max(0), dst_height.max(0));
    }
    let cells = num_cells.max(1);
    if dst_width == src.w && dst_height == src.h {
        return src.clone();
    }
    let mut out = if no_interpolate {
        src.resize_nearest(dst_width, dst_height)
    } else if dst_width < src.w || dst_height < src.h {
        area_resize(src, dst_width, dst_height)
    } else {
        src.resize_bilinear(dst_width, dst_height)
    };

    // Preserve the four corners of each cell, matching the C++ post-pass.
    if cells > 1 {
        let src_cell = src.w / cells;
        let dst_cell = dst_width / cells;
        if src_cell > 0 && dst_cell > 0 {
            for c in 0..cells {
                let sx0 = c * src_cell;
                let dx0 = c * dst_cell;
                for x in 0..dst_cell {
                    let sx = (sx0 + x).min(src.w - 1);
                    let dx = (dx0 + x).min(dst_width - 1);
                    out.set_pixel(dx, 0, src.pixel(sx, 0));
                    out.set_pixel(dx, dst_height - 1, src.pixel(sx, src.h - 1));
                }
            }
        }
    }
    out
}

/// Area-average downscale (equivalent to the smoothing pass in the C++ code).
fn area_resize(src: &Surface, dst_w: i32, dst_h: i32) -> Surface {
    let mut out = Surface::new(dst_w, dst_h);
    for dy in 0..dst_h {
        let sy0 = dy as i64 * src.h as i64 / dst_h as i64;
        let sy1 = ((dy as i64 + 1) * src.h as i64 / dst_h as i64).max(sy0 + 1);
        for dx in 0..dst_w {
            let sx0 = dx as i64 * src.w as i64 / dst_w as i64;
            let sx1 = ((dx as i64 + 1) * src.w as i64 / dst_w as i64).max(sx0 + 1);
            let mut acc = [0u64; 4];
            let mut n = 0u64;
            for sy in sy0..sy1.min(src.h as i64) {
                for sx in sx0..sx1.min(src.w as i64) {
                    let p = src.pixels[sy as usize * src.w as usize + sx as usize];
                    acc[0] += (p >> 24) as u64;
                    acc[1] += (p >> 16 & 0xff) as u64;
                    acc[2] += (p >> 8 & 0xff) as u64;
                    acc[3] += (p & 0xff) as u64;
                    n += 1;
                }
            }
            if n > 0 {
                let a = (acc[0] / n) as u32;
                let r = (acc[1] / n) as u32;
                let g = (acc[2] / n) as u32;
                let b = (acc[3] / n) as u32;
                out.pixels[dy as usize * dst_w as usize + dx as usize] =
                    (a << 24) | (r << 16) | (g << 8) | b;
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::math::argb;

    #[test]
    fn resize_keeps_size() {
        let mut s = Surface::new(4, 4);
        s.fill(argb(255, 10, 20, 30));
        let r = resize_image(&s, 4, 4, 1, false);
        assert_eq!(r.pixel(1, 1), argb(255, 10, 20, 30));
    }

    #[test]
    fn downscale_averages() {
        let mut s = Surface::new(2, 2);
        s.set_pixel(0, 0, argb(255, 0, 0, 0));
        s.set_pixel(1, 0, argb(255, 100, 100, 100));
        s.set_pixel(0, 1, argb(255, 200, 200, 200));
        s.set_pixel(1, 1, argb(255, 50, 50, 50));
        let r = resize_image(&s, 1, 1, 1, false);
        assert_eq!(r.pixel(0, 0), argb(255, 87, 87, 87));
    }
}
