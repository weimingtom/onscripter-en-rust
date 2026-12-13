//! General image/sprite storage (port of `AnimationInfo`).
//!
//! An `AnimationInfo` owns an optional 32bpp [`Surface`] plus the metadata used
//! by sprites, backgrounds, text and buttons: animation cells, transparency
//! mode, affine transform and blend mode.

use crate::math::{argb, blend_argb, Color, Rect};
use crate::resize_image::resize_image;
use crate::surface::Surface;

pub const TRANS_ALPHA: i32 = 1;
pub const TRANS_TOPLEFT: i32 = 2;
pub const TRANS_COPY: i32 = 3;
pub const TRANS_STRING: i32 = 4;
pub const TRANS_DIRECT: i32 = 5;
pub const TRANS_PALLETTE: i32 = 6;
pub const TRANS_TOPRIGHT: i32 = 7;
pub const TRANS_MASK: i32 = 8;
pub const TRANS_LAYER: i32 = 9;

pub const BLEND_NORMAL: i32 = 0;
pub const BLEND_ADD: i32 = 1;
pub const BLEND_SUB: i32 = 2;

pub const TRANSBTN_CUTOFF: u8 = 15;
const MEDGRAY: u32 = 0x0088_8888;

#[derive(Clone, Debug)]
pub struct AnimationInfo {
    /// The image needs to be regenerated (e.g. from a tagged string).
    pub stale_image: bool,
    /// Position and size before any screen scaling.
    pub orig_pos: Rect,
    /// Position and size of the current cell.
    pub pos: Rect,

    pub trans_mode: i32,
    pub direct_color: Color,
    pub palette_number: i32,
    pub color: Color,
    pub num_of_cells: i32,
    pub current_cell: i32,
    pub direction: i32,
    pub duration_list: Vec<i32>,
    pub color_list: Vec<Color>,
    pub loop_mode: i32,
    pub is_animatable: bool,
    pub is_single_line: bool,
    pub is_tight_region: bool,
    pub is_ruby_drawable: bool,
    pub skip_whitespace: bool,
    pub layer_no: i32,
    pub file_name: Option<Vec<u8>>,
    pub mask_file_name: Option<Vec<u8>>,

    pub visible: bool,
    pub abs_flag: bool,
    pub affine_flag: bool,
    pub trans: i32,
    pub image_name: Option<Vec<u8>>,
    pub image_surface: Option<Surface>,

    pub scale_x: i32,
    pub scale_y: i32,
    pub rot: i32,
    pub mat: [[i32; 2]; 2],
    pub inv_mat: [[i32; 2]; 2],
    pub corner_xy: [[i32; 2]; 4],
    pub bounding_rect: Rect,

    pub blending_mode: i32,
    pub cos_i: i32,
    pub sin_i: i32,

    pub font_size_xy: [i32; 2],
    pub font_pitch: i32,
    pub remaining_time: i32,

    pub param: i32,
    pub max_param: i32,
    pub max_width: i32,
}

impl Default for AnimationInfo {
    fn default() -> Self {
        Self::new()
    }
}

impl AnimationInfo {
    pub fn new() -> AnimationInfo {
        let mut a = AnimationInfo {
            stale_image: true,
            orig_pos: Rect::ZERO,
            pos: Rect::ZERO,
            trans_mode: TRANS_TOPLEFT,
            direct_color: [0; 3],
            palette_number: 0,
            color: [0; 3],
            num_of_cells: 0,
            current_cell: 0,
            direction: 1,
            duration_list: Vec::new(),
            color_list: Vec::new(),
            loop_mode: 0,
            is_animatable: false,
            is_single_line: true,
            is_tight_region: true,
            is_ruby_drawable: false,
            skip_whitespace: true,
            layer_no: -1,
            file_name: None,
            mask_file_name: None,
            visible: false,
            abs_flag: true,
            affine_flag: false,
            trans: 256,
            image_name: None,
            image_surface: None,
            scale_x: 0,
            scale_y: 0,
            rot: 0,
            mat: [[1024, 0], [0, 1024]],
            inv_mat: [[0; 2]; 2],
            corner_xy: [[0; 2]; 4],
            bounding_rect: Rect::ZERO,
            blending_mode: BLEND_NORMAL,
            cos_i: 0,
            sin_i: 0,
            font_size_xy: [-1, -1],
            font_pitch: -1,
            remaining_time: 0,
            param: 0,
            max_param: 0,
            max_width: 0,
        };
        a.reset();
        a
    }

    pub fn reset(&mut self) {
        self.remove();
        self.trans = 256;
        self.orig_pos = Rect::ZERO;
        self.pos = Rect::ZERO;
        self.visible = false;
        self.abs_flag = true;
        self.scale_x = 0;
        self.scale_y = 0;
        self.rot = 0;
        self.blending_mode = BLEND_NORMAL;
        self.font_size_xy = [-1, -1];
        self.font_pitch = -1;
        self.mat = [[1024, 0], [0, 1024]];
        self.layer_no = -1;
    }

    /// Clears all image/tag data (C++ `remove`).
    pub fn remove(&mut self) {
        self.image_name = None;
        self.delete_image();
        self.remove_tag();
    }

    pub fn remove_tag(&mut self) {
        self.duration_list.clear();
        self.color_list.clear();
        self.file_name = None;
        self.mask_file_name = None;
        self.current_cell = 0;
        self.num_of_cells = 0;
        self.remaining_time = 0;
        self.is_animatable = false;
        self.is_single_line = true;
        self.is_tight_region = true;
        self.is_ruby_drawable = false;
        self.skip_whitespace = true;
        self.direction = 1;
        self.color = [0; 3];
    }

    pub fn delete_image(&mut self) {
        self.image_surface = None;
        self.stale_image = true;
    }

    pub fn delete_image_name(&mut self) {
        self.image_name = None;
    }

    pub fn set_image_name(&mut self, name: &[u8]) {
        self.image_name = Some(name.to_vec());
    }

    pub fn set_file_name(&mut self, name: &[u8]) {
        self.file_name = Some(name.to_vec());
    }

    pub fn has_image(&self) -> bool {
        self.image_surface.is_some()
    }

    pub fn image(&self) -> Option<&Surface> {
        self.image_surface.as_ref()
    }

    pub fn image_mut(&mut self) -> Option<&mut Surface> {
        self.image_surface.as_mut()
    }

    /// Advances the current animation cell.  Returns `true` when the cell
    /// changed.  Port of `AnimationInfo::proceedAnimation`.
    pub fn proceed_animation(&mut self) -> bool {
        let mut changed = false;
        if self.loop_mode != 3 && self.num_of_cells > 1 {
            self.current_cell += self.direction;
            changed = true;
        }
        if self.current_cell < 0 {
            self.current_cell = 1;
            self.direction = 1;
        } else if self.current_cell >= self.num_of_cells {
            if self.loop_mode == 0 {
                self.current_cell = 0;
            } else if self.loop_mode == 1 {
                self.current_cell = self.num_of_cells - 1;
                changed = false;
            } else {
                self.current_cell = self.num_of_cells - 2;
                self.direction = -1;
            }
        }
        self.remaining_time = self
            .duration_list
            .get(self.current_cell.max(0) as usize)
            .copied()
            .unwrap_or(0);
        changed
    }

    pub fn set_cell(&mut self, cell: i32) {
        if self.num_of_cells <= 0 {
            self.current_cell = 0;
            return;
        }
        self.current_cell = cell.clamp(0, self.num_of_cells - 1);
    }

    /// Clips `dst` to `clip`.  Returns `true` when the rectangle disappeared
    /// completely (the C++ function returns -1 in that case).
    pub fn do_clipping(&self, dst: &mut Rect, clip: Rect, mut clipped: Option<&mut Rect>) -> bool {
        if let Some(c) = clipped.as_deref_mut() {
            *c = Rect::ZERO;
        }
        if dst.x >= clip.right()
            || dst.right() <= clip.x
            || dst.y >= clip.bottom()
            || dst.bottom() <= clip.y
        {
            return true;
        }
        let mut clipped_rect = Rect::new(0, 0, dst.w, dst.h);
        if dst.x < clip.x {
            dst.w -= clip.x - dst.x;
            clipped_rect.x = clip.x - dst.x;
            dst.x = clip.x;
        }
        if clip.right() < dst.right() {
            dst.w = clip.right() - dst.x;
        }
        if dst.y < clip.y {
            dst.h -= clip.y - dst.y;
            clipped_rect.y = clip.y - dst.y;
            dst.y = clip.y;
        }
        if clip.bottom() < dst.bottom() {
            dst.h = clip.bottom() - dst.y;
        }
        clipped_rect.w = dst.w;
        clipped_rect.h = dst.h;
        if let Some(c) = clipped {
            *c = clipped_rect;
        }
        false
    }

    /// Finds the first pixel that is opaque in all animation cells.
    pub fn find_opaque_point(&self, clip: Option<Rect>) -> Rect {
        let img = match &self.image_surface {
            Some(i) => i,
            None => return Rect::ZERO,
        };
        let cells = self.num_of_cells.max(1);
        let cell_w = img.w / cells;
        let clip = clip.unwrap_or(Rect::new(0, 0, cell_w, img.h));
        let mut ret = Rect::ZERO;
        let alpha = |x: i32, y: i32| -> u8 { (img.pixel(x, y) >> 24) as u8 };
        'outer: for y in clip.y..clip.bottom() {
            for x in clip.x..clip.right() {
                if alpha(x, y) > TRANSBTN_CUTOFF {
                    ret = Rect::new(x, y, 0, 0);
                    break 'outer;
                }
            }
        }
        let start_x = ret.x;
        'outer2: for y in ret.y..clip.bottom() {
            for x in start_x..clip.right() {
                let mut opaque = true;
                for c in 0..cells {
                    if alpha(x + cell_w * c, y) <= TRANSBTN_CUTOFF {
                        opaque = false;
                        break;
                    }
                }
                if opaque {
                    ret = Rect::new(x, y, 0, 0);
                    break 'outer2;
                }
            }
        }
        ret
    }

    pub fn get_pixel_alpha(&self, x: i32, y: i32) -> u8 {
        match &self.image_surface {
            Some(img) => {
                let cells = self.num_of_cells.max(1);
                let cell_x = img.w * self.current_cell / cells;
                (img.pixel(cell_x + x, y) >> 24) as u8
            }
            None => 0,
        }
    }

    /// Blits the current cell onto `dst` with alpha blending / add / sub.
    pub fn blend_on_surface(
        &self,
        dst: &mut Surface,
        dst_x: i32,
        dst_y: i32,
        clip: Rect,
        alpha: i32,
    ) {
        let img = match &self.image_surface {
            Some(i) => i,
            None => return,
        };
        let cells = self.num_of_cells.max(1);
        let cell_w = img.w / cells;
        let mut dst_rect = Rect::new(dst_x, dst_y, self.pos.w, self.pos.h);
        let mut src_rect = Rect::ZERO;
        if self.do_clipping(&mut dst_rect, clip, Some(&mut src_rect)) {
            return;
        }
        let sx = cell_w * self.current_cell + src_rect.x;
        match self.blending_mode {
            BLEND_NORMAL => {
                if self.trans_mode == TRANS_COPY && alpha == 256 {
                    dst.blit_from(
                        img,
                        Rect::new(sx, src_rect.y, dst_rect.w, dst_rect.h),
                        dst_rect.x,
                        dst_rect.y,
                    );
                } else {
                    dst.blend_from(
                        img,
                        Rect::new(sx, src_rect.y, dst_rect.w, dst_rect.h),
                        dst_rect.x,
                        dst_rect.y,
                        None,
                        alpha,
                        None,
                    );
                }
            }
            BLEND_ADD | BLEND_SUB => {
                let add = self.blending_mode == BLEND_ADD;
                for row in 0..dst_rect.h {
                    for col in 0..dst_rect.w {
                        let sp = img.pixel(sx + col, src_rect.y + row);
                        let sa = (sp >> 24) as i32;
                        if sa == 0 {
                            continue;
                        }
                        let dx = dst_rect.x + col;
                        let dy = dst_rect.y + row;
                        let dp = dst.pixel(dx, dy);
                        let a = (sa * alpha.clamp(0, 256)) >> 8;
                        let mut out = dp & 0xff00_0000;
                        for shift in [16u32, 8, 0] {
                            let s = (sp >> shift) & 0xff;
                            let d = (dp >> shift) & 0xff;
                            let v = if add {
                                (d + ((s * a as u32) >> 8)).min(255)
                            } else {
                                d.saturating_sub((s * a as u32) >> 8)
                            };
                            out |= v << shift;
                        }
                        dst.set_pixel(dx, dy, out);
                    }
                }
            }
            _ => {}
        }
    }

    /// Affine-blended draw used by `lsp2` (nearest-neighbour inverse mapping).
    pub fn blend_on_surface2(
        &self,
        dst: &mut Surface,
        dst_x: i32,
        dst_y: i32,
        clip: Rect,
        alpha: i32,
    ) {
        let img = match &self.image_surface {
            Some(i) => i,
            None => return,
        };
        if self.scale_x == 0 || self.scale_y == 0 {
            return;
        }
        let mut min_x = self.bounding_rect.x;
        let mut max_x = self.bounding_rect.right() - 1;
        let mut min_y = self.bounding_rect.y;
        let mut max_y = self.bounding_rect.bottom() - 1;
        if max_x < clip.x || min_x >= clip.right() || max_y < clip.y || min_y >= clip.bottom() {
            return;
        }
        max_x = max_x.min(clip.right() - 1);
        min_x = min_x.max(clip.x);
        max_y = max_y.min(clip.bottom() - 1);
        min_y = min_y.max(clip.y);
        min_y = min_y.max(0);
        max_y = max_y.min(dst.h - 1);
        let cells = self.num_of_cells.max(1);
        let cell_w = img.w / cells;
        for y in min_y..=max_y {
            let mut raster_min = min_x;
            let mut raster_max = max_x;
            for i in 0..4 {
                let i2 = (i + 1) & 3;
                if self.corner_xy[i][1] == self.corner_xy[i2][1] {
                    continue;
                }
                let x = (self.corner_xy[i2][0] - self.corner_xy[i][0]) * (y - self.corner_xy[i][1])
                    / (self.corner_xy[i2][1] - self.corner_xy[i][1])
                    + self.corner_xy[i][0];
                if self.scale_x * self.scale_y * (self.corner_xy[i2][1] - self.corner_xy[i][1]) > 0
                {
                    raster_min = raster_min.max(x);
                } else {
                    raster_max = raster_max.min(x);
                }
            }
            raster_min = raster_min.max(0);
            raster_max = raster_max.min(dst.w - 1);
            let x_offset2 = ((self.inv_mat[0][1] * (y - dst_y)) >> 9) + self.pos.w;
            let y_offset2 = ((self.inv_mat[1][1] * (y - dst_y)) >> 9) + self.pos.h;
            for x in (raster_min - dst_x)..=(raster_max - dst_x) {
                let x2 = (((self.inv_mat[0][0] * x) >> 9) + x_offset2) / 2;
                let y2 = (((self.inv_mat[1][0] * x) >> 9) + y_offset2) / 2;
                if x2 < 0 || x2 >= self.pos.w || y2 < 0 || y2 >= self.pos.h {
                    continue;
                }
                let sp = img.pixel(x2 + self.pos.w * self.current_cell, y2);
                let sa = (sp >> 24) as i32;
                if sa == 0 {
                    continue;
                }
                let a = (sa * alpha.clamp(0, 256)) >> 8;
                let dx = raster_min + (x - (raster_min - dst_x));
                let dp = dst.pixel(dx, y);
                if self.blending_mode == BLEND_NORMAL {
                    dst.set_pixel(dx, y, blend_argb(sp, dp, a as u32));
                } else if self.blending_mode == BLEND_ADD {
                    let mut out = dp & 0xff00_0000;
                    for shift in [16u32, 8, 0] {
                        let s = (sp >> shift) & 0xff;
                        let d = (dp >> shift) & 0xff;
                        out |= (d + ((s * a as u32) >> 8)).min(255) << shift;
                    }
                    dst.set_pixel(dx, y, out);
                } else if self.blending_mode == BLEND_SUB {
                    let mut out = dp & 0xff00_0000;
                    for shift in [16u32, 8, 0] {
                        let s = (sp >> shift) & 0xff;
                        let d = (dp >> shift) & 0xff;
                        out |= d.saturating_sub((s * a as u32) >> 8) << shift;
                    }
                    dst.set_pixel(dx, y, out);
                }
                let _ = cell_w;
            }
        }
    }

    /// Composites a text glyph (stored as an alpha mask in `image_surface`)
    /// onto `surface`, colouring it with `color`.
    pub fn blend_text(
        &self,
        surface: &mut Surface,
        dst_x: i32,
        dst_y: i32,
        color: Color,
        clip: Option<Rect>,
        rotate: bool,
    ) {
        let img = match &self.image_surface {
            Some(i) => i,
            None => return,
        };
        let dst_rect = if rotate {
            Rect::new(dst_x, dst_y, img.h, img.w)
        } else {
            Rect::new(dst_x, dst_y, img.w, img.h)
        };
        let mut clipped = Rect::ZERO;
        let mut d = dst_rect;
        if let Some(clip) = clip {
            if self.do_clipping(&mut d, clip, Some(&mut clipped)) {
                return;
            }
        }
        let mut src_rect = Rect::new(clipped.x, clipped.y, d.w, d.h);
        let mut d2 = d;
        if self.do_clipping(
            &mut d2,
            Rect::new(0, 0, surface.w, surface.h),
            Some(&mut clipped),
        ) {
            return;
        }
        src_rect.x += clipped.x;
        src_rect.y += clipped.y;
        let rgb = ((color[0] as u32) << 16) | ((color[1] as u32) << 8) | color[2] as u32;
        for row in 0..d2.h {
            for col in 0..d2.w {
                let (sx, sy) = if rotate {
                    (img.h - src_rect.x - 1, src_rect.y + row)
                } else {
                    (src_rect.x + col, src_rect.y + row)
                };
                if sx < 0 || sy < 0 || sx >= img.w || sy >= img.h {
                    continue;
                }
                let a = (img.pixel(sx, sy) >> 24) as u32;
                if a == 0 {
                    continue;
                }
                let dx = d2.x + col;
                let dy = d2.y + row;
                let p = surface.pixel(dx, dy);
                let na = a;
                let inv = 255 - na;
                let r = (((rgb >> 16) & 0xff) * na + ((p >> 16) & 0xff) * inv) / 255;
                let g = (((rgb >> 8) & 0xff) * na + ((p >> 8) & 0xff) * inv) / 255;
                let b = ((rgb & 0xff) * na + (p & 0xff) * inv) / 255;
                surface.set_pixel(dx, dy, argb(0xff, r as u8, g as u8, b as u8));
            }
        }
    }

    pub fn calc_affine_matrix(&mut self) {
        let mut cos_i = 1024i32;
        let mut sin_i = 0i32;
        if self.rot != 0 {
            let rad = -std::f64::consts::PI * self.rot as f64 / 180.0;
            cos_i = (1024.0 * rad.cos()) as i32;
            sin_i = (1024.0 * rad.sin()) as i32;
        }
        self.cos_i = cos_i;
        self.sin_i = sin_i;
        self.mat[0][0] = cos_i * self.scale_x / 100;
        self.mat[0][1] = -sin_i * self.scale_y / 100;
        self.mat[1][0] = sin_i * self.scale_x / 100;
        self.mat[1][1] = cos_i * self.scale_y / 100;
        let mut min_x = 0;
        let mut min_y = 0;
        let mut max_x = 0;
        let mut max_y = 0;
        for i in 0..4 {
            let mut c_x = if i < 2 {
                -self.pos.w / 2
            } else {
                self.pos.w / 2
            };
            let mut c_y = if (i + 1) & 2 != 0 {
                self.pos.h / 2
            } else {
                -self.pos.h / 2
            };
            if self.scale_x < 0 {
                c_x = -c_x;
            }
            if self.scale_y < 0 {
                c_y = -c_y;
            }
            self.corner_xy[i][0] =
                (self.mat[0][0] * c_x + self.mat[0][1] * c_y) / 1024 + self.pos.x;
            self.corner_xy[i][1] =
                (self.mat[1][0] * c_x + self.mat[1][1] * c_y) / 1024 + self.pos.y;
            if i == 0 || min_x > self.corner_xy[i][0] {
                min_x = self.corner_xy[i][0];
            }
            if i == 0 || max_x < self.corner_xy[i][0] {
                max_x = self.corner_xy[i][0];
            }
            if i == 0 || min_y > self.corner_xy[i][1] {
                min_y = self.corner_xy[i][1];
            }
            if i == 0 || max_y < self.corner_xy[i][1] {
                max_y = self.corner_xy[i][1];
            }
        }
        self.bounding_rect = Rect::new(min_x, min_y, max_x - min_x + 1, max_y - min_y + 1);
        let denom = self.scale_x * self.scale_y;
        if denom == 0 {
            return;
        }
        self.inv_mat[0][0] = self.mat[1][1] * 10000 / denom;
        self.inv_mat[0][1] = -self.mat[0][1] * 10000 / denom;
        self.inv_mat[1][0] = -self.mat[1][0] * 10000 / denom;
        self.inv_mat[1][1] = self.mat[0][0] * 10000 / denom;
    }

    pub fn alloc_image(&mut self, w: i32, h: i32) {
        if self.image_surface.as_ref().map(|s| (s.w, s.h)) != Some((w, h)) {
            self.delete_image();
            self.image_surface = Some(Surface::new(w, h));
        }
        self.abs_flag = true;
        self.pos.w = w / self.num_of_cells.max(1);
        self.pos.h = h;
    }

    pub fn copy_surface(
        &mut self,
        surface: &Surface,
        src_rect: Option<Rect>,
        dst_rect: Option<Rect>,
    ) {
        let img = match &mut self.image_surface {
            Some(i) => i,
            None => return,
        };
        let mut s = src_rect.unwrap_or(Rect::new(0, 0, surface.w, surface.h));
        let d = dst_rect.unwrap_or(Rect::new(0, 0, img.w, img.h));
        if s.x >= surface.w || s.y >= surface.h {
            return;
        }
        if s.right() >= surface.w {
            s.w = surface.w - s.x;
        }
        if s.bottom() >= surface.h {
            s.h = surface.h - s.y;
        }
        if d.x + s.w > img.w {
            s.w = img.w - d.x;
        }
        if d.y + s.h > img.h {
            s.h = img.h - d.y;
        }
        img.blit_from(surface, s, d.x, d.y);
    }

    pub fn fill(&mut self, r: u8, g: u8, b: u8, a: u8) {
        if let Some(img) = &mut self.image_surface {
            img.fill(argb(a, r, g, b));
        }
    }

    /// Fills a rectangle inside the image surface.
    pub fn fill_rect(&mut self, rect: Rect, color: u32) {
        if let Some(img) = &mut self.image_surface {
            img.fill_rect(rect, color);
        }
    }

    /// Applies the transparency mode to a loaded image and returns the result.
    pub fn setup_image_alpha(
        &mut self,
        mut surface: Surface,
        surface_m: Option<&Surface>,
        has_alpha: bool,
    ) -> Surface {
        self.orig_pos.w = surface.w;
        self.orig_pos.h = surface.h;
        let w = surface.w;
        let h = surface.h;
        let cells = self.num_of_cells.max(1);
        let rgb_mask = 0x00ff_ffffu32;
        let mut ref_color = 0u32;
        if self.trans_mode == TRANS_TOPLEFT {
            ref_color = surface.pixel(0, 0);
        } else if self.trans_mode == TRANS_TOPRIGHT {
            ref_color = surface.pixel(surface.w - 1, 0);
        } else if self.trans_mode == TRANS_DIRECT {
            ref_color = ((self.direct_color[0] as u32) << 16)
                | ((self.direct_color[1] as u32) << 8)
                | self.direct_color[2] as u32;
        }
        ref_color &= rgb_mask;

        if self.trans_mode == TRANS_ALPHA && !has_alpha {
            let w2 = w / cells;
            let w22 = w2 / 2;
            let w3 = w22 * cells;
            self.orig_pos.w = w3;
            let mut out = Surface::new(w3, h);
            for row in 0..h {
                for c in 0..cells {
                    for j in 0..w22 {
                        let sx = (row * w + c * w2 + j) as usize;
                        let alpha_src = (surface.pixels[sx + w22 as usize] & 0xff) ^ 0xff;
                        let p = surface.pixels[sx];
                        out.pixels
                            [row as usize * w3 as usize + c as usize * w22 as usize + j as usize] =
                            (p & 0x00ff_ffff) | ((alpha_src as u32) << 24);
                    }
                }
            }
            surface = out;
        } else if self.trans_mode == TRANS_MASK {
            if let Some(m) = surface_m {
                let mw = m.w;
                let cw = mw / cells;
                for row in 0..h {
                    for c in 0..cells {
                        for j in 0..(w / cells) {
                            let mx = (j % mw).min(mw - 1);
                            let my = row % m.h.max(1);
                            let alpha = (m.pixel(mx + c * cw, my) & 0xff) ^ 0xff;
                            let idx =
                                row as usize * surface.w as usize + (c * (w / cells) + j) as usize;
                            let p = surface.pixels[idx];
                            surface.pixels[idx] = (p & 0x00ff_ffff) | ((alpha as u32) << 24);
                        }
                    }
                }
            }
        } else if matches!(
            self.trans_mode,
            TRANS_TOPLEFT | TRANS_TOPRIGHT | TRANS_DIRECT
        ) {
            for p in &mut surface.pixels {
                if (*p & rgb_mask) == ref_color {
                    *p = MEDGRAY;
                } else {
                    *p |= 0xff00_0000;
                }
            }
        } else if self.trans_mode == TRANS_STRING {
            // keep alpha as-is
        } else if self.trans_mode != TRANS_ALPHA {
            for p in &mut surface.pixels {
                *p |= 0xff00_0000;
            }
        }
        self.image_surface = Some(surface.clone());
        surface
    }

    pub fn resize(&mut self, surface: Surface, ratio1: i32, ratio2: i32) -> Surface {
        if ratio1 == ratio2 {
            return surface;
        }
        let cells = self.num_of_cells.max(1);
        let mut w = ((surface.w / cells) * ratio1 / ratio2) * cells;
        let mut h = surface.h * ratio1 / ratio2;
        if w == 0 {
            w = cells;
        }
        if h == 0 {
            h = 1;
        }
        resize_image(&surface, w, h, cells, false)
    }

    pub fn set_image(&mut self, surface: Surface) {
        let (w, h) = (surface.w, surface.h);
        self.image_surface = Some(surface);
        self.alloc_image(w, h);
    }

    pub fn set_cpufuncs(_func: u32) {}
    pub fn get_cpufuncs() -> u32 {
        0
    }

    pub fn image_filter_mean(src1: &[u8], src2: &[u8], dst: &mut [u8]) {
        for i in 0..dst.len() {
            dst[i] = ((src1[i] as u16 + src2[i] as u16) / 2) as u8;
        }
    }

    pub fn image_filter_add_to(dst: &mut [u8], src: &[u8]) {
        for i in 0..dst.len() {
            dst[i] = dst[i].saturating_add(src[i]);
        }
    }

    pub fn image_filter_sub_from(dst: &mut [u8], src: &[u8]) {
        for i in 0..dst.len() {
            dst[i] = dst[i].saturating_sub(src[i]);
        }
    }

    pub fn image_filter_blend(dst: &mut [u32], src: &[u32], alpha: &[u8], a: i32, length: usize) {
        for i in 0..length {
            let al = ((alpha[i] as i32 * a) >> 8).clamp(0, 255) as u32;
            dst[i] = blend_argb(src[i], dst[i], al);
        }
    }

    pub fn reset_resize_buffer() {}

    pub fn resize_surface(src: &Surface, dst_w: i32, dst_h: i32, num_cells: i32) -> Surface {
        resize_image(src, dst_w, dst_h, num_cells, false)
    }
}
