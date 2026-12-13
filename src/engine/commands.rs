//! Core script-language commands and the command dispatcher.
//!
//! Port of `ScriptParser_command.cpp`.  Graphics/audio/system commands are in
//! `commands_visual.rs`, reached through [`Engine::parse_label_command`].

use super::*;
use crate::input::{SDLK_ESCAPE, SDLK_RETURN, SDLK_SPACE};
use crate::script_handler::{
    parse_color, skip_space, END_COMMA, VAR_ARRAY, VAR_CONST, VAR_INT, VAR_NONE, VAR_PTR, VAR_STR,
};
use std::time::{SystemTime, UNIX_EPOCH};

impl Engine {
    /// Dispatches the current token (port of `ONScripterLabel::parseLine` and
    /// `ScriptParser::parseLine`).
    pub fn parse_line(&mut self) -> u32 {
        let mut cmd = self.script_h.get_string_buffer().to_vec();
        if cmd.is_empty() {
            return RET_CONTINUE | RET_EOL;
        }
        if self.script_h.is_text() {
            self.script_h.current_cmd_type = crate::script_handler::CMD_TEXT;
            return self.text_command();
        }
        if cmd[0] == b'\n' || cmd[0] == b';' || cmd[0] == b':' || cmd[0] == b'*' {
            return RET_CONTINUE | RET_EOL;
        }
        if cmd[0] == b'_' {
            cmd.remove(0);
        }
        let cmd_str = match std::str::from_utf8(&cmd) {
            Ok(s) => s.to_string(),
            Err(_) => return RET_CONTINUE,
        };
        self.script_h.current_cmd = cmd.clone();
        self.script_h.current_cmd_type = crate::script_handler::CMD_BUILTIN;

        // User-defined commands.
        if let Some(name) = cmd_str.chars().next() {
            if name.is_ascii_lowercase() && self.user_funcs.iter().any(|f| f == &cmd) {
                let next = self.script_h.get_next();
                self.gosub_real(&cmd, next, false, CLICK_NONE, false);
                self.script_h.current_cmd_type = crate::script_handler::CMD_USERDEF;
                return RET_CONTINUE;
            }
        }

        // Voice shortcuts: vNUM / dvNUM / mvNUM.
        if cmd.len() > 1 && cmd[0] == b'v' && cmd[1].is_ascii_digit() {
            return self.cmd_voice(cmd_str.as_bytes(), 1, "wav");
        }
        if cmd.len() > 2 && cmd[0] == b'd' && cmd[1] == b'v' && cmd[2].is_ascii_digit() {
            return self.cmd_voice(cmd_str.as_bytes(), 2, "wav");
        }
        if cmd.len() > 2 && cmd[0] == b'm' && cmd[1] == b'v' && cmd[2].is_ascii_digit() {
            return self.cmd_voice(cmd_str.as_bytes(), 2, "mp3");
        }

        match cmd_str.as_str() {
            /* flow control */
            "goto" => self.cmd_goto(),
            "gosub" => self.cmd_gosub(),
            "return" => self.cmd_return(),
            "jumpf" => {
                let mut p = self.script_h.get_next();
                while p < self.script_h.script_buffer.len()
                    && self.script_h.script_buffer[p] != b'~'
                    && self.script_h.script_buffer[p] != 0
                {
                    p += 1;
                }
                if self.script_h.script_buffer.get(p) == Some(&b'~') {
                    p += 1;
                }
                self.script_h.set_current(p);
                RET_CONTINUE
            }
            "jumpb" => {
                if let Some(p) = self.last_tilde_next {
                    self.script_h.set_current(p);
                }
                RET_CONTINUE
            }
            "tablegoto" => {
                let no = self.script_h.read_int();
                let mut count = 0;
                while self.script_h.get_end_status() & END_COMMA != 0 {
                    let mut label = self.script_h.read_label();
                    if label.first() == Some(&b'*') {
                        label.remove(0);
                    }
                    if count == no {
                        self.set_current_label(&label);
                        break;
                    }
                    count += 1;
                }
                RET_CONTINUE
            }
            "skipoff" => {
                self.skip_mode = SKIP_NONE;
                RET_CONTINUE
            }
            "effectskip" => {
                self.effect_cut_flag = true;
                RET_CONTINUE
            }
            "linkcolor" => {
                let a = self.read_color_str();
                let b = self.read_color_str();
                let _ = (a, b);
                RET_CONTINUE
            }
            "setcursor" | "abssetcursor" => {
                let _ = self.script_h.read_int();
                let _ = self.script_h.read_str();
                let _ = self.script_h.read_int();
                let _ = self.script_h.read_int();
                RET_CONTINUE
            }
            "seteffectspeed" => {
                let no = self.script_h.read_int();
                self.effectspeed = match no {
                    1 => EFFECTSPEED_QUICKER,
                    2 => EFFECTSPEED_INSTANT,
                    _ => EFFECTSPEED_NORMAL,
                };
                RET_CONTINUE
            }
            "tal" => {
                let _ = self.script_h.read_name();
                RET_CONTINUE
            }
            "texec" => {
                if self.text_state.textgosub_clickstr_state == CLICK_NEWPAGE {
                    self.new_page(true);
                    self.clickstr_state = CLICK_NONE;
                }
                RET_CONTINUE
            }
            "textbtnstart" => {
                let _ = self.script_h.read_int();
                RET_CONTINUE
            }
            "textbtnoff" => {
                self.gfx.txtbtn_show = false;
                RET_CONTINUE
            }
            "textexbtn" => {
                let _ = self.script_h.read_str();
                RET_CONTINUE
            }
            "if" => self.cmd_if(false),
            "notif" => self.cmd_if(true),
            "for" => self.cmd_for(),
            "next" => self.cmd_next(),
            "break" => {
                self.break_flag = true;
                RET_CONTINUE
            }
            "getparam" => self.cmd_getparam(),
            "skip" => self.cmd_skip(),
            "defsub" | "luasub" => self.cmd_defsub(),
            "luacall" => {
                self.script_h.read_label();
                RET_CONTINUE
            }

            /* variables */
            "mov" | "movl" | "mov3" | "mov4" | "mov5" | "mov6" | "mov7" | "mov8" | "mov9"
            | "mov10" => self.cmd_mov(&cmd_str),
            "add" => self.cmd_arith("add"),
            "sub" => self.cmd_arith("sub"),
            "mul" => self.cmd_arith("mul"),
            "div" => self.cmd_arith("div"),
            "mod" => self.cmd_arith("mod"),
            "inc" => self.cmd_incdec(1),
            "dec" => self.cmd_incdec(-1),
            "rnd" | "rnd2" => self.cmd_rnd(&cmd_str),
            "itoa" | "itoa2" => self.cmd_itoa(&cmd_str),
            "atoi" => self.cmd_atoi(),
            "len" => self.cmd_len(),
            "cmp" => self.cmd_cmp(),
            "mid" => self.cmd_mid(),
            "dim" => {
                self.script_h.declare_dim();
                RET_CONTINUE
            }
            "numalias" => {
                self.script_h.read_name();
                let name = self.script_h.save_string_buffer();
                let no = self.script_h.read_int();
                self.script_h.add_num_alias(&name, no);
                RET_CONTINUE
            }
            "stralias" => {
                let name = self.script_h.read_name();
                let value = self.script_h.read_str();
                self.script_h.add_str_alias(&name, &value);
                RET_CONTINUE
            }
            "intlimit" => {
                let no = self.script_h.read_int();
                let lower = self.script_h.read_int();
                let upper = self.script_h.read_int();
                let vd = self.script_h.get_variable_data_mut(no);
                vd.num_limit_flag = true;
                vd.num_limit_lower = lower;
                vd.num_limit_upper = upper;
                RET_CONTINUE
            }
            "sin" | "cos" | "tan" => self.cmd_trig(&cmd_str),
            "date" => self.cmd_date(),
            "time" => {
                self.script_h.read_int();
                let secs = SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .map(|d| d.as_secs())
                    .unwrap_or(0);
                self.script_h.set_int(
                    &self.script_h.current_variable.clone(),
                    (secs % 86400) as i32,
                    0,
                );
                RET_CONTINUE
            }

            /* definitions / text configuration */
            "english" => {
                self.english_mode = true;
                self.script_h.set_english_mode(true);
                RET_CONTINUE
            }
            "zenkakko" => {
                self.zenkakko_flag = true;
                RET_CONTINUE
            }
            "pagetag" => {
                self.pagetag_flag = true;
                RET_CONTINUE
            }
            "rubyon" | "rubyon2" => {
                self.rubyon_flag = true;
                self.script_h.read_int();
                self.rubyon2_flag = cmd_str == "rubyon2";
                RET_CONTINUE
            }
            "rubyoff" => {
                self.rubyon_flag = false;
                RET_CONTINUE
            }
            "roff" => {
                self.script_h.read_name();
                self.rubyon_flag = false;
                RET_CONTINUE
            }
            "textgosub" => {
                self.textgosub_label = Some(self.script_h.read_str());
                self.script_h.enable_textgosub(true);
                if self.ignore_textgosub_newline {
                    self.script_h.ignore_textgosub_newline = true;
                }
                RET_CONTINUE
            }
            "pretextgosub" => {
                self.pretextgosub_label = Some(self.script_h.read_str());
                RET_CONTINUE
            }
            "loadgosub" => {
                self.loadgosub_label = Some(self.script_h.read_str());
                RET_CONTINUE
            }
            "rgosub" => {
                self.rgosub_label = Some(self.script_h.read_str());
                self.script_h.enable_rgosub(true);
                RET_CONTINUE
            }
            "clickstr" => {
                let list = self.script_h.read_str();
                self.clickstr_line = self.script_h.read_int();
                self.script_h.set_clickstr(&list);
                RET_CONTINUE
            }
            "clickvoice" => {
                for i in 0..2 {
                    self.clickvoice_files[i] = Some(self.script_h.read_str());
                }
                RET_CONTINUE
            }
            "selectvoice" => {
                for i in 0..3 {
                    self.selectvoice_files[i] = Some(self.script_h.read_str());
                }
                RET_CONTINUE
            }
            "menuselectvoice" => {
                for i in 0..7 {
                    self.menuselectvoice_files[i] = Some(self.script_h.read_str());
                }
                RET_CONTINUE
            }
            "linepage" | "linepage2" => {
                self.linepage_mode = if cmd_str == "linepage2" {
                    self.clickstr_line = self.script_h.read_int();
                    2
                } else {
                    1
                };
                self.script_h.set_linepage(true);
                RET_CONTINUE
            }
            "clickskippage" => {
                self.clickskippage_flag = true;
                RET_CONTINUE
            }
            "defaultspeed" => {
                for i in 0..3 {
                    self.default_text_speed[i] = self.script_h.read_int();
                }
                RET_CONTINUE
            }
            "defaultfont" => {
                let f = self.script_h.read_str();
                self.default_font = Some(f);
                RET_CONTINUE
            }
            "shadedistance" => {
                self.shade_distance[0] = self.script_h.read_int();
                self.shade_distance[1] = self.script_h.read_int();
                RET_CONTINUE
            }
            "underline" => {
                self.underline_value = self.script_h.read_int();
                RET_CONTINUE
            }
            "tateyoko" => {
                self.tateyoko_mode = self.script_h.read_int();
                self.sentence_font.set_tateyoko_mode(self.tateyoko_mode);
                RET_CONTINUE
            }
            "humanez" | "humanz" => {
                self.z_order = self.script_h.read_int();
                RET_CONTINUE
            }
            "humanpos" => {
                for i in 0..3 {
                    self.humanpos[i] = self.script_h.read_int();
                }
                RET_CONTINUE
            }
            "humanorder" => {
                for i in 0..3 {
                    self.gfx.human_order[i] = self.script_h.read_int();
                }
                RET_CONTINUE
            }

            /* effects / transitions */
            "effect" | "windoweffect" => self.cmd_effect(&cmd_str),
            "effectblank" => {
                self.effect_blank = self.script_h.read_int();
                RET_CONTINUE
            }
            "effectcut" => {
                self.effect_cut_flag = true;
                RET_CONTINUE
            }
            "transmode" => {
                self.trans_mode = self.script_h.read_int();
                RET_CONTINUE
            }
            "setlayer" => {
                self.script_h.read_int();
                self.script_h.read_int();
                RET_CONTINUE
            }
            "automode" => {
                self.mode_ext_flag = true;
                RET_CONTINUE
            }
            "mode_wave_demo" => {
                self.mode_wave_demo_flag = true;
                RET_CONTINUE
            }
            "mode_saya" => {
                self.mode_saya_flag = true;
                RET_CONTINUE
            }
            "mode_ext" => {
                self.mode_ext_flag = true;
                RET_CONTINUE
            }

            /* archives */
            "nsa" => self.cmd_nsa(false),
            "ns2" => self.cmd_nsa_with_offset(1),
            "ns3" => self.cmd_nsa_with_offset(2),
            "sar" => self.cmd_nsa(true),
            "nsadir" | "addnsadir" => {
                let dir = self.script_h.read_str();
                self.nsa_path.add(&bytes_to_string(&dir));
                self.open_nsa();
                RET_CONTINUE
            }
            "arc" => {
                let name = self.script_h.read_str();
                let _ = name;
                RET_CONTINUE
            }

            /* menu / save configuration */
            "rmenu" => self.cmd_rmenu(),
            "savename" => {
                self.save_menu_name = Some(self.script_h.read_str());
                if self.script_h.get_end_status() & END_COMMA != 0 {
                    self.load_menu_name = Some(self.script_h.read_str());
                }
                if self.script_h.get_end_status() & END_COMMA != 0 {
                    self.save_item_name = Some(self.script_h.read_str());
                }
                RET_CONTINUE
            }
            "savenumber" => {
                self.num_save_file = self.script_h.read_int().max(1) as u32;
                RET_CONTINUE
            }
            "savedir" => {
                let dir = self.script_h.read_str();
                self.script_h.set_savedir(&bytes_to_string(&dir));
                RET_CONTINUE
            }
            "menusetwindow" => {
                self.menu_font.ttf_font = None;
                self.menu_font.font_size_xy[0] = self.script_h.read_int();
                self.menu_font.font_size_xy[1] = self.script_h.read_int();
                self.menu_font.pitch_xy[0] =
                    self.script_h.read_int() + self.menu_font.font_size_xy[0];
                self.menu_font.pitch_xy[1] =
                    self.script_h.read_int() + self.menu_font.font_size_xy[1];
                self.menu_font.is_bold = self.script_h.read_int() != 0;
                self.menu_font.is_shadow = self.script_h.read_int() != 0;
                if self.script_h.get_end_status() & END_COMMA != 0 {
                    let s = self.read_color_str();
                    if let Some(c) = parse_color(&s) {
                        self.menu_font.window_color = c;
                    }
                }
                RET_CONTINUE
            }
            "menuselectcolor" => {
                let s = self.read_color_str();
                if let Some(c) = parse_color(&s) {
                    self.menu_font.on_color = c;
                }
                let s = self.read_color_str();
                if let Some(c) = parse_color(&s) {
                    self.menu_font.off_color = c;
                }
                let s = self.read_color_str();
                if let Some(c) = parse_color(&s) {
                    self.menu_font.nofile_color = c;
                }
                RET_CONTINUE
            }
            "selectcolor" => {
                let s = self.read_color_str();
                if let Some(c) = parse_color(&s) {
                    self.sentence_font.on_color = c;
                }
                let s = self.read_color_str();
                if let Some(c) = parse_color(&s) {
                    self.sentence_font.off_color = c;
                }
                RET_CONTINUE
            }
            "lookbacksp" => {
                self.lookback_sp[0] = self.script_h.read_int();
                self.lookback_sp[1] = self.script_h.read_int();
                RET_CONTINUE
            }
            "lookbackcolor" => {
                let s = self.read_color_str();
                if let Some(c) = parse_color(&s) {
                    self.lookback_color = c;
                }
                RET_CONTINUE
            }
            "setkinsoku" => {
                let start = self.script_h.read_str();
                let end = self.script_h.read_str();
                self.set_kinsoku(&start, &end, false);
                RET_CONTINUE
            }
            "addkinsoku" => {
                let start = self.script_h.read_str();
                let end = self.script_h.read_str();
                self.set_kinsoku(&start, &end, true);
                RET_CONTINUE
            }

            /* flags */
            "globalon" => {
                self.globalon_flag = true;
                RET_CONTINUE
            }
            "labellog" => {
                self.labellog_flag = true;
                RET_CONTINUE
            }
            "filelog" => {
                self.filelog_flag = true;
                RET_CONTINUE
            }
            "kidokuskip" => {
                self.kidokuskip_flag = true;
                self.script_h.load_kidoku_data();
                RET_CONTINUE
            }
            "kidokumode" => {
                self.kidokumode_flag = self.script_h.read_int() == 1;
                RET_CONTINUE
            }
            "errorsave" => {
                self.errorsave = true;
                RET_CONTINUE
            }
            "usewheel" => {
                self.usewheel_flag = true;
                RET_CONTINUE
            }
            "useescspc" => {
                self.useescspc_flag = true;
                RET_CONTINUE
            }
            "btnnowindowerase" => {
                self.btnnowindowerase_flag = true;
                RET_CONTINUE
            }
            "windowback" => {
                self.windowback_flag = true;
                RET_CONTINUE
            }
            "windowchip" => {
                self.windowchip_sprite_no = self.script_h.read_int();
                RET_CONTINUE
            }
            "maxkaisoupage" => {
                let n = self.script_h.read_int();
                if n > 0 {
                    self.text_state
                        .pages
                        .resize((n + 1) as usize, Page::default());
                }
                RET_CONTINUE
            }
            "defvoicevol" => {
                self.voice_volume = self.script_h.read_int();
                RET_CONTINUE
            }
            "defsevol" => {
                self.se_volume = self.script_h.read_int();
                RET_CONTINUE
            }
            "defmp3vol" | "defbgmvol" => {
                self.music_volume = self.script_h.read_int();
                RET_CONTINUE
            }
            "dsound" => {
                self.script_h.read_int();
                RET_CONTINUE
            }
            "versionstr" => {
                let _ = self.script_h.read_str();
                RET_CONTINUE
            }
            "spi" | "soundpressplgin" => {
                let _ = self.script_h.read_str();
                let _ = self.script_h.read_int();
                let _ = self.script_h.read_int();
                let _ = self.script_h.read_int();
                RET_CONTINUE
            }

            _ => self.parse_label_command(&cmd_str),
        }
    }

    /* ---------------------------------------- */
    /* helpers                                  */

    pub fn read_color_str(&mut self) -> Vec<u8> {
        if self.allow_color_type_only {
            let mut is_color = false;
            let s = self.script_h.read_color(Some(&mut is_color));
            if is_color {
                s
            } else {
                self.script_h.read_str()
            }
        } else {
            let s = self.script_h.read_str();
            if s.first() == Some(&b'#') {
                s
            } else {
                s
            }
        }
    }

    pub fn set_kinsoku(&mut self, start: &[u8], end: &[u8], add: bool) {
        if !add {
            self.start_kinsoku.clear();
            self.end_kinsoku.clear();
        }
        let mut i = 0;
        while i + 1 < start.len() {
            self.start_kinsoku.push([start[i], start[i + 1]]);
            i += 2;
        }
        if i < start.len() {
            self.start_kinsoku.push([start[i], 0]);
        }
        let mut i = 0;
        while i + 1 < end.len() {
            self.end_kinsoku.push([end[i], end[i + 1]]);
            i += 2;
        }
        if i < end.len() {
            self.end_kinsoku.push([end[i], 0]);
        }
    }

    fn peek_operator(&self) -> (u8, usize, usize) {
        let sb = &self.script_h.script_buffer;
        let mut p = self.script_h.next_script;
        skip_space(sb, &mut p);
        let c = *sb.get(p).unwrap_or(&0);
        let c2 = *sb.get(p + 1).unwrap_or(&0);
        if matches!(
            (c, c2),
            (b'>', b'=') | (b'<', b'=') | (b'=', b'=') | (b'!', b'=') | (b'<', b'>')
        ) {
            (c, 2, p)
        } else {
            (c, 1, p)
        }
    }

    fn cmd_voice(&mut self, _cmd: &[u8], skip: usize, ext: &str) -> u32 {
        let token = self.script_h.get_string_buffer().to_vec();
        let suffix = String::from_utf8_lossy(&token[skip..]).to_string();
        let name = format!("voice{}{}.{}", std::path::MAIN_SEPARATOR, suffix, ext);
        self.play_sound_by_name(&name, false, super::MIX_WAVE_CHANNEL_INDEX);
        RET_CONTINUE
    }

    /* ---------------------------------------- */
    /* flow                                     */

    fn cmd_goto(&mut self) -> u32 {
        let mut label = self.script_h.read_label();
        if label.first() == Some(&b'*') {
            label.remove(0);
        }
        self.set_current_label(&label);
        RET_CONTINUE
    }

    fn cmd_gosub(&mut self) -> u32 {
        let mut label = self.script_h.read_label();
        if label.first() == Some(&b'*') {
            label.remove(0);
        }
        let next = self.script_h.get_next();
        self.gosub_real(&label, next, false, CLICK_NONE, false);
        RET_CONTINUE
    }

    fn cmd_return(&mut self) -> u32 {
        let nest = match self.nests.pop() {
            Some(n) => n,
            None => {
                self.error_and_cont("return: not in gosub");
                return RET_CONTINUE;
            }
        };
        self.script_h.set_current(nest.next_script);
        if nest.textgosub_flag {
            self.string_buffer_offset = self.script_h.pop_string_buffer().max(0) as usize;
        }
        if self.rgosub_label.is_some() && nest.rgosub_click_state != CLICK_NONE {
            self.script_h.is_rgosub_click = true;
            self.script_h.rgosub_click_newpage = nest.rgosub_click_state == CLICK_NEWPAGE;
            self.script_h.rgosub_1byte_mode = nest.rgosub_1byte_mode;
        }
        RET_CONTINUE
    }

    fn cmd_if(&mut self, notif: bool) -> u32 {
        let mut condition_flag = false;
        let mut condition_status = 0; // 0 none, 1 and, 2 or
        loop {
            let mut f;
            if self.script_h.compare_string(b"fchk") {
                self.script_h.read_name();
                let name = self.script_h.read_str();
                f = !name.is_empty()
                    && self.script_h.find_and_add_log(
                        crate::script_handler::FILE_LOG,
                        &name,
                        false,
                    );
            } else if self.script_h.compare_string(b"lchk") {
                self.script_h.read_name();
                let mut name = self.script_h.read_label();
                if name.first() == Some(&b'*') {
                    name.remove(0);
                }
                f = self
                    .script_h
                    .find_and_add_log(crate::script_handler::LABEL_LOG, &name, false);
            } else {
                let start = self.script_h.get_next();
                let left = self.script_h.read_int();
                let is_num = self.script_h.current_variable.type_ & (VAR_INT | VAR_ARRAY) != 0;
                let (op, op_len, op_pos) = self.peek_operator();
                if is_num {
                    self.script_h.set_current(op_pos + op_len);
                    let right = self.script_h.read_int();
                    f = compare_int(op, left, right);
                } else {
                    self.script_h.set_current(start);
                    let a = self.script_h.read_str();
                    let (op, op_len, op_pos) = self.peek_operator();
                    self.script_h.set_current(op_pos + op_len);
                    let b = self.script_h.read_str();
                    let val = match a.cmp(&b) {
                        std::cmp::Ordering::Less => -1,
                        std::cmp::Ordering::Equal => 0,
                        std::cmp::Ordering::Greater => 1,
                    };
                    f = compare_int(op, val, 0);
                }
            }
            if notif {
                f = !f;
            }
            condition_flag |= f;
            let (c, p_or, p_and) = {
                let sb = &self.script_h.script_buffer;
                let mut p = self.script_h.next_script;
                skip_space(sb, &mut p);
                let c = *sb.get(p).unwrap_or(&0);
                let mut p_or = p;
                while *sb.get(p_or).unwrap_or(&0) == b'|' {
                    p_or += 1;
                }
                let mut p_and = p;
                while *sb.get(p_and).unwrap_or(&0) == b'&' {
                    p_and += 1;
                }
                (c, p_or, p_and)
            };
            if c == b'|' {
                if condition_status == 1 {
                    self.error_and_cont("if: using & and | at the same time is not supported.");
                }
                self.script_h.set_current(p_or);
                condition_status = 2;
                continue;
            }
            if (condition_status == 2 && !condition_flag) || (condition_status != 2 && !f) {
                return RET_SKIP_LINE;
            }
            if c == b'&' {
                if condition_status == 2 {
                    self.error_and_cont("if: using & and | at the same time is not supported.");
                }
                self.script_h.set_current(p_and);
                condition_status = 1;
                continue;
            }
            break;
        }
        RET_CONTINUE
    }

    fn cmd_for(&mut self) -> u32 {
        let mut nest = NestInfo {
            nest_mode: 1,
            step: 1,
            ..Default::default()
        };
        self.script_h.read_variable(false);
        if self.script_h.current_variable.type_ != VAR_INT {
            self.error_and_cont("for: no integer variable.");
        }
        nest.var_no = self.script_h.current_variable.var_no;
        let var_info = self.script_h.current_variable.clone();
        if !self.script_h.compare_string(b"=") {
            self.error_and_cont("for: missing '='");
        }
        let p = self.script_h.get_next() + 1;
        self.script_h.set_current(p);
        let from = self.script_h.read_int();
        self.script_h.set_int(&var_info, from, 0);
        if !self.script_h.compare_string(b"to") {
            self.error_and_cont("for: missing 'to'");
        }
        self.script_h.read_name();
        nest.to = self.script_h.read_int();
        if self.script_h.compare_string(b"step") {
            self.script_h.read_name();
            nest.step = self.script_h.read_int();
        }
        self.break_flag = (nest.step > 0 && from > nest.to) || (nest.step < 0 && from < nest.to);
        nest.next_script = self.script_h.get_next();
        self.nests.push(nest);
        RET_CONTINUE
    }

    fn cmd_next(&mut self) -> u32 {
        let top_is_for = self.nests.last().map(|n| n.nest_mode == 1).unwrap_or(false);
        if !top_is_for {
            self.error_and_cont("next: not in for loop");
            self.break_flag = false;
            return RET_CONTINUE;
        }
        let (var_no, to, step, next_script) = {
            let n = self.nests.last().unwrap();
            (n.var_no, n.to, n.step, n.next_script)
        };
        if !self.break_flag {
            let val = self.script_h.get_variable_data(var_no).num;
            self.script_h.set_num_variable(var_no, val + step);
        }
        let val = self.script_h.get_variable_data(var_no).num;
        if self.break_flag || (step > 0 && val > to) || (step < 0 && val < to) {
            self.break_flag = false;
            self.nests.pop();
        } else {
            self.script_h.set_current(next_script);
        }
        RET_CONTINUE
    }

    fn cmd_getparam(&mut self) -> u32 {
        if self.nests.is_empty() {
            self.error_and_cont("getparam: not in a subroutine");
            return RET_CONTINUE;
        }
        let next_script = self.nests.last().unwrap().next_script;
        self.script_h.push_current(next_script);
        loop {
            self.script_h.read_variable(false);
            self.script_h.push_variable();
            let vi = self.script_h.pushed_variable.clone();
            self.script_h.push_current(next_script);
            if vi.type_ & VAR_PTR != 0 {
                self.script_h.read_variable(false);
                let no = self.script_h.current_variable.var_no;
                self.script_h.set_int(&vi, no, 0);
            } else if vi.type_ & (VAR_INT | VAR_ARRAY) != 0 {
                let v = self.script_h.read_int();
                self.script_h.set_int(&vi, v, 0);
            } else if vi.type_ & VAR_STR != 0 {
                let s = self.script_h.read_str();
                self.script_h.set_str_variable(vi.var_no, Some(s));
            }
            let end = self.script_h.get_end_status();
            let ns = self.script_h.get_next();
            self.script_h.pop_current();
            if let Some(n) = self.nests.last_mut() {
                n.next_script = ns;
            }
            if end & END_COMMA == 0 {
                break;
            }
        }
        RET_CONTINUE
    }

    fn cmd_skip(&mut self) -> u32 {
        let delta = self.script_h.read_int();
        let line = self.current_label.start_line + self.current_line + delta;
        let addr = self.script_h.get_address_by_line(line);
        self.script_h.set_current(addr);
        RET_CONTINUE
    }

    fn cmd_defsub(&mut self) -> u32 {
        let name = self.script_h.read_name();
        if !name.is_empty() {
            self.user_funcs.push(name);
        }
        RET_CONTINUE
    }

    /* ---------------------------------------- */
    /* variables                                */

    fn cmd_mov(&mut self, cmd: &str) -> u32 {
        let count = if cmd == "mov10" {
            10
        } else if cmd == "movl" {
            -1
        } else if cmd.len() == 4 {
            (cmd.as_bytes()[3] - b'0') as i32
        } else {
            1
        };
        self.script_h.read_variable(false);
        let ty = self.script_h.current_variable.type_;
        if ty & (VAR_INT | VAR_ARRAY) != 0 {
            self.script_h.push_variable();
            let vi = self.script_h.pushed_variable.clone();
            let mut loop_flag = self.script_h.get_end_status() & END_COMMA != 0;
            let mut i = 0;
            while (count == -1 || i < count) && loop_flag {
                let val = self.script_h.read_int();
                loop_flag = self.script_h.get_end_status() & END_COMMA != 0;
                self.script_h.set_int(&vi, val, i);
                i += 1;
            }
        } else if ty & VAR_STR != 0 {
            self.script_h.push_variable();
            let no = self.script_h.pushed_variable.var_no;
            let s = self.script_h.read_str();
            self.script_h.set_str_variable(no, Some(s));
        } else {
            self.error_and_cont("mov: no variable");
        }
        RET_CONTINUE
    }

    fn cmd_arith(&mut self, op: &str) -> u32 {
        let left = self.script_h.read_int();
        self.script_h.push_variable();
        let vi = self.script_h.pushed_variable.clone();
        let right = self.script_h.read_int();
        let val = match op {
            "add" => left.wrapping_add(right),
            "sub" => left.wrapping_sub(right),
            "mul" => left.wrapping_mul(right),
            "div" => {
                if right == 0 {
                    0
                } else {
                    left / right
                }
            }
            _ => {
                if right == 0 {
                    0
                } else {
                    left % right
                }
            }
        };
        self.script_h.set_int(&vi, val, 0);
        RET_CONTINUE
    }

    fn cmd_incdec(&mut self, delta: i32) -> u32 {
        let val = self.script_h.read_int();
        let vi = self.script_h.current_variable.clone();
        self.script_h.set_int(&vi, val + delta, 0);
        RET_CONTINUE
    }

    fn cmd_rnd(&mut self, cmd: &str) -> u32 {
        self.script_h.read_int();
        self.script_h.push_variable();
        let vi = self.script_h.pushed_variable.clone();
        let max = self.script_h.read_int();
        let seed = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.subsec_nanos() as u64)
            .unwrap_or(1)
            .wrapping_add(self.script_h.game_hash as u64);
        let val = if max <= 0 {
            0
        } else if cmd == "rnd2" {
            (seed % (max as u64 + 1)) as i32
        } else {
            (seed % max as u64) as i32
        };
        self.script_h.set_int(&vi, val, 0);
        RET_CONTINUE
    }

    fn cmd_itoa(&mut self, cmd: &str) -> u32 {
        self.script_h.read_variable(false);
        let no = self.script_h.current_variable.var_no;
        let val = self.script_h.read_int();
        let s = if cmd == "itoa2" {
            self.script_h.get_string_from_integer(val, -1, false, true)
        } else {
            val.to_string().into_bytes()
        };
        self.script_h.set_str_variable(no, Some(s));
        RET_CONTINUE
    }

    fn cmd_atoi(&mut self) -> u32 {
        self.script_h.read_int();
        self.script_h.push_variable();
        let vi = self.script_h.pushed_variable.clone();
        let s = self.script_h.read_str();
        let v = bytes_to_string(&s).trim().parse::<i32>().unwrap_or(0);
        self.script_h.set_int(&vi, v, 0);
        RET_CONTINUE
    }

    fn cmd_len(&mut self) -> u32 {
        self.script_h.read_int();
        self.script_h.push_variable();
        let vi = self.script_h.pushed_variable.clone();
        let s = self.script_h.read_str();
        self.script_h.set_int(&vi, s.len() as i32, 0);
        RET_CONTINUE
    }

    fn cmd_cmp(&mut self) -> u32 {
        self.script_h.read_int();
        self.script_h.push_variable();
        let vi = self.script_h.pushed_variable.clone();
        let a = self.script_h.read_str();
        let b = self.script_h.read_str();
        let v = match a.cmp(&b) {
            std::cmp::Ordering::Less => -1,
            std::cmp::Ordering::Equal => 0,
            std::cmp::Ordering::Greater => 1,
        };
        self.script_h.set_int(&vi, v, 0);
        RET_CONTINUE
    }

    fn cmd_mid(&mut self) -> u32 {
        self.script_h.read_str();
        let no = self.script_h.current_variable.var_no;
        let src = self.script_h.read_str();
        let start = self.script_h.read_int().max(0) as usize;
        let len = self.script_h.read_int().max(0) as usize;
        let out = if start >= src.len() {
            Vec::new()
        } else {
            let end = (start + len).min(src.len());
            src[start..end].to_vec()
        };
        self.script_h.set_str_variable(no, Some(out));
        RET_CONTINUE
    }

    fn cmd_trig(&mut self, cmd: &str) -> u32 {
        self.script_h.read_int();
        self.script_h.push_variable();
        let vi = self.script_h.pushed_variable.clone();
        let deg = self.script_h.read_int();
        let rad = std::f64::consts::PI * deg as f64 / 180.0;
        let v = match cmd {
            "sin" => rad.sin(),
            "cos" => rad.cos(),
            _ => rad.tan(),
        };
        self.script_h.set_int(&vi, (v * 1000.0) as i32, 0);
        RET_CONTINUE
    }

    fn cmd_date(&mut self) -> u32 {
        // A small civil-date conversion from the Unix timestamp.
        let secs = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0);
        let days = secs / 86400;
        let (year, month, day) = civil_from_days(days);
        self.script_h.read_int();
        let vi = self.script_h.current_variable.clone();
        self.script_h.set_int(&vi, (year % 100) as i32, 0);
        self.script_h.read_int();
        let vi = self.script_h.current_variable.clone();
        self.script_h.set_int(&vi, month as i32, 0);
        self.script_h.read_int();
        let vi = self.script_h.current_variable.clone();
        self.script_h.set_int(&vi, day as i32, 0);
        RET_CONTINUE
    }

    /* ---------------------------------------- */
    /* effects, archives, rmenu                 */

    fn cmd_effect(&mut self, cmd: &str) -> u32 {
        if cmd == "windoweffect" {
            self.read_effect_into_window();
        } else {
            let no = self.script_h.read_int();
            let effect = self.script_h.read_int();
            let duration = if self.script_h.get_end_status() & END_COMMA != 0 {
                self.script_h.read_int()
            } else {
                0
            };
            let anim_name = if self.script_h.get_end_status() & END_COMMA != 0 {
                Some(self.script_h.read_str())
            } else {
                None
            };
            let mut e = EffectLink {
                no,
                effect,
                duration,
                anim: AnimationInfo::new(),
            };
            if let Some(name) = anim_name {
                e.anim.set_image_name(&name);
            }
            if let Some(existing) = self.gfx.effects.iter_mut().find(|x| x.no == no) {
                *existing = e;
            } else {
                self.gfx.effects.push(e);
            }
        }
        RET_CONTINUE
    }

    fn read_effect_into_window(&mut self) {
        let effect = self.script_h.read_int();
        let duration = if self.script_h.get_end_status() & END_COMMA != 0 {
            self.script_h.read_int()
        } else {
            0
        };
        self.gfx.window_effect.effect = effect;
        self.gfx.window_effect.duration = duration;
    }

    fn cmd_nsa(&mut self, _sar: bool) -> u32 {
        self.open_nsa();
        RET_CONTINUE
    }

    fn cmd_nsa_with_offset(&mut self, off: i32) -> u32 {
        self.nsa_offset = off;
        self.open_nsa();
        RET_CONTINUE
    }

    pub fn open_nsa(&mut self) {
        let mut reader =
            NsaReader::new_with_args(self.archive_path.clone(), self.nsa_offset, self.key_table);
        let nsa_paths = self.nsa_path.get_all_paths();
        let path = if nsa_paths.is_empty() {
            self.archive_path.get_all_paths()
        } else {
            nsa_paths
        };
        if reader.open(Some(&path)).is_err() {
            self.error_and_cont("nsa: couldn't open any NSA archives");
        }
        self.reader = Box::new(reader);
    }

    fn cmd_rmenu(&mut self) -> u32 {
        self.gfx.rmenu_links.clear();
        loop {
            let text = self.script_h.read_str();
            let name = self.script_h.read_name();
            let call = match name.as_slice() {
                b"skip" => SYSTEM_SKIP,
                b"reset" => SYSTEM_RESET,
                b"save" => SYSTEM_SAVE,
                b"load" => SYSTEM_LOAD,
                b"lookback" => SYSTEM_LOOKBACK,
                b"windowerase" => SYSTEM_WINDOWERASE,
                b"rmenu" => SYSTEM_MENU,
                b"automode" => SYSTEM_AUTOMODE,
                b"end" => SYSTEM_END,
                _ => -1,
            };
            self.gfx.rmenu_links.push(RMenuLink {
                label: Some(text),
                system_call_no: call,
            });
            if self.script_h.get_end_status() & END_COMMA == 0 {
                break;
            }
        }
        RET_CONTINUE
    }
}

fn compare_int(op: u8, left: i32, right: i32) -> bool {
    match op {
        b'>' => left > right,
        b'<' => left < right,
        b'=' => left == right,
        _ => false,
    }
}

/// Converts days since 1970-01-01 to (year, month, day) in the proleptic
/// Gregorian calendar (Howard Hinnant's algorithm).
fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = (z - era * 146097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

// Referenced to keep the imports meaningful and allow future expansion.
#[allow(dead_code)]
fn _unused(_: i32) {
    let _ = VAR_NONE;
    let _ = VAR_CONST;
    let _ = SDLK_ESCAPE;
    let _ = SDLK_RETURN;
    let _ = SDLK_SPACE;
}
