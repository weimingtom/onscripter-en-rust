//! Text display, click waits and page handling.
//!
//! Port of the character-drawing parts of `ONScripterLabel_text.cpp`.  The
//! original is byte-oriented because NScripter scripts are Shift-JIS; this
//! port decodes each token to Unicode characters first (UTF-8 is used when the
//! script is UTF-8, Shift-JIS otherwise) and lays them out with the same
//! half-width character grid.

use super::{
    Engine, CLICK_NONE, DISPLAY_MODE_TEXT, RET_CONTINUE, RET_EOT, SKIP_NORMAL, SKIP_TO_EOP,
    SKIP_TO_WAIT, WAIT_INPUT_MODE, WAIT_TEXT_MODE, WAIT_TIMER_MODE,
};
use crate::animation_info::TRANS_STRING;
use crate::font::decode_text;
use crate::font_info::YOKO_MODE;
use crate::math::{argb, color3_to_rgb, Rect};
use crate::script_handler::LEFT_PAREN;
use crate::surface::Surface;

impl Engine {
    /// Opens the sentence font if it is not open yet.
    pub fn ensure_sentence_font(&mut self) {
        if self.sentence_font.ttf_font.is_none() {
            if self.font_file.is_empty() {
                return;
            }
            let path = self.font_file.clone();
            let r1 = self.screen_ratio1.max(1);
            let r2 = self.screen_ratio2.max(1);
            self.sentence_font.open_font(&path, r1, r2);
        }
    }

    /// Returns true for characters that occupy a full-width grid cell.
    fn is_wide(ch: char) -> bool {
        let c = ch as u32;
        (0x1100..=0x115f).contains(&c)
            || (0x2e80..=0xa4cf).contains(&c)
            || (0xac00..=0xd7a3).contains(&c)
            || (0xf900..=0xfaff).contains(&c)
            || (0xfe30..=0xfe4f).contains(&c)
            || (0xff00..=0xff60).contains(&c)
            || (0xffe0..=0xffe6).contains(&c)
            || (0x1f300..=0x1f64f).contains(&c)
    }

    pub fn text_surface_mut(&mut self) -> &mut Surface {
        self.gfx
            .text_info
            .image_surface
            .get_or_insert_with(|| Surface::new(self.screen_width, self.screen_height))
    }

    /// Draws one character at the current text cursor.
    pub fn draw_char(&mut self, ch: char, color: [u8; 3]) {
        self.ensure_sentence_font();
        let font = match self.sentence_font.ttf_font.clone() {
            Some(f) => f,
            None => return,
        };
        if ch == '\n' {
            self.new_line();
            return;
        }
        if self.sentence_font.is_end_of_line(0) {
            self.new_line();
        }
        let x = self.sentence_font.x();
        let y = self.sentence_font.y();
        let baseline = y + font.ascent();
        let shadow = self.sentence_font.is_shadow;
        let shade = self.shade_distance;
        if shadow {
            font.draw_glyph(
                self.text_surface_mut(),
                ch,
                x + shade[0],
                baseline + shade[1],
                [0, 0, 0],
            );
        }
        font.draw_glyph(self.text_surface_mut(), ch, x, baseline, color);
        let wide = Self::is_wide(ch) || font.advance(ch) * 4 > self.sentence_font.pitch_xy[0] * 3;
        self.sentence_font
            .advance_char_in_hankaku(if wide { 2 } else { 1 });
        let mut bytes = Vec::new();
        let mut buf = [0u8; 4];
        bytes.extend_from_slice(ch.encode_utf8(&mut buf).as_bytes());
        if self.text_state.current_page < self.text_state.pages.len() {
            self.text_state.pages[self.text_state.current_page]
                .text
                .extend_from_slice(&bytes);
        }
    }

    pub fn new_line(&mut self) {
        self.sentence_font.new_line();
    }

    /// Draws a string at the current text cursor without interpreting control
    /// characters (used by menus and button labels).
    pub fn draw_string(&mut self, text: &[u8], color: [u8; 3]) {
        for ch in decode_text(text) {
            if ch == '\n' {
                self.new_line();
            } else {
                self.draw_char(ch, color);
            }
        }
    }

    pub fn enter_text_display_mode(&mut self) {
        if self.display_mode & DISPLAY_MODE_TEXT == 0 {
            self.backup_surface = self.accumulation_surface.clone();
            self.display_mode = DISPLAY_MODE_TEXT;
            self.text_on_flag = true;
        }
    }

    pub fn leave_text_display_mode(&mut self, force: bool) {
        if !force && (self.skip_mode & (SKIP_NORMAL | SKIP_TO_EOP) != 0 || self.ctrl_pressed != 0) {
            return;
        }
        if self.display_mode & DISPLAY_MODE_TEXT != 0 {
            self.display_mode = super::DISPLAY_MODE_NORMAL;
            self.text_on_flag = false;
        }
    }

    pub fn clear_current_page(&mut self) {
        self.sentence_font.clear();
        self.gfx.text_info.fill(0, 0, 0, 0);
        self.text_state.num_chars_in_sentence = 0;
        if self.text_state.current_page < self.text_state.pages.len() {
            self.text_state.pages[self.text_state.current_page]
                .text
                .clear();
            self.text_state.pages[self.text_state.current_page].tag = None;
        }
        self.text_state.line_has_nonspace = false;
    }

    pub fn new_page(&mut self, next: bool) {
        if next {
            if self.text_state.current_page + 1 >= self.text_state.pages.len() {
                self.text_state.pages.push(Default::default());
            }
            self.text_state.current_page += 1;
            self.text_state.start_page = self.text_state.current_page;
        }
        self.clear_current_page();
        self.text_state.indent_offset = 0;
        self.text_state.page_enter_status = 0;
        self.gfx.txtbtn_visible = false;
        self.gfx.txtbtn_show = false;
        self.flush(self.refresh_mode());
    }

    pub fn process_eot(&mut self) {
        self.skip_mode &= !SKIP_TO_WAIT;
        if self.skip_mode & super::SKIP_TO_EOL != 0 {
            self.flush(self.refresh_mode());
        }
        if !self.clickskippage_flag && !self.skip_past_newline {
            self.skip_mode &= !super::SKIP_TO_EOL;
        }
        self.text_state.indent_offset = 0;
        if !self.sentence_font.is_line_empty() && !self.new_line_skip_flag {
            self.new_line();
        }
        self.text_state.line_enter_status = 0;
        self.flush(self.refresh_mode());
    }

    pub fn click_wait(&mut self) {
        let skip = self.skip_mode & (SKIP_NORMAL | SKIP_TO_EOP) != 0 || self.ctrl_pressed != 0;
        if skip {
            self.text_state.num_chars_in_sentence = 0;
            self.flush(self.refresh_mode());
            return;
        }
        self.text_state.draw_cursor_flag = true;
        self.flush(self.refresh_mode());
        self.event_mode = WAIT_TEXT_MODE | WAIT_INPUT_MODE | WAIT_TIMER_MODE;
        let timeout = if self.automode_flag {
            if self.automode_time < 0 {
                -self.automode_time * self.text_state.num_chars_in_sentence.max(1)
            } else {
                self.automode_time
            }
        } else if self.autoclick_time > 0 {
            self.autoclick_time
        } else {
            -1
        };
        self.wait_event(timeout);
        self.text_state.draw_cursor_flag = false;
        self.text_state.num_chars_in_sentence = 0;
        self.clickstr_state = CLICK_NONE;
        let button = self.current_button_state.button;
        if (self.trap_mode & 1 != 0 && button == 1) || (self.trap_mode & 2 != 0 && button == 2) {
            if let Some(dest) = self.trap_dest.clone() {
                self.set_current_label(&dest);
            }
        } else if button == 2 {
            self.execute_system_menu();
        }
        self.current_button_state.reset();
    }

    pub fn click_new_page(&mut self) {
        let fast = self.ctrl_pressed != 0 || self.skip_mode & (SKIP_NORMAL | SKIP_TO_EOP) != 0;
        if !fast {
            self.click_wait();
        }
        self.new_page(true);
        self.clickstr_state = CLICK_NONE;
    }

    pub fn text_command(&mut self) -> u32 {
        if self.saveon_flag && self.internal_saveon_flag {
            self.cmd_savegame_slot(-1);
            self.internal_saveon_flag = false;
        }
        self.enter_text_display_mode();
        self.text_state.line_enter_status = 2;
        if self.pagetag_flag {
            self.text_state.page_enter_status = 1;
        }
        self.ensure_sentence_font();

        let token = self.script_h.get_string_buffer().to_vec();
        let chars: Vec<char> = decode_text(&token);
        let mut i = 0usize;
        while i < chars.len() {
            let ch = chars[i];
            match ch {
                '\n' => {
                    self.new_line();
                    i += 1;
                }
                '\\' if chars.get(i + 1) == Some(&'@') => {
                    i += 2;
                    let remaining = self.sentence_font.get_remaining_line();
                    if remaining <= self.clickstr_line {
                        self.click_new_page();
                    } else {
                        self.click_wait();
                    }
                }
                '@' => {
                    i += 1;
                    self.click_wait();
                }
                '\\' => {
                    i += 1;
                    self.click_new_page();
                }
                '!' => {
                    i += 1;
                    match chars.get(i) {
                        Some('s') => {
                            i += 1;
                            if chars.get(i) == Some(&'d') {
                                self.sentence_font.wait_time = -1;
                                i += 1;
                            } else {
                                let mut t = 0;
                                while let Some(c) = chars.get(i) {
                                    if c.is_ascii_digit() {
                                        t = t * 10 + (*c as i32 - '0' as i32);
                                        i += 1;
                                    } else {
                                        break;
                                    }
                                }
                                self.sentence_font.wait_time = t;
                            }
                        }
                        Some('w') | Some('d') => {
                            let can_click = chars.get(i) == Some(&'d');
                            i += 1;
                            let mut t = 0;
                            while let Some(c) = chars.get(i) {
                                if c.is_ascii_digit() {
                                    t = t * 10 + (*c as i32 - '0' as i32);
                                    i += 1;
                                } else {
                                    break;
                                }
                            }
                            self.wait_event(t);
                            let _ = can_click;
                        }
                        _ => {
                            // Literal '!'.
                            self.draw_char('!', self.sentence_font.color);
                        }
                    }
                }
                '#' => {
                    // #RRGGBB text colour tag
                    if i + 6 < chars.len() {
                        let s: String = chars[i + 1..=i + 6].iter().collect();
                        if let Ok(v) = u32::from_str_radix(&s, 16) {
                            self.sentence_font.color = [
                                ((v >> 16) & 0xff) as u8,
                                ((v >> 8) & 0xff) as u8,
                                (v & 0xff) as u8,
                            ];
                            i += 7;
                            continue;
                        }
                    }
                    self.draw_char('#', self.sentence_font.color);
                    i += 1;
                }
                '(' if self.rubyon_flag => {
                    // ruby: (body/ruby)
                    let mut close = i + 1;
                    let mut slash = None;
                    while close < chars.len() && chars[close] != ')' {
                        if chars[close] == '/' && slash.is_none() {
                            slash = Some(close);
                        }
                        close += 1;
                    }
                    let body_end = slash.unwrap_or(close);
                    for &c in &chars[i + 1..body_end] {
                        self.draw_char(c, self.sentence_font.color);
                    }
                    i = if close < chars.len() {
                        close + 1
                    } else {
                        close
                    };
                }
                '/' if chars.get(i + 1) == Some(&'\n') => {
                    // line continuation: just skip the slash
                    i += 1;
                }
                c if c == '\u{1}' || c == '\u{2}' || c == '\u{3}' || c == '\u{4}' => {
                    // text-button markers; text buttons are not displayed as
                    // markup, so skip the control code itself.
                    i += 1;
                }
                c if (c as u32) < 0x20 => {
                    i += 1;
                }
                '\t' => {
                    self.draw_char(' ', self.sentence_font.color);
                    i += 1;
                }
                _ => {
                    self.draw_char(ch, self.sentence_font.color);
                    i += 1;
                }
            }
        }

        self.text_state.line_enter_status = 3;
        RET_CONTINUE | RET_EOT
    }

    /// Draws the current page's text again (used when the text window is
    /// restored after an effect).
    pub fn redraw_current_page(&mut self) {
        self.gfx.text_info.fill(0, 0, 0, 0);
        self.sentence_font.clear();
        let text = if self.text_state.current_page < self.text_state.pages.len() {
            self.text_state.pages[self.text_state.current_page]
                .text
                .clone()
        } else {
            Vec::new()
        };
        let color = self.sentence_font.color;
        for ch in decode_text(&text) {
            if ch == '\n' {
                self.new_line();
            } else {
                self.draw_char(ch, color);
            }
        }
    }

    /// Builds an `AnimationInfo` containing a rendered string, used by
    /// `select`, text buttons and `strsp`.
    pub fn render_string_surface(
        &mut self,
        text: &[u8],
        font: &crate::font_info::Fontinfo,
    ) -> Option<Surface> {
        let ttf = font.ttf_font.clone()?;
        let mut chars = decode_text(text);
        if chars.is_empty() {
            return None;
        }
        let line_height = font.pitch_xy[1];
        let mut lines: Vec<Vec<char>> = vec![Vec::new()];
        let max_w = font.num_xy[0] * font.pitch_xy[0];
        let mut cur_w = 0;
        for ch in chars.drain(..) {
            if ch == '\n' {
                lines.push(Vec::new());
                cur_w = 0;
                continue;
            }
            let advance = ttf.advance(ch) + 2;
            if cur_w + advance > max_w && !lines.last().unwrap().is_empty() {
                lines.push(Vec::new());
                cur_w = 0;
            }
            lines.last_mut().unwrap().push(ch);
            cur_w += advance;
        }
        let w = (font.num_xy[0] * font.pitch_xy[0]).max(32);
        let h = (lines.len() as i32 * line_height).max(line_height);
        let mut surface = Surface::new(w, h);
        let mut y = 0;
        for line in lines {
            let mut x = 0;
            for ch in line {
                ttf.draw_glyph(&mut surface, ch, x, y + ttf.ascent(), font.off_color);
                x += ttf.advance(ch) + 2;
            }
            y += line_height;
        }
        Some(surface)
    }

    pub fn setup_text_info(&mut self) {
        self.gfx.text_info.num_of_cells = 1;
        self.gfx.text_info.trans_mode = TRANS_STRING;
        self.gfx
            .text_info
            .alloc_image(self.screen_width, self.screen_height);
        self.gfx.text_info.fill(0, 0, 0, 0);
    }

    pub fn cursor_rect(&self) -> Rect {
        Rect::new(
            self.sentence_font.x(),
            self.sentence_font.y(),
            self.sentence_font.pitch_xy[0] / 2,
            self.sentence_font.pitch_xy[1],
        )
    }

    pub fn text_color(&self) -> [u8; 3] {
        self.sentence_font.color
    }

    pub fn set_text_color(&mut self, c: [u8; 3]) {
        self.sentence_font.color = c;
    }

    pub fn text_window_color(&self) -> u32 {
        color3_to_rgb(self.sentence_font.window_color)
    }

    pub fn fill_text_window(&mut self) {
        let rect = self.window_rect();
        let color = argb(0xff, 0, 0, 0);
        self.gfx.text_info.fill_rect(rect, color);
    }

    pub fn is_yoko(&self) -> bool {
        self.sentence_font.tateyoko_mode == YOKO_MODE
    }

    pub fn text_control_marker_left() -> char {
        LEFT_PAREN as char
    }
}
