//! Text cursor / font metrics (port of `Fontinfo`).

use crate::font::{load_font, Font};
use crate::math::{Color, Rect};
use std::sync::Arc;

pub const YOKO_MODE: i32 = 0;
pub const TATE_MODE: i32 = 1;

#[derive(Clone)]
pub struct Fontinfo {
    pub ttf_font: Option<Arc<Font>>,
    pub color: Color,
    pub on_color: Color,
    pub off_color: Color,
    pub nofile_color: Color,
    pub font_size_xy: [i32; 2],
    pub top_xy: [i32; 2],
    pub num_xy: [i32; 2],
    pub xy: [i32; 2],
    pub pitch_xy: [i32; 2],
    pub wait_time: i32,
    pub is_bold: bool,
    pub is_shadow: bool,
    pub is_transparent: bool,
    pub is_newline_accepted: bool,
    pub window_color: Color,
    pub line_offset_xy: [i32; 2],
    pub ruby_offset_xy: [i32; 2],
    pub rubyon_flag: bool,
    pub tateyoko_mode: i32,
}

impl Default for Fontinfo {
    fn default() -> Self {
        Self::new()
    }
}

impl Fontinfo {
    pub fn new() -> Fontinfo {
        let mut f = Fontinfo {
            ttf_font: None,
            color: [0xff; 3],
            on_color: [0xff; 3],
            off_color: [0xaa; 3],
            nofile_color: [0x55, 0x55, 0x99],
            font_size_xy: [0; 2],
            top_xy: [0; 2],
            num_xy: [0; 2],
            xy: [0; 2],
            pitch_xy: [0; 2],
            wait_time: 0,
            is_bold: true,
            is_shadow: true,
            is_transparent: true,
            is_newline_accepted: false,
            window_color: [0; 3],
            line_offset_xy: [0; 2],
            ruby_offset_xy: [0; 2],
            rubyon_flag: false,
            tateyoko_mode: YOKO_MODE,
        };
        f.reset();
        f
    }

    pub fn reset(&mut self) {
        self.tateyoko_mode = YOKO_MODE;
        self.rubyon_flag = false;
        self.ruby_offset_xy = [0, 0];
        self.clear();
        self.is_bold = true;
        self.is_shadow = true;
        self.is_transparent = true;
        self.is_newline_accepted = false;
    }

    /// Opens or reuses a font at the size given by `font_size_xy`.
    pub fn open_font(&mut self, font_file: &[u8], ratio1: i32, ratio2: i32) -> Option<Arc<Font>> {
        let size = self.font_size_xy[0].min(self.font_size_xy[1]);
        let font = load_font(font_file, size * ratio1 / ratio2)?;
        self.ttf_font = Some(font.clone());
        Some(font)
    }

    pub fn set_tateyoko_mode(&mut self, mode: i32) {
        self.tateyoko_mode = mode;
        self.clear();
    }

    pub fn get_tateyoko_mode(&self) -> i32 {
        self.tateyoko_mode
    }

    pub fn get_remaining_line(&self) -> i32 {
        if self.tateyoko_mode == YOKO_MODE {
            self.num_xy[1] - self.xy[1] / 2
        } else {
            self.num_xy[1] - self.num_xy[0] + self.xy[0] / 2 + 1
        }
    }

    pub fn x(&self) -> i32 {
        self.xy[0] * self.pitch_xy[0] / 2
            + self.top_xy[0]
            + self.line_offset_xy[0]
            + self.ruby_offset_xy[0]
    }

    pub fn y(&self) -> i32 {
        self.xy[1] * self.pitch_xy[1] / 2
            + self.top_xy[1]
            + self.line_offset_xy[1]
            + self.ruby_offset_xy[1]
    }

    pub fn set_xy(&mut self, x: i32, y: i32) {
        if x != -1 {
            self.xy[0] = x * 2;
        }
        if y != -1 {
            self.xy[1] = y * 2;
        }
    }

    pub fn clear(&mut self) {
        if self.tateyoko_mode == YOKO_MODE {
            self.set_xy(0, 0);
        } else {
            self.set_xy(self.num_xy[0] - 1, 0);
        }
        self.line_offset_xy = [0, 0];
        self.set_ruby_on_flag(self.rubyon_flag);
    }

    pub fn new_line(&mut self) {
        if self.tateyoko_mode == YOKO_MODE {
            self.xy[0] = 0;
            self.xy[1] += 2;
        } else {
            self.xy[0] -= 2;
            self.xy[1] = 0;
        }
        self.line_offset_xy = [0, 0];
    }

    pub fn set_line_area(&mut self, num: i32) {
        self.num_xy[self.tateyoko_mode as usize] = num;
        self.num_xy[1 - self.tateyoko_mode as usize] = 1;
    }

    pub fn is_end_of_line(&self, margin: i32) -> bool {
        let mode = self.tateyoko_mode as usize;
        if self.pitch_xy[mode] == 0 {
            return false;
        }
        let mut offset = 2 * self.line_offset_xy[mode] / self.pitch_xy[mode];
        if (2 * self.line_offset_xy[mode]) % self.pitch_xy[mode] > 0 {
            offset += 1;
        }
        self.xy[mode] + offset + margin >= self.num_xy[mode] * 2
    }

    pub fn is_line_empty(&self) -> bool {
        self.xy[self.tateyoko_mode as usize] == 0
    }

    pub fn advance_char_in_hankaku(&mut self, offset: i32) {
        self.xy[self.tateyoko_mode as usize] += offset;
    }

    pub fn add_line_offset(&mut self, offset: i32) {
        self.line_offset_xy[self.tateyoko_mode as usize] += offset;
    }

    pub fn set_ruby_on_flag(&mut self, flag: bool) {
        self.rubyon_flag = flag;
        self.ruby_offset_xy = [0, 0];
        if flag && self.tateyoko_mode == TATE_MODE {
            self.ruby_offset_xy[0] = self.font_size_xy[0] - self.pitch_xy[0];
        }
        if flag && self.tateyoko_mode == YOKO_MODE {
            self.ruby_offset_xy[1] = self.pitch_xy[1] - self.font_size_xy[1];
        }
    }

    pub fn calc_updated_area(&mut self, start_xy: [i32; 2], ratio1: i32, ratio2: i32) -> Rect {
        let mut rect = Rect::ZERO;
        if self.tateyoko_mode == YOKO_MODE {
            if start_xy[1] == self.xy[1] {
                rect.x = self.top_xy[0] + self.pitch_xy[0] * start_xy[0] / 2;
                rect.w = self.pitch_xy[0] * (self.xy[0] - start_xy[0]) / 2 + 1;
            } else {
                rect.x = self.top_xy[0];
                rect.w = self.pitch_xy[0] * self.num_xy[0];
            }
            rect.y = self.top_xy[1] + start_xy[1] * self.pitch_xy[1] / 2;
            rect.h = self.pitch_xy[1] * (self.xy[1] - start_xy[1] + 2) / 2;
        } else {
            rect.x = self.top_xy[0] + self.pitch_xy[0] * self.xy[0] / 2;
            rect.w = self.pitch_xy[0] * (start_xy[0] - self.xy[0] + 2) / 2;
            if start_xy[0] == self.xy[0] {
                rect.y = self.top_xy[1] + self.pitch_xy[1] * start_xy[1] / 2;
                rect.h = self.pitch_xy[1] * (self.xy[1] - start_xy[1]) / 2 + 1;
            } else {
                rect.y = self.top_xy[1];
                rect.h = self.pitch_xy[1] * self.num_xy[1];
            }
            self.num_xy[0] = (self.xy[0] - start_xy[0]) / 2 + 1;
        }
        rect.x = rect.x * ratio1 / ratio2;
        rect.y = rect.y * ratio1 / ratio2;
        rect.w = if (rect.w * ratio1) % ratio2 == 0 {
            rect.w * ratio1 / ratio2
        } else {
            rect.w * ratio1 / ratio2 + 1
        };
        rect.h = if (rect.h * ratio1) % ratio2 == 0 {
            rect.h * ratio1 / ratio2
        } else {
            rect.h * ratio1 / ratio2 + 1
        };
        rect
    }

    pub fn add_shade_area(&self, rect: &mut Rect, shade_distance: [i32; 2]) {
        if self.is_shadow {
            if shade_distance[0] > 0 {
                rect.w += shade_distance[0];
            } else {
                rect.x += shade_distance[0];
                rect.w -= shade_distance[0];
            }
            if shade_distance[1] > 0 {
                rect.h += shade_distance[1];
            } else {
                rect.y += shade_distance[1];
                rect.h -= shade_distance[1];
            }
        }
    }

    pub fn init_ruby(&mut self, body_info: &Fontinfo, body_count: i32, ruby_count: i32) -> i32 {
        self.top_xy[0] = body_info.x();
        self.top_xy[1] = body_info.y();
        self.pitch_xy[0] = self.font_size_xy[0];
        self.pitch_xy[1] = self.font_size_xy[1];
        let mode = self.tateyoko_mode as usize;
        if self.tateyoko_mode == YOKO_MODE {
            self.top_xy[1] -= self.font_size_xy[1];
            self.num_xy[0] = ruby_count;
            self.num_xy[1] = 1;
        } else {
            self.top_xy[0] += body_info.font_size_xy[0];
            self.num_xy[0] = 1;
            self.num_xy[1] = ruby_count;
        }
        let mut margin = 0;
        if ruby_count * self.font_size_xy[mode] >= body_count * body_info.pitch_xy[mode] {
            margin = (ruby_count * self.font_size_xy[mode] - body_count * body_info.pitch_xy[mode]
                + 1)
                / 2;
        } else {
            let mut offset = 0;
            if ruby_count > 0 {
                offset = (body_count * body_info.pitch_xy[mode]
                    - ruby_count * self.font_size_xy[mode])
                    / ruby_count;
            }
            self.top_xy[mode] += (offset + 1) / 2;
            self.pitch_xy[mode] += offset;
        }
        self.clear();
        margin
    }
}
