//! Graphics, audio and system commands (port of `ONScripterLabel_command.cpp`
//! and the save/load helpers).

use super::*;
use crate::animation_info::{BLEND_ADD, BLEND_SUB, TRANS_STRING};
use crate::input::MouseButton;
use crate::script_handler::{bytes_to_string, parse_color, ArrayVariable, END_COMMA};
use crate::surface::Surface;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

impl Engine {
    /* ---------------------------------------- */
    /* dispatch                                 */

    pub fn parse_label_command(&mut self, cmd: &str) -> u32 {
        match cmd {
            /* backgrounds and sprites */
            "bg" => self.cmd_bg(),
            "ld" => self.cmd_ld(),
            "lsp" | "lsph" => self.cmd_lsp(false),
            "lsp2" | "lsph2" | "lsp2add" | "lsp2sub" | "lsph2add" | "lsph2sub" => {
                self.cmd_lsp(true)
            }
            "msp" | "msp2" => self.cmd_msp(cmd == "msp2"),
            "vsp" | "vsp2" => self.cmd_vsp(cmd == "vsp2"),
            "csp" | "csp2" => self.cmd_csp(cmd == "csp2"),
            "amsp" | "amsp2" => self.cmd_amsp(cmd == "amsp2"),
            "allsphide" => {
                self.gfx.all_sprite_hide = true;
                RET_CONTINUE
            }
            "allspresume" => {
                self.gfx.all_sprite_hide = false;
                RET_CONTINUE
            }
            "allsp2hide" => {
                self.gfx.all_sprite2_hide = true;
                RET_CONTINUE
            }
            "allsp2resume" => {
                self.gfx.all_sprite2_hide = false;
                RET_CONTINUE
            }
            "cell" => {
                let no = self.script_h.read_int();
                let cell = self.script_h.read_int();
                if let Some(s) = self.gfx.sprites.get_mut(no.max(0) as usize) {
                    s.set_cell(cell);
                }
                RET_CONTINUE
            }
            "humanz" | "humanez" => {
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
            "bgcopy" | "bgcpy" => {
                self.gfx.bg.num_of_cells = 1;
                self.gfx.bg.trans_mode = crate::animation_info::TRANS_COPY;
                let mut anim = AnimationInfo::new();
                anim.num_of_cells = 1;
                anim.trans_mode = crate::animation_info::TRANS_COPY;
                anim.alloc_image(self.screen_width, self.screen_height);
                anim.copy_surface(&self.accumulation_surface, None, None);
                anim.orig_pos = Rect::new(0, 0, self.screen_width, self.screen_height);
                anim.pos = anim.orig_pos;
                self.gfx.bg = anim;
                RET_CONTINUE
            }
            "repaint" => {
                let _ = self.present();
                RET_CONTINUE
            }
            "draw" => {
                self.render_frame();
                let _ = self.present();
                RET_CONTINUE
            }
            "drawbg" | "drawbg2" => {
                if let Some(img) = self.gfx.bg.image_surface.clone() {
                    self.accumulation_surface.blit(&img, 0, 0);
                }
                let _ = self.present();
                RET_CONTINUE
            }
            "drawsp" => {
                let no = self.script_h.read_int();
                if let Some(s) = self.gfx.sprites.get(no.max(0) as usize) {
                    s.blend_on_surface(
                        &mut self.accumulation_surface,
                        s.pos.x,
                        s.pos.y,
                        Rect::new(0, 0, self.screen_width, self.screen_height),
                        s.trans,
                    );
                }
                RET_CONTINUE
            }
            "drawsp2" => {
                let no = self.script_h.read_int();
                if let Some(s) = self.gfx.sprites2.get(no.max(0) as usize) {
                    s.blend_on_surface2(
                        &mut self.accumulation_surface,
                        s.pos.x,
                        s.pos.y,
                        Rect::new(0, 0, self.screen_width, self.screen_height),
                        s.trans,
                    );
                }
                RET_CONTINUE
            }
            "drawsp3" => {
                let no = self.script_h.read_int();
                if let Some(s) = self.gfx.sprites.get(no.max(0) as usize) {
                    s.blend_on_surface(
                        &mut self.accumulation_surface,
                        s.pos.x,
                        s.pos.y,
                        Rect::new(0, 0, self.screen_width, self.screen_height),
                        s.trans,
                    );
                }
                RET_CONTINUE
            }
            "drawtext" => {
                if let Some(img) = self.gfx.text_info.image_surface.clone() {
                    self.accumulation_surface.blit(&img, 0, 0);
                }
                RET_CONTINUE
            }
            "drawfill" => {
                let r = self.script_h.read_int().clamp(0, 255) as u8;
                let g = self.script_h.read_int().clamp(0, 255) as u8;
                let b = self.script_h.read_int().clamp(0, 255) as u8;
                self.accumulation_surface.fill(argb(0xff, r, g, b));
                RET_CONTINUE
            }
            "drawclear" => {
                self.accumulation_surface.fill(argb(255, 0, 0, 0));
                RET_CONTINUE
            }
            "blt" => self.cmd_blt(),

            /* effects */
            "flushout" => {
                let level = self.script_h.read_int();
                self.effect_blank = level;
                self.flush(self.refresh_mode());
                RET_CONTINUE
            }
            "quake" | "quakex" | "quakey" => {
                let _ = self.script_h.read_int();
                let _ = self.script_h.read_int();
                let n = 4;
                for _ in 0..n {
                    let _ = self.present();
                }
                RET_CONTINUE
            }
            "nega" => {
                self.nega_mode = self.script_h.read_int();
                self.apply_nega();
                RET_CONTINUE
            }
            "monocro" => {
                let _ = self.script_h.read_int();
                self.monocro_flag = true;
                RET_CONTINUE
            }
            "rmode" => {
                let _ = self.script_h.read_int();
                RET_CONTINUE
            }

            /* text window */
            "setwindow" | "setwindow3" => {
                self.cmd_setwindow();
                RET_CONTINUE
            }
            "setwindow2" => {
                self.cmd_setwindow2();
                RET_CONTINUE
            }
            "texton" => {
                self.text_on_flag = true;
                RET_CONTINUE
            }
            "textoff" => {
                self.text_on_flag = false;
                self.leave_text_display_mode(true);
                RET_CONTINUE
            }
            "textshow" => {
                self.text_on_flag = true;
                RET_CONTINUE
            }
            "texthide" => {
                self.text_on_flag = false;
                RET_CONTINUE
            }
            "textclear" => {
                self.clear_current_page();
                RET_CONTINUE
            }
            "erasetextwindow" => {
                self.erase_text_window_mode = self.script_h.read_int();
                RET_CONTINUE
            }
            "erasetextbtn" => {
                self.gfx.txtbtn_visible = false;
                RET_CONTINUE
            }
            "indent" => {
                self.text_state.indent_offset = self.script_h.read_int();
                RET_CONTINUE
            }
            "locate" => {
                let x = self.script_h.read_int();
                let y = self.script_h.read_int();
                self.sentence_font.set_xy(x, y);
                RET_CONTINUE
            }
            "br" => {
                self.new_line();
                RET_CONTINUE
            }
            "textspeed" => {
                self.sentence_font.wait_time = self.script_h.read_int();
                RET_CONTINUE
            }
            "textspeeddefault" => {
                self.sentence_font.wait_time = -1;
                RET_CONTINUE
            }
            "autoclick" => {
                self.autoclick_time = self.script_h.read_int();
                RET_CONTINUE
            }
            "automode_time" => {
                self.automode_time = self.script_h.read_int();
                RET_CONTINUE
            }
            "click" | "lrclick" => {
                self.clickstr_state = CLICK_WAIT;
                self.wait_event(-1);
                RET_CONTINUE
            }
            "cl" => {
                self.clear_current_page();
                RET_CONTINUE
            }
            "delay" => {
                let t = self.script_h.read_int();
                self.wait_event(t.max(0));
                RET_CONTINUE
            }
            "wait" => {
                let t = self.script_h.read_int();
                self.wait_event(t.max(0));
                RET_CONTINUE
            }
            "waittimer" => {
                let t = self.script_h.read_int();
                let start = self.internal_timer.elapsed().as_millis() as i32;
                let mut wait = t - start;
                if wait > 0 {
                    self.wait_event(wait);
                }
                let _ = &mut wait;
                RET_CONTINUE
            }
            "resettimer" => {
                self.internal_timer = Instant::now();
                RET_CONTINUE
            }
            "gettimer" | "getbtntimer" => {
                self.read_int_target();
                let t = self.internal_timer.elapsed().as_millis() as i32;
                let vi = self.script_h.current_variable.clone();
                self.script_h.set_int(&vi, t, 0);
                RET_CONTINUE
            }

            /* buttons / menus */
            "btndef" => self.cmd_btndef(),
            "btn" => self.cmd_btn(),
            "btnwait" | "btnwait2" | "textbtnwait" | "selectbtnwait" => self.cmd_btnwait(cmd),
            "btntime" | "btntime2" => {
                self.btntime2_flag = cmd == "btntime2";
                self.btntime_value = self.script_h.read_int();
                RET_CONTINUE
            }
            "btndown" => {
                self.btndown_flag = self.script_h.read_int() == 1;
                RET_CONTINUE
            }
            "btnarea" => {
                let _ = self.script_h.read_int();
                RET_CONTINUE
            }
            "spbtn" | "cellcheckspbtn" | "existspbtn" => self.cmd_spbtn(),
            "exbtn" | "exbtn_d" | "cellcheckexbtn" => {
                let _ = self.script_h.read_str();
                RET_CONTINUE
            }
            "transbtn" => {
                self.transbtn_flag = self.script_h.read_int() != 0;
                RET_CONTINUE
            }
            "select" | "selnum" | "selgosub" | "csel" => self.cmd_select(cmd),
            "cselgoto" => {
                let _ = self.script_h.read_int();
                RET_CONTINUE
            }
            "cselbtn" => {
                let _ = self.script_h.read_int();
                RET_CONTINUE
            }
            "systemcall" => self.cmd_systemcall(),
            "rmenu" => {
                self.render_frame();
                let _ = self.present();
                RET_CONTINUE
            }
            "insertmenu" | "resetmenu" => RET_CONTINUE,
            "menu_window" | "menu_waveon" | "menu_waveoff" | "menu_full" => {
                let _ = self.script_h.read_int();
                RET_CONTINUE
            }
            "menu_click_page" | "menu_click_def" | "menu_automode" => {
                let _ = self.script_h.read_int();
                RET_CONTINUE
            }

            /* audio */
            "mp3" | "mp3loop" | "bgm" | "bgmonce" | "mp3save" => self.cmd_mp3(cmd),
            "mp3stop" | "bgmstop" => {
                self.audio.stop(MIX_BGM_CHANNEL_INDEX);
                self.music_file_name = None;
                RET_CONTINUE
            }
            "mp3vol" | "bgmvol" => {
                self.music_volume = self.script_h.read_int().clamp(0, 100);
                self.audio
                    .set_volume(MIX_BGM_CHANNEL_INDEX, self.music_volume as f32 / 100.0);
                RET_CONTINUE
            }
            "mp3fadeout" | "bgmfadeout" => {
                let ms = self.script_h.read_int().max(0) as u32;
                self.audio.fade(MIX_BGM_CHANNEL_INDEX, 0.0, ms);
                RET_CONTINUE
            }
            "mp3fadein" | "bgmfadein" => {
                let ms = self.script_h.read_int().max(0) as u32;
                self.audio
                    .fade(MIX_BGM_CHANNEL_INDEX, self.music_volume as f32 / 100.0, ms);
                RET_CONTINUE
            }
            "bgmdownmode" => {
                self.bgmdownmode_flag = self.script_h.read_int() != 0;
                RET_CONTINUE
            }
            "wave" | "waveloop" => {
                let name = self.script_h.read_str();
                let data = self.load_asset_bytes(&name);
                if let Some(d) =
                    data.and_then(|b| crate::platform::audio::AudioSystem::decode_bytes(&b))
                {
                    let vol = self.se_volume as f32 / 100.0;
                    self.audio
                        .play_data(MIX_WAVE_CHANNEL_INDEX, d, cmd == "waveloop", vol);
                    self.wave_file_name = Some(name);
                }
                RET_CONTINUE
            }
            "wavestop" => {
                self.audio.stop(MIX_WAVE_CHANNEL_INDEX);
                self.wave_file_name = None;
                RET_CONTINUE
            }
            "sevol" => {
                self.se_volume = self.script_h.read_int().clamp(0, 100);
                for i in 1..ONS_MIX_CHANNELS {
                    self.channel_volumes[i] = self.se_volume;
                }
                RET_CONTINUE
            }
            "voicevol" => {
                self.voice_volume = self.script_h.read_int().clamp(0, 100);
                RET_CONTINUE
            }
            "chvol" => {
                let ch = self.script_h.read_int();
                let vol = self.script_h.read_int().clamp(0, 100);
                if ch >= 0 && (ch as usize) < ONS_MIX_CHANNELS {
                    self.channel_volumes[ch as usize] = vol;
                    self.audio.set_volume(ch as usize, vol as f32 / 100.0);
                }
                RET_CONTINUE
            }
            "loopbgm" => {
                let a = self.script_h.read_str();
                let b = self.script_h.read_str();
                self.loop_bgm_name = [Some(a), Some(b)];
                if let Some(name) = self.loop_bgm_name[0].clone() {
                    let data = self.load_asset_bytes(&name);
                    if let Some(d) =
                        data.and_then(|b| crate::platform::audio::AudioSystem::decode_bytes(&b))
                    {
                        self.audio.play_data(
                            MIX_LOOPBGM_CHANNEL0_INDEX,
                            d,
                            true,
                            self.music_volume as f32 / 100.0,
                        );
                    }
                }
                RET_CONTINUE
            }
            "loopbgmstop" => {
                self.audio.stop(MIX_LOOPBGM_CHANNEL0_INDEX);
                self.audio.stop(MIX_LOOPBGM_CHANNEL1_INDEX);
                self.loop_bgm_name = [None, None];
                RET_CONTINUE
            }
            "play" | "playonce" | "playstop" => {
                let name = self.script_h.read_str();
                let data = self.load_asset_bytes(&name);
                if let Some(d) =
                    data.and_then(|b| crate::platform::audio::AudioSystem::decode_bytes(&b))
                {
                    self.audio.play_data(
                        MIX_LOOPBGM_CHANNEL0_INDEX,
                        d,
                        cmd == "play",
                        self.music_volume as f32 / 100.0,
                    );
                }
                RET_CONTINUE
            }
            "dwave" | "dwaveload" | "dwaveloop" | "dwaveplay" | "dwaveplayloop" => {
                let name = self.script_h.read_str();
                let data = self.load_asset_bytes(&name);
                if let Some(d) =
                    data.and_then(|b| crate::platform::audio::AudioSystem::decode_bytes(&b))
                {
                    self.audio.play_data(
                        MIX_WAVE_CHANNEL_INDEX,
                        d,
                        cmd == "dwaveloop" || cmd == "dwaveplayloop",
                        self.se_volume as f32 / 100.0,
                    );
                }
                RET_CONTINUE
            }
            "dwavestop" => {
                self.audio.stop(MIX_WAVE_CHANNEL_INDEX);
                RET_CONTINUE
            }
            "stop" => {
                self.audio.stop_all();
                RET_CONTINUE
            }

            /* save / load / system */
            "savegame" | "savegame2" => self.cmd_savegame(),
            "loadgame" => self.cmd_loadgame(),
            "savefileexist" | "fileexist" => self.cmd_fileexist(cmd),
            "savetime" => self.cmd_savetime(),
            "savescreenshot" | "savescreenshot2" => self.cmd_savescreenshot(),
            "deletescreenshot" => {
                self.screenshot_surface = None;
                RET_CONTINUE
            }
            "saveon" => {
                self.saveon_flag = true;
                RET_CONTINUE
            }
            "saveoff" => {
                self.saveon_flag = false;
                RET_CONTINUE
            }
            "end" => {
                self.running = false;
                RET_CONTINUE
            }
            "reset" => {
                self.reset_game();
                RET_CONTINUE
            }
            "definereset" => {
                self.current_mode = DEFINE_MODE;
                self.script_h.reset();
                self.nests.clear();
                self.gfx.buttons.clear();
                self.gfx.select_links.clear();
                self.set_current_label_if_exists(b"define");
                RET_CONTINUE
            }
            "caption" => {
                let s = self.script_h.read_str();
                let title = bytes_to_string(&s);
                self.win_title = title.clone();
                if let Some(w) = self.window.as_mut() {
                    w.set_title(&title);
                }
                RET_CONTINUE
            }
            "language" => {
                let lang = self.script_h.read_name();
                if lang == b"japanese" {
                    self.script_h.preferred_script = crate::script_handler::JAPANESE_SCRIPT;
                } else if lang == b"english" {
                    self.script_h.preferred_script = crate::script_handler::LATIN_SCRIPT;
                }
                RET_CONTINUE
            }
            "game" => {
                self.current_mode = NORMAL_MODE;
                // Reset local variables and the text buffer, then enter the
                // game's *start label (ONScripterLabel::gameCommand).
                for i in 0..self.script_h.global_variable_border.min(4096) {
                    self.script_h.variable_data[i as usize].reset(false);
                }
                self.text_state.pages.clear();
                self.text_state.pages.push(Page::default());
                self.text_state.current_page = 0;
                self.text_state.start_page = 0;
                self.clear_current_page();
                self.reset_graphics();
                self.set_current_label_if_exists(b"start");
                RET_CONTINUE
            }
            "shell" => {
                let _ = self.script_h.read_str();
                let _ = self.script_h.read_int();
                RET_CONTINUE
            }
            "exec_dll" => {
                let _ = self.script_h.read_str();
                RET_CONTINUE
            }
            "movemousecursor" | "mousemode" => {
                let _ = self.script_h.read_int();
                RET_CONTINUE
            }
            "minimizewindow" => {
                if let Some(w) = self.window.as_mut() {
                    w.minimize();
                }
                RET_CONTINUE
            }
            "input" => self.cmd_input(),
            "mesbox" | "yesnobox" | "okcancelbox" => self.cmd_yesnobox(cmd),
            "trap" | "lr_trap" | "r_trap" => {
                if cmd == "lr_trap" {
                    self.trap_mode = 3;
                } else if cmd == "r_trap" {
                    self.trap_mode = 2;
                } else {
                    self.trap_mode = 1;
                }
                if self.script_h.compare_string(b"off") {
                    self.script_h.read_name();
                    self.trap_mode = 0;
                } else {
                    let mut label = self.script_h.read_label();
                    if label.first() == Some(&b'*') {
                        label.remove(0);
                    }
                    self.trap_dest = Some(label);
                }
                RET_CONTINUE
            }

            /* informational / get commands */
            "getversion" => self.get_int_to_var(206),
            "getzxc" => self.cmd_getzxc(),
            "getsevol" => self.get_int_to_var(self.se_volume),
            "getvoicevol" => self.get_int_to_var(self.voice_volume),
            "getmp3vol" | "getbgmvol" => self.get_int_to_var(self.music_volume),
            "getskipoff" => self.get_int_to_var(if self.skip_mode & SKIP_NORMAL != 0 {
                0
            } else {
                1
            }),
            "getmousepos" => self.cmd_getmousepos(),
            "getmouseover" => self.get_int_to_var(self.gfx.current_over_button),
            "getmclick" => self.get_int_to_var(if self.current_button_state.button == 1 {
                1
            } else {
                0
            }),
            "getenter" => self.get_int_to_var(0),
            "getfunction" => self.get_int_to_var(0),
            "getinsert" => self.get_int_to_var(0),
            "gettab" => self.get_int_to_var(0),
            "getcursor" => self.get_int_to_var(if self.text_state.draw_cursor_flag {
                1
            } else {
                0
            }),
            "getpageup" => self.get_int_to_var(1),
            "getpage" => self.get_int_to_var(self.text_state.current_page as i32),
            "getcursorpos" | "getcursorpos2" | "getnextline" => self.cmd_getcursorpos(),
            "getlog" => self.get_int_to_var(self.text_state.pages.len() as i32),
            "getspsize" => self.cmd_getspsize(),
            "getspmode" => self.cmd_getspmode(),
            "getreg" => self.get_int_to_var(0),
            "getret" => self.get_int_to_var(0),
            "getcselnum" => self.get_int_to_var(self.gfx.select_links.len() as i32),
            "getcselstr" => {
                self.script_h.read_variable(false);
                self.script_h.push_variable();
                let no = self.script_h.pushed_variable.var_no;
                let idx = self.script_h.read_int().max(0) as usize;
                let s = self
                    .gfx
                    .select_links
                    .get(idx)
                    .and_then(|l| l.text.clone())
                    .unwrap_or_default();
                self.script_h.set_str_variable(no, Some(s));
                RET_CONTINUE
            }
            "gettext" | "getlogtext" => self.cmd_gettext(),
            "gettag" | "gettaglog" => self.cmd_gettag(),
            "gettextbtnstr" => {
                self.script_h.read_variable(false);
                self.script_h.push_variable();
                let no = self.script_h.pushed_variable.var_no;
                let s = self
                    .gfx
                    .text_buttons
                    .iter()
                    .find(|t| t.no == no)
                    .and_then(|t| t.text.clone())
                    .unwrap_or_default();
                self.script_h.set_str_variable(no, Some(s));
                RET_CONTINUE
            }
            "getsavestr" => {
                self.script_h.read_variable(false);
                self.script_h.push_variable();
                let no = self.script_h.pushed_variable.var_no;
                let _ = self.script_h.read_int();
                self.script_h.set_str_variable(no, Some(Vec::new()));
                RET_CONTINUE
            }
            "getscreenshot" => self.get_int_to_var(if self.screenshot_surface.is_some() {
                1
            } else {
                0
            }),
            "isdown" => self.get_int_to_var(if self.current_button_state.down_flag {
                1
            } else {
                0
            }),
            "isfull" => self.get_int_to_var(0),
            "isskip" => self.get_int_to_var(if self.skip_mode != SKIP_NONE { 1 } else { 0 }),
            "ispage" => self.get_int_to_var(0),
            "checkpage" => {
                let _ = self.script_h.read_int();
                self.get_int_to_var(0)
            }
            "checkkey" => self.cmd_checkkey(),

            /* lookback / history */
            "lookbackflush" => RET_CONTINUE,
            "lookbackbutton" => {
                let _ = self.script_h.read_str();
                RET_CONTINUE
            }
            "logsp" | "logsp2" | "lookback" => RET_CONTINUE,
            "layermessage" => {
                let _ = self.script_h.read_int();
                let _ = self.script_h.read_str();
                RET_CONTINUE
            }

            /* strings, parameters, bars */
            "strsp" | "strsph" | "spstr" | "spstrh" => self.cmd_strsp(),
            "spreload" => {
                let _ = self.script_h.read_str();
                RET_CONTINUE
            }
            "split" | "splitstring" => self.cmd_split(),
            "spclclk" => self.get_int_to_var(0),
            "sp_rgb_gradation" => {
                let _ = self.script_h.read_str();
                RET_CONTINUE
            }
            "prnum" => self.cmd_prnum(),
            "prnumclear" => {
                for p in &mut self.gfx.prnums {
                    *p = None;
                }
                RET_CONTINUE
            }
            "bar" => self.cmd_bar(),
            "barclear" => {
                for b in &mut self.gfx.bars {
                    *b = None;
                }
                RET_CONTINUE
            }
            "print" => {
                let (_effect, _duration) = self.read_effect_args();
                self.flush(self.refresh_mode());
                RET_CONTINUE
            }
            "puttext" => {
                let _ = self.script_h.read_int();
                let _ = self.script_h.read_int();
                let _ = self.script_h.read_str();
                RET_CONTINUE
            }

            /* movies and layers */
            "movie" | "mpegplay" => {
                let _ = self.script_h.read_str();
                RET_CONTINUE
            }
            "avi" => {
                let _ = self.script_h.read_str();
                let _ = self.script_h.read_int();
                RET_CONTINUE
            }
            "setlayer" => {
                let _ = self.script_h.read_int();
                let _ = self.script_h.read_int();
                RET_CONTINUE
            }
            "ofscopy" | "ofscpy" => {
                let _ = self.script_h.read_str();
                let _ = self.script_h.read_str();
                RET_CONTINUE
            }

            _ => self.unknown_command(cmd),
        }
    }

    fn unknown_command(&mut self, cmd: &str) -> u32 {
        if !self.warned_commands.iter().any(|c| c == cmd) {
            self.warned_commands.push(cmd.to_string());
            eprintln!("warning: command [{cmd}] is not supported yet");
        }
        self.script_h.skip_token();
        RET_CONTINUE
    }

    /* ---------------------------------------- */
    /* image helpers                            */

    /// Loads a tagged image/string specification (`AnimationInfo::image_name`).
    pub fn load_tagged_animation(
        &mut self,
        tag: &[u8],
        default_trans: i32,
    ) -> Option<AnimationInfo> {
        let mut anim = AnimationInfo::new();
        anim.trans_mode = default_trans;
        anim.num_of_cells = 1;
        let mut i = 0usize;
        let mut string_text: Option<Vec<u8>> = None;
        let mut colors: Vec<[u8; 3]> = Vec::new();
        let mut mask_name: Option<Vec<u8>> = None;
        if tag.first() == Some(&b':') {
            i = 1;
            while tag.get(i) == Some(&b' ') {
                i += 1;
            }
            match tag.get(i).copied() {
                Some(b'a') => {
                    anim.trans_mode = crate::animation_info::TRANS_ALPHA;
                    i += 1;
                }
                Some(b'l') => {
                    anim.trans_mode = crate::animation_info::TRANS_TOPLEFT;
                    i += 1;
                }
                Some(b'r') => {
                    anim.trans_mode = crate::animation_info::TRANS_TOPRIGHT;
                    i += 1;
                }
                Some(b'c') => {
                    anim.trans_mode = crate::animation_info::TRANS_COPY;
                    i += 1;
                }
                Some(b'm') => {
                    anim.trans_mode = crate::animation_info::TRANS_MASK;
                    i += 1;
                    let start = i;
                    while tag.get(i).is_some() && !matches!(tag[i], b';' | b'\n' | 0) {
                        i += 1;
                    }
                    if tag.get(i) == Some(&b';') {
                        mask_name = Some(tag[start..i].to_vec());
                    }
                }
                Some(b'#') => {
                    anim.trans_mode = crate::animation_info::TRANS_DIRECT;
                    if i + 6 < tag.len() {
                        if let Some(c) = parse_color(&tag[i..i + 7]) {
                            anim.direct_color = c;
                        }
                        i += 7;
                    }
                }
                Some(b'!') => {
                    anim.trans_mode = crate::animation_info::TRANS_PALLETTE;
                    i += 1;
                    while tag.get(i).map(|c| c.is_ascii_digit()).unwrap_or(false) {
                        i += 1;
                    }
                }
                Some(b's') => {
                    anim.trans_mode = TRANS_STRING;
                    i += 1;
                    if tag.get(i) == Some(&b'/') {
                        i += 1;
                        // font size, font size, pitch
                        let (a, ni) = parse_number(tag, i);
                        let (b, ni) = parse_number(tag, ni.saturating_add(1));
                        let (p, ni) = parse_number(tag, ni.saturating_add(1));
                        anim.font_size_xy = [a.unwrap_or(26), b.unwrap_or(26)];
                        anim.font_pitch = p.unwrap_or(26);
                        i = ni;
                    } else {
                        anim.font_size_xy = self.sentence_font.font_size_xy;
                        anim.font_pitch = self.sentence_font.pitch_xy[0];
                    }
                    // colours until first '#'
                    while i < tag.len() && tag[i] != b'#' {
                        i += 1;
                    }
                    while tag.get(i) == Some(&b'#') && i + 6 < tag.len() {
                        if let Some(c) = parse_color(&tag[i..i + 7]) {
                            colors.push(c);
                        }
                        i += 7;
                        if tag.get(i) == Some(&b'#') {
                            i += 0;
                        }
                    }
                    while i < tag.len() && tag[i] == b'#' {
                        i += 7;
                    }
                    string_text = Some(tag[i..].to_vec());
                    i = tag.len();
                }
                _ => {}
            }
            if anim.trans_mode != TRANS_STRING {
                while i < tag.len() && !matches!(tag[i], b'/' | b';' | 0 | b'\n') {
                    i += 1;
                }
            }
        }

        // animation cells: /N<dur,dur>loop;
        if tag.get(i) == Some(&b'/') {
            i += 1;
            let (n, ni) = parse_number(tag, i);
            let cells = n.unwrap_or(1).clamp(1, 10_000);
            i = ni.saturating_add(1);
            let mut durations = vec![0i32; cells as usize];
            if tag.get(i) == Some(&b'<') {
                i += 1;
                for d in durations.iter_mut() {
                    let (v, ni) = parse_number(tag, i);
                    *d = v.unwrap_or(0);
                    i = ni.saturating_add(1);
                }
                if tag.get(i) == Some(&b'>') {
                    i += 1;
                }
            } else {
                let (v, ni) = parse_number(tag, i);
                durations.fill(v.unwrap_or(0));
                i = ni.saturating_add(1);
            }
            anim.loop_mode = tag.get(i).copied().unwrap_or(b'0').saturating_sub(b'0') as i32;
            i += 1;
            while i < tag.len() && !matches!(tag[i], b';' | 0) {
                i += 1;
            }
            anim.num_of_cells = cells;
            anim.duration_list = durations;
            if anim.loop_mode != 3 && cells > 1 {
                anim.is_animatable = true;
            }
        }
        if tag.get(i) == Some(&b';') {
            i += 1;
        }

        if let Some(text) = string_text {
            if text.is_empty() {
                return None;
            }
            anim.color_list = if colors.is_empty() {
                vec![self.sentence_font.off_color]
            } else {
                colors
            };
            anim.file_name = Some(text.clone());
            let mut font = self.sentence_font.clone();
            if let Some(c) = anim.color_list.first() {
                font.off_color = *c;
            }
            let surface = self.render_string_surface(&text, &font)?;
            let (w, h) = (surface.w, surface.h);
            anim.set_image(surface);
            anim.num_of_cells = anim.num_of_cells.max(1);
            anim.orig_pos = Rect::new(0, 0, w, h);
            anim.pos = anim.orig_pos;
            anim.visible = true;
            return Some(anim);
        }

        let name = tag.get(i..).unwrap_or(&[]);
        let name: Vec<u8> = name
            .iter()
            .copied()
            .take_while(|&c| c != 0 && c != b'\n')
            .collect();
        if name.is_empty() {
            return None;
        }
        let data = self.load_asset_bytes(&name)?;
        let decoded = image::load_from_memory(&data).ok()?;
        let has_alpha = decoded.color().has_alpha();
        let rgba = decoded.to_rgba8();
        let (w, h) = (rgba.width() as i32, rgba.height() as i32);
        let surface = Surface::from_rgba8(w, h, &rgba)?;
        if has_alpha && anim.trans_mode == crate::animation_info::TRANS_TOPLEFT {
            anim.trans_mode = crate::animation_info::TRANS_ALPHA;
        }
        let mask = mask_name.as_ref().and_then(|m| self.load_image_surface(m));
        let surface = anim.setup_image_alpha(surface, mask.as_ref(), has_alpha);
        anim.set_image(surface);
        anim.file_name = Some(name);
        if anim.num_of_cells > 1 {
            anim.pos.w = anim
                .image_surface
                .as_ref()
                .map(|s| s.w / anim.num_of_cells)
                .unwrap_or(0);
            anim.pos.h = anim.image_surface.as_ref().map(|s| s.h).unwrap_or(0);
        } else {
            anim.pos.w = anim.image_surface.as_ref().map(|s| s.w).unwrap_or(0);
            anim.pos.h = anim.image_surface.as_ref().map(|s| s.h).unwrap_or(0);
        }
        anim.orig_pos = anim.pos;
        anim.stale_image = false;
        Some(anim)
    }

    pub fn load_image_surface(&mut self, name: &[u8]) -> Option<Surface> {
        let data = self.load_asset_bytes(name)?;
        let img = image::load_from_memory(&data).ok()?;
        let rgba = img.to_rgba8();
        Surface::from_rgba8(rgba.width() as i32, rgba.height() as i32, &rgba)
    }

    /* ---------------------------------------- */
    /* background & sprites                     */

    fn read_effect_args(&mut self) -> (i32, i32) {
        let effect = self.script_h.read_int();
        if self.script_h.get_end_status() & END_COMMA != 0 {
            let duration = self.script_h.read_int();
            if self.script_h.get_end_status() & END_COMMA != 0 {
                let _ = self.script_h.read_str();
            }
            (effect, duration)
        } else if effect > 1 {
            // A one-argument effect refers to an earlier `effect N,...`
            // definition.
            if let Some(def) = self.gfx.effects.iter().find(|e| e.no == effect) {
                (def.effect, def.duration)
            } else {
                (effect, self.effect_blank)
            }
        } else {
            (effect, self.effect_blank)
        }
    }

    fn apply_screen_effect(&mut self, old: Surface, effect: i32, duration: i32) {
        self.render_frame();
        let new = self.accumulation_surface.clone();
        self.transition(old, new, effect, duration);
    }

    fn cmd_bg(&mut self) -> u32 {
        self.leave_text_display_mode(true);
        for t in &mut self.gfx.tachi {
            t.remove();
        }
        let name: Vec<u8>;
        if self.script_h.compare_string(b"white") {
            self.script_h.read_name();
            name = b"white".to_vec();
        } else if self.script_h.compare_string(b"black") {
            self.script_h.read_name();
            name = b"black".to_vec();
        } else {
            name = self.script_h.read_str();
        }
        let (effect, duration) = self.read_effect_args();
        let old = self.accumulation_surface.clone();
        self.gfx.bg.remove();
        if name == b"white" {
            let mut a = AnimationInfo::new();
            a.num_of_cells = 1;
            a.trans_mode = crate::animation_info::TRANS_COPY;
            a.alloc_image(self.screen_width, self.screen_height);
            a.fill(255, 255, 255, 255);
            a.orig_pos = Rect::new(0, 0, self.screen_width, self.screen_height);
            a.pos = a.orig_pos;
            self.gfx.bg = a;
        } else if name == b"black" {
            let mut a = AnimationInfo::new();
            a.num_of_cells = 1;
            a.trans_mode = crate::animation_info::TRANS_COPY;
            a.alloc_image(self.screen_width, self.screen_height);
            a.fill(0, 0, 0, 255);
            a.orig_pos = Rect::new(0, 0, self.screen_width, self.screen_height);
            a.pos = a.orig_pos;
            self.gfx.bg = a;
        } else if let Some(mut anim) = self.load_tagged_animation(&name, self.trans_mode) {
            anim.orig_pos = Rect::new(0, 0, self.screen_width, self.screen_height);
            anim.pos = Rect::new(0, 0, self.screen_width, self.screen_height);
            anim.visible = true;
            self.gfx.bg = anim;
        }
        self.apply_screen_effect(old, effect, duration);
        self.dirty_rect.fill(self.screen_width, self.screen_height);
        RET_CONTINUE
    }

    fn cmd_ld(&mut self) -> u32 {
        self.leave_text_display_mode(true);
        let loc = self.script_h.read_name();
        let no = match loc.first().copied() {
            Some(b'l') => 0,
            Some(b'c') => 1,
            Some(b'r') => 2,
            _ => -1,
        };
        if no >= 0 {
            let name = self.script_h.read_str();
            let old = self.accumulation_surface.clone();
            if let Some(mut anim) = self.load_tagged_animation(&name, self.trans_mode) {
                anim.visible = true;
                anim.orig_pos.x = self.humanpos[no as usize];
                anim.orig_pos.y = self.underline_value + 1;
                anim.pos = anim.orig_pos;
                anim.pos.x -= anim.pos.w / 2;
                anim.pos.y -= anim.pos.h;
                anim.orig_pos.x = anim.pos.x;
                anim.orig_pos.y = anim.pos.y;
                self.gfx.tachi[no as usize] = anim;
            }
            let (effect, duration) = self.read_effect_args();
            self.apply_screen_effect(old, effect, duration);
        }
        RET_CONTINUE
    }

    fn cmd_lsp(&mut self, affine: bool) -> u32 {
        self.leave_text_display_mode(true);
        let cmd = bytes_to_string(self.script_h.get_string_buffer());
        let no = self.script_h.read_int();
        let name = self.script_h.read_str();
        let x = self.script_h.read_int();
        let y = self.script_h.read_int();
        let mut anim = match self.load_tagged_animation(&name, self.trans_mode) {
            Some(a) => a,
            None => return RET_CONTINUE,
        };
        anim.orig_pos = Rect::new(x, y, anim.pos.w, anim.pos.h);
        anim.pos = anim.orig_pos;
        if affine {
            anim.scale_x = self.script_h.read_int();
            anim.scale_y = self.script_h.read_int();
            anim.rot = self.script_h.read_int();
            anim.trans = if self.script_h.get_end_status() & END_COMMA != 0 {
                self.script_h.read_int()
            } else {
                256
            };
            anim.calc_affine_matrix();
            anim.affine_flag = true;
            anim.is_animatable = false;
            if cmd.contains("add") {
                anim.blending_mode = BLEND_ADD;
            } else if cmd.contains("sub") {
                anim.blending_mode = BLEND_SUB;
            }
            if let Some(slot) = self.gfx.sprites2.get_mut(no.max(0) as usize) {
                *slot = anim;
            }
        } else {
            anim.trans = if self.script_h.get_end_status() & END_COMMA != 0 {
                self.script_h.read_int()
            } else {
                256
            };
            anim.visible = !cmd.contains("lsph");
            if let Some(slot) = self.gfx.sprites.get_mut(no.max(0) as usize) {
                *slot = anim;
            }
        }
        RET_CONTINUE
    }

    fn cmd_msp(&mut self, affine: bool) -> u32 {
        self.leave_text_display_mode(true);
        let no = self.script_h.read_int();
        let dx = self.script_h.read_int();
        let dy = self.script_h.read_int();
        if affine {
            if let Some(s) = self.gfx.sprites2.get_mut(no.max(0) as usize) {
                s.orig_pos.x += dx;
                s.orig_pos.y += dy;
                s.pos.x += dx;
                s.pos.y += dy;
                s.scale_x += self.script_h.read_int();
                s.scale_y += self.script_h.read_int();
                s.rot += self.script_h.read_int();
                s.calc_affine_matrix();
                if self.script_h.get_end_status() & END_COMMA != 0 {
                    s.trans = (s.trans + self.script_h.read_int()).clamp(0, 256);
                }
            }
        } else if let Some(s) = self.gfx.sprites.get_mut(no.max(0) as usize) {
            s.orig_pos.x += dx;
            s.orig_pos.y += dy;
            s.pos.x += dx;
            s.pos.y += dy;
            if self.script_h.get_end_status() & END_COMMA != 0 {
                s.trans = (s.trans + self.script_h.read_int()).clamp(0, 256);
            }
        }
        RET_CONTINUE
    }

    fn cmd_vsp(&mut self, affine: bool) -> u32 {
        let no = self.script_h.read_int();
        let v = self.script_h.read_int();
        if affine {
            if let Some(s) = self.gfx.sprites2.get_mut(no.max(0) as usize) {
                s.visible = v == 1;
            }
        } else if let Some(s) = self.gfx.sprites.get_mut(no.max(0) as usize) {
            s.visible = v == 1;
            if v == 0 {
                s.current_cell = 0;
                s.direction = 1;
            }
        }
        RET_CONTINUE
    }

    fn cmd_csp(&mut self, affine: bool) -> u32 {
        self.leave_text_display_mode(true);
        let no = self.script_h.read_int();
        let slots = if affine {
            &mut self.gfx.sprites2
        } else {
            &mut self.gfx.sprites
        };
        if no == -1 {
            for s in slots.iter_mut() {
                s.remove();
            }
        } else if let Some(s) = slots.get_mut(no.max(0) as usize) {
            s.remove();
        }
        if !affine {
            let no = if no < 0 { -1 } else { no };
            self.gfx.buttons.retain(|b| b.sprite_no != no);
        }
        RET_CONTINUE
    }

    fn cmd_amsp(&mut self, affine: bool) -> u32 {
        // Animated sprite movement: the target position is given directly; the
        // port applies it immediately (the animation is cosmetic).
        let no = self.script_h.read_int();
        let x = self.script_h.read_int();
        let y = self.script_h.read_int();
        if affine {
            if let Some(s) = self.gfx.sprites2.get_mut(no.max(0) as usize) {
                s.pos.x = x;
                s.pos.y = y;
                s.orig_pos.x = x;
                s.orig_pos.y = y;
            }
        } else if let Some(s) = self.gfx.sprites.get_mut(no.max(0) as usize) {
            s.pos.x = x;
            s.pos.y = y;
            s.orig_pos.x = x;
            s.orig_pos.y = y;
        }
        RET_CONTINUE
    }

    /* ---------------------------------------- */
    /* buttons                                  */

    fn cmd_btndef(&mut self) -> u32 {
        if self.script_h.compare_string(b"clear") {
            self.script_h.read_name();
            self.gfx.btndef.remove();
        } else {
            let name = self.script_h.read_str();
            self.gfx.btndef.remove();
            if !name.is_empty() {
                if let Some(mut a) =
                    self.load_tagged_animation(&name, crate::animation_info::TRANS_COPY)
                {
                    a.trans_mode = crate::animation_info::TRANS_COPY;
                    self.gfx.btndef = a;
                }
            }
        }
        self.gfx.buttons.clear();
        self.gfx.current_button = None;
        self.current_button_state.reset();
        self.last_keypress = crate::input::KEYPRESS_NULL;
        RET_CONTINUE
    }

    fn cmd_btn(&mut self) -> u32 {
        let no = self.script_h.read_int();
        let x = self.script_h.read_int();
        let y = self.script_h.read_int();
        let w = self.script_h.read_int();
        let h = self.script_h.read_int();
        let sx = self.script_h.read_int();
        let sy = self.script_h.read_int();
        let mut b = ButtonLink::new();
        b.no = no;
        b.image_rect = Rect::new(x, y, w, h);
        b.select_rect = b.image_rect;
        b.group = no;
        if let Some(def) = self.gfx.btndef.image_surface.clone() {
            let sw = w.min(def.w - sx).max(0);
            let sh = h.min(def.h - sy).max(0);
            let mut anim = AnimationInfo::new();
            anim.num_of_cells = 1;
            anim.trans_mode = crate::animation_info::TRANS_COPY;
            anim.alloc_image(sw, sh);
            anim.copy_surface(&def, Some(Rect::new(sx, sy, sw, sh)), None);
            anim.orig_pos = Rect::new(x, y, sw, sh);
            anim.pos = anim.orig_pos;
            b.anim[0] = Some(anim);
        }
        self.gfx.buttons.push(b);
        RET_CONTINUE
    }

    fn cmd_spbtn(&mut self) -> u32 {
        let sprite_no = self.script_h.read_int();
        let button_no = self.script_h.read_int();
        let mut b = ButtonLink::new();
        b.button_type = BUTTON_SPRITE;
        b.sprite_no = sprite_no;
        b.no = button_no;
        b.group = button_no;
        if let Some(s) = self.gfx.sprites.get(sprite_no.max(0) as usize) {
            b.image_rect = s.pos;
            b.select_rect = s.pos;
        }
        self.gfx.buttons.push(b);
        if let Some(s) = self.gfx.sprites.get_mut(sprite_no.max(0) as usize) {
            s.visible = true;
        }
        RET_CONTINUE
    }

    fn cmd_btnwait(&mut self, cmd: &str) -> u32 {
        self.read_int_target();
        let variable = self.script_h.current_variable.clone();
        if cmd == "textbtnwait" {
            self.gfx.txtbtn_visible = true;
        }
        self.gfx.buttons.iter_mut().for_each(|b| {
            b.show_flag = if b.button_type == BUTTON_SPRITE { 1 } else { 1 };
        });
        let clicked = self.wait_for_button();
        self.gfx.buttons.iter_mut().for_each(|b| b.show_flag = 0);
        self.script_h.set_int(&variable, clicked, 0);
        self.btnwait_time = 0;
        RET_CONTINUE
    }

    /// Displays the right-click menu and performs the selected system action.
    pub fn execute_system_menu(&mut self) {
        let links = if self.gfx.rmenu_links.is_empty() {
            vec![
                RMenuLink {
                    label: Some(b"Save".to_vec()),
                    system_call_no: SYSTEM_SAVE,
                },
                RMenuLink {
                    label: Some(b"Load".to_vec()),
                    system_call_no: SYSTEM_LOAD,
                },
                RMenuLink {
                    label: Some(b"Reset".to_vec()),
                    system_call_no: SYSTEM_RESET,
                },
                RMenuLink {
                    label: Some(b"End".to_vec()),
                    system_call_no: SYSTEM_END,
                },
            ]
        } else {
            self.gfx.rmenu_links.clone()
        };
        let mut font = self.menu_font.clone();
        font.clear();
        font.top_xy = [self.screen_width / 3, self.screen_height / 4];
        font.color = [0xff, 0xff, 0xff];
        let mut buttons = Vec::new();
        let start_y = self.screen_height / 4;
        let line_height = font.pitch_xy[1].max(20);
        for (i, link) in links.iter().enumerate() {
            let text = link.label.clone().unwrap_or_default();
            if let Some(surf) = self.render_string_surface(&text, &font) {
                let mut anim = AnimationInfo::new();
                anim.num_of_cells = 1;
                anim.trans_mode = TRANS_STRING;
                let (w, h) = (surf.w, surf.h);
                anim.set_image(surf);
                anim.orig_pos = Rect::new(
                    self.screen_width / 3,
                    start_y + i as i32 * line_height,
                    w,
                    h,
                );
                anim.pos = anim.orig_pos;
                anim.visible = true;
                let mut b = ButtonLink::new();
                b.no = i as i32 + 1;
                b.button_type = BUTTON_NORMAL;
                b.image_rect = anim.pos;
                b.select_rect = anim.pos;
                b.show_flag = 1;
                b.anim[0] = Some(anim);
                buttons.push(b);
            }
        }
        let old = std::mem::take(&mut self.gfx.buttons);
        self.gfx.buttons = buttons;
        self.render_frame();
        let _ = self.present();
        let clicked = self.wait_for_button();
        self.gfx.buttons = old;
        if clicked > 0 && (clicked as usize) <= links.len() {
            match links[clicked as usize - 1].system_call_no {
                SYSTEM_SAVE => self.cmd_savegame_slot(0),
                SYSTEM_LOAD => self.cmd_loadgame_slot(0),
                SYSTEM_RESET => self.reset_game(),
                SYSTEM_END => self.running = false,
                SYSTEM_SKIP => self.skip_mode |= SKIP_NORMAL,
                SYSTEM_WINDOWERASE => self.leave_text_display_mode(true),
                SYSTEM_AUTOMODE => self.automode_flag = !self.automode_flag,
                _ => {}
            }
        }
        self.current_button_state.reset();
        self.flush(self.refresh_mode());
    }

    fn wait_for_button(&mut self) -> i32 {
        loop {
            self.render_frame();
            let _ = self.present();
            let events = self.poll_events();
            for ev in events {
                match ev {
                    Event::Quit => {
                        self.running = false;
                        return 0;
                    }
                    Event::KeyDown { key, .. } => {
                        if key == crate::input::SDLK_RETURN
                            || key == crate::input::SDLK_SPACE
                            || key == crate::input::SDLK_ESCAPE
                        {
                            return 0;
                        }
                    }
                    Event::MouseMotion { x, y } => {
                        let (sx, sy) = self
                            .window
                            .as_ref()
                            .map(|w| w.to_screen(self.screen_width, self.screen_height))
                            .unwrap_or((x, y));
                        self.mouse_over_check(sx, sy);
                    }
                    Event::MouseButtonDown { x, y, button } => {
                        let (sx, sy) = self
                            .window
                            .as_ref()
                            .map(|w| w.to_screen(self.screen_width, self.screen_height))
                            .unwrap_or((x, y));
                        if button == MouseButton::Left {
                            for b in &self.gfx.buttons {
                                let r = if b.select_rect.is_empty() {
                                    b.image_rect
                                } else {
                                    b.select_rect
                                };
                                if r.contains_point(sx, sy) {
                                    return b.no;
                                }
                            }
                            return 0;
                        }
                    }
                    _ => {}
                }
            }
            std::thread::sleep(std::time::Duration::from_millis(8));
        }
    }

    fn cmd_select(&mut self, cmd: &str) -> u32 {
        let mode = match cmd {
            "selnum" => 2,
            "selgosub" => 1,
            "csel" => 3,
            _ => 0,
        };
        let var = if mode == 2 {
            self.read_int_target();
            Some(self.script_h.current_variable.clone())
        } else {
            None
        };
        let mut links: Vec<SelectLink> = Vec::new();
        loop {
            // A select list may continue on the next line after a trailing
            // comma; skip the newline so the next entry can be parsed.
            loop {
                let p = self.script_h.get_next();
                if self.script_h.script_buffer.get(p) == Some(&b'\n') {
                    self.script_h.set_current(p + 1);
                } else {
                    break;
                }
            }
            if self.script_h.get_string_buffer().is_empty() {
                break;
            }
            let text = self.script_h.read_str();
            let label = if mode != 2 {
                let mut l = self.script_h.read_label();
                if l.first() == Some(&b'*') {
                    l.remove(0);
                }
                Some(l)
            } else {
                None
            };
            if text.is_empty() && label.is_none() {
                break;
            }
            links.push(SelectLink {
                text: Some(text),
                label,
                no: links.len() as i32 + 1,
            });
            if self.script_h.get_end_status() & END_COMMA == 0 {
                break;
            }
        }
        if links.is_empty() {
            return RET_CONTINUE;
        }

        // Build text buttons at the current text cursor.
        let start_xy = self.sentence_font.xy;
        let mut buttons = Vec::new();
        for link in &links {
            let text = link.text.clone().unwrap_or_default();
            let mut font = self.sentence_font.clone();
            font.clear();
            let mut anim = AnimationInfo::new();
            anim.num_of_cells = 1;
            anim.trans_mode = TRANS_STRING;
            if let Some(surf) = self.render_string_surface(&text, &font) {
                let (w, h) = (surf.w, surf.h);
                anim.set_image(surf);
                anim.orig_pos = Rect::new(self.sentence_font.x(), self.sentence_font.y(), w, h);
                anim.pos = anim.orig_pos;
                anim.visible = true;
                let mut b = ButtonLink::new();
                b.no = link.no;
                b.button_type = BUTTON_NORMAL;
                b.image_rect = anim.pos;
                b.select_rect = anim.pos;
                b.show_flag = 1;
                b.anim[0] = Some(anim);
                buttons.push(b);
            }
            self.sentence_font.new_line();
        }
        self.sentence_font.xy = start_xy;
        let old_buttons = std::mem::take(&mut self.gfx.buttons);
        self.gfx.buttons = buttons;
        let clicked = self.wait_for_button();
        self.gfx.buttons = old_buttons;
        self.gfx.select_links = links.clone();
        if clicked <= 0 {
            self.new_page(true);
            return RET_CONTINUE;
        }
        let idx = links.iter().position(|l| l.no == clicked).unwrap_or(0);
        match mode {
            0 => {
                if let Some(label) = links[idx].label.clone() {
                    self.set_current_label(&label);
                }
            }
            1 => {
                if let Some(label) = links[idx].label.clone() {
                    let next = self.script_h.get_next();
                    self.gosub_real(&label, next, false, CLICK_NONE, false);
                }
            }
            2 => {
                if let Some(v) = var {
                    self.script_h.set_int(&v, clicked.saturating_sub(1), 0);
                }
            }
            3 => {
                if let Some(label) = links[idx].label.clone() {
                    self.set_current_label(&label);
                }
            }
            _ => {}
        }
        self.new_page(true);
        RET_CONTINUE
    }

    /* ---------------------------------------- */
    /* window / text metrics                    */

    fn cmd_setwindow(&mut self) {
        self.sentence_font.ttf_font = None;
        self.sentence_font.top_xy[0] = self.script_h.read_int();
        self.sentence_font.top_xy[1] = self.script_h.read_int();
        self.sentence_font.num_xy[0] = self.script_h.read_int();
        self.sentence_font.num_xy[1] = self.script_h.read_int();
        self.sentence_font.font_size_xy[0] = self.script_h.read_int();
        self.sentence_font.font_size_xy[1] = self.script_h.read_int();
        self.sentence_font.pitch_xy[0] =
            self.script_h.read_int() + self.sentence_font.font_size_xy[0];
        self.sentence_font.pitch_xy[1] =
            self.script_h.read_int() + self.sentence_font.font_size_xy[1];
        self.sentence_font.wait_time = self.script_h.read_int();
        self.sentence_font.is_bold = self.script_h.read_int() != 0;
        self.sentence_font.is_shadow = self.script_h.read_int() != 0;
        let is_color;
        let mut buf;
        if self.allow_color_type_only {
            let mut c = false;
            buf = self.script_h.read_color(Some(&mut c));
            is_color = c;
            if !c {
                buf = self.script_h.read_str();
            }
        } else {
            buf = self.script_h.read_str();
            is_color = buf.first() == Some(&b'#');
        }
        if is_color {
            if let Some(c) = parse_color(&buf) {
                self.sentence_font.window_color = c;
            }
            self.sentence_font.is_transparent = true;
            let x = self.script_h.read_int();
            let y = self.script_h.read_int();
            let x2 = self.script_h.read_int();
            let y2 = self.script_h.read_int();
            self.sentence_font_info.orig_pos = Rect::new(x, y, x2 - x + 1, y2 - y + 1);
        } else {
            self.sentence_font.is_transparent = false;
            self.sentence_font_info.set_image_name(&buf);
            if let Some(mut anim) = self.load_tagged_animation(&buf, self.trans_mode) {
                anim.orig_pos.x = self.script_h.read_int();
                anim.orig_pos.y = self.script_h.read_int();
                self.sentence_font_info = anim;
            }
        }
        let r = self.sentence_font_info.orig_pos;
        self.sentence_font_info.pos = r;
        let r1 = self.screen_ratio1.max(1);
        let r2 = self.screen_ratio2.max(1);
        let mut font = self.sentence_font.clone();
        font.ttf_font = None;
        self.sentence_font.ttf_font = None;
        self.sentence_font.open_font(&self.font_file, r1, r2);
        self.update_sentence_font_pos();
        self.display_mode = DISPLAY_MODE_NORMAL;
        self.flush(REFRESH_NORMAL_MODE);
    }

    fn cmd_setwindow2(&mut self) {
        let mut is_color = false;
        let buf;
        if self.allow_color_type_only {
            buf = self.script_h.read_color(Some(&mut is_color));
        } else {
            buf = self.script_h.read_str();
            is_color = buf.first() == Some(&b'#');
        }
        if is_color {
            if let Some(c) = parse_color(&buf) {
                self.sentence_font.window_color = c;
            }
            self.sentence_font.is_transparent = true;
        } else {
            self.sentence_font.is_transparent = false;
            self.sentence_font_info.set_image_name(&buf);
            if let Some(anim) = self.load_tagged_animation(&buf, self.trans_mode) {
                self.sentence_font_info = anim;
            }
        }
        self.flush(self.refresh_mode());
    }

    /* ---------------------------------------- */
    /* audio                                    */

    fn cmd_mp3(&mut self, cmd: &str) -> u32 {
        let name = self.script_h.read_str();
        self.music_file_name = Some(name.clone());
        self.music_play_loop = cmd == "mp3loop" || cmd == "bgm" || cmd == "mp3save";
        if let Some(data) = self.load_asset_bytes(&name) {
            if let Some(d) = crate::platform::audio::AudioSystem::decode_bytes(&data) {
                self.audio.play_data(
                    MIX_BGM_CHANNEL_INDEX,
                    d,
                    self.music_play_loop,
                    self.music_volume as f32 / 100.0,
                );
            }
        }
        RET_CONTINUE
    }

    /* ---------------------------------------- */
    /* save / load                              */

    fn save_slot_path(&self, slot: i32) -> PathBuf {
        let base = self
            .save_path
            .clone()
            .unwrap_or_else(|| format!(".{}", std::path::MAIN_SEPARATOR));
        Path::new(&base).join(format!("save{slot}.dat"))
    }

    fn cmd_savegame(&mut self) -> u32 {
        let slot = self.script_h.read_int();
        let path = self.save_slot_path(slot);
        match self.write_save(&path) {
            Ok(()) => {}
            Err(e) => {
                if !self.errorsave {
                    eprintln!("could not save to {}: {e}", path.display());
                }
            }
        }
        RET_CONTINUE
    }

    fn cmd_loadgame(&mut self) -> u32 {
        let slot = self.script_h.read_int();
        let path = self.save_slot_path(slot);
        match self.read_save(&path) {
            Ok(()) => {}
            Err(e) => eprintln!("could not load {}: {e}", path.display()),
        }
        RET_CONTINUE
    }

    fn write_save(&mut self, path: &Path) -> std::io::Result<()> {
        let mut out: Vec<u8> = Vec::new();
        out.extend_from_slice(b"ONSRUST1");
        // Resume after the save command when this file is loaded.
        out.extend_from_slice(&(self.script_h.get_next() as u32).to_le_bytes());
        out.extend_from_slice(&(self.script_h.game_hash as u32).to_le_bytes());
        for v in &self.script_h.variable_data {
            out.extend_from_slice(&v.num.to_le_bytes());
        }
        for v in &self.script_h.variable_data {
            let s = v.str_.clone().unwrap_or_default();
            out.extend_from_slice(&(s.len() as u32).to_le_bytes());
            out.extend_from_slice(&s);
        }
        let arrays = self.script_h.arrays().to_vec();
        out.extend_from_slice(&(arrays.len() as u32).to_le_bytes());
        for a in arrays {
            out.extend_from_slice(&a.no.to_le_bytes());
            out.extend_from_slice(&(a.num_dim as u32).to_le_bytes());
            for d in a.dim {
                out.extend_from_slice(&d.to_le_bytes());
            }
            out.extend_from_slice(&(a.data.len() as u32).to_le_bytes());
            for v in &a.data {
                out.extend_from_slice(&v.to_le_bytes());
            }
        }
        let page = self
            .text_state
            .pages
            .get(self.text_state.current_page)
            .map(|p| p.text.clone())
            .unwrap_or_default();
        out.extend_from_slice(&(page.len() as u32).to_le_bytes());
        out.extend_from_slice(&page);
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        std::fs::File::create(path)?.write_all(&out)?;
        Ok(())
    }

    fn read_save(&mut self, path: &Path) -> std::io::Result<()> {
        let mut data = Vec::new();
        std::fs::File::open(path)?.read_to_end(&mut data)?;
        if data.len() < 16 || &data[..8] != b"ONSRUST1" {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                "not an ONScripter-Rust save file",
            ));
        }
        let mut p = 16usize;
        let mut take = |n: usize| -> std::io::Result<&[u8]> {
            if p + n > data.len() {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::UnexpectedEof,
                    "truncated save",
                ));
            }
            let s = &data[p..p + n];
            p += n;
            Ok(s)
        };
        let offset = u32::from_le_bytes(take(4)?.try_into().unwrap()) as usize;
        let _hash = u32::from_le_bytes(take(4)?.try_into().unwrap());
        let mut nums = Vec::with_capacity(4096);
        for _ in 0..4096 {
            nums.push(i32::from_le_bytes(take(4)?.try_into().unwrap()));
        }
        let mut strings = Vec::with_capacity(4096);
        for _ in 0..4096 {
            let n = u32::from_le_bytes(take(4)?.try_into().unwrap()) as usize;
            strings.push(Some(take(n)?.to_vec()));
        }
        let na = u32::from_le_bytes(take(4)?.try_into().unwrap()) as usize;
        let mut arrays = Vec::with_capacity(na);
        for _ in 0..na {
            let no = i32::from_le_bytes(take(4)?.try_into().unwrap());
            let nd = u32::from_le_bytes(take(4)?.try_into().unwrap()) as usize;
            let mut dim = [0i32; 20];
            for d in dim.iter_mut() {
                *d = i32::from_le_bytes(take(4)?.try_into().unwrap());
            }
            let ndata = u32::from_le_bytes(take(4)?.try_into().unwrap()) as usize;
            let mut values = Vec::with_capacity(ndata);
            for _ in 0..ndata {
                values.push(i32::from_le_bytes(take(4)?.try_into().unwrap()));
            }
            arrays.push(ArrayVariable {
                no,
                num_dim: nd,
                dim,
                data: values,
            });
        }
        let plen = u32::from_le_bytes(take(4)?.try_into().unwrap()) as usize;
        let page = take(plen)?.to_vec();

        for (i, n) in nums.into_iter().enumerate() {
            self.script_h.variable_data[i].num = n;
        }
        self.script_h.set_variable_strings(strings);
        self.script_h.replace_arrays(arrays);
        if self.text_state.pages.is_empty() {
            self.text_state.pages.push(Page::default());
        }
        self.text_state.pages[self.text_state.current_page].text = page;
        self.script_h.set_current(offset);
        if !self.text_state.pages[self.text_state.current_page]
            .text
            .is_empty()
        {
            self.redraw_current_page();
        }
        Ok(())
    }

    fn cmd_fileexist(&mut self, cmd: &str) -> u32 {
        self.read_int_target();
        let vi = self.script_h.current_variable.clone();
        let exists = if cmd == "fileexist" {
            let name = self.script_h.read_str();
            self.reader.file_length(&name) > 0
                || self
                    .archive_path
                    .iter()
                    .any(|p| Path::new(p).join(bytes_to_string(&name)).is_file())
        } else {
            let slot = self.script_h.read_int();
            self.save_slot_path(slot).is_file()
        };
        self.script_h.set_int(&vi, i32::from(exists), 0);
        RET_CONTINUE
    }

    fn cmd_savetime(&mut self) -> u32 {
        self.read_int_target();
        let vi = self.script_h.current_variable.clone();
        self.script_h.set_int(&vi, 0, 0);
        self.read_int_target();
        let vi = self.script_h.current_variable.clone();
        self.script_h.set_int(&vi, 0, 0);
        self.read_int_target();
        let vi = self.script_h.current_variable.clone();
        self.script_h.set_int(&vi, 0, 0);
        self.read_int_target();
        let vi = self.script_h.current_variable.clone();
        self.script_h.set_int(&vi, 0, 0);
        RET_CONTINUE
    }

    fn cmd_savescreenshot(&mut self) -> u32 {
        let name = self.script_h.read_str();
        let mut path = bytes_to_string(&name);
        if !path.to_ascii_lowercase().ends_with(".bmp") {
            path.push_str(".bmp");
        }
        let path = if Path::new(&path).is_absolute() {
            PathBuf::from(path)
        } else {
            Path::new(&self.script_h.script_path).join(path)
        };
        self.render_frame();
        if let Err(e) = self.screen_surface.save_bmp(&path) {
            eprintln!("savescreenshot '{}': {e}", path.display());
        }
        self.screenshot_surface = Some(self.screen_surface.clone());
        RET_CONTINUE
    }

    /* ---------------------------------------- */
    /* system                                   */

    fn cmd_systemcall(&mut self) -> u32 {
        if self.script_h.compare_string(b"skip") {
            self.script_h.read_name();
            self.skip_mode |= SKIP_NORMAL;
        } else if self.script_h.compare_string(b"reset") {
            self.script_h.read_name();
            self.reset_game();
        } else if self.script_h.compare_string(b"save") {
            self.script_h.read_name();
            self.cmd_savegame_slot(0);
        } else if self.script_h.compare_string(b"load") {
            self.script_h.read_name();
            self.cmd_loadgame_slot(0);
        } else if self.script_h.compare_string(b"end") {
            self.script_h.read_name();
            self.running = false;
        } else if self.script_h.compare_string(b"automode") {
            self.script_h.read_name();
            self.automode_flag = !self.automode_flag;
        } else if self.script_h.compare_string(b"windowerase") {
            self.script_h.read_name();
            self.leave_text_display_mode(true);
        } else {
            let name = self.script_h.read_name();
            let _ = name;
        }
        RET_CONTINUE
    }

    pub(super) fn cmd_savegame_slot(&mut self, slot: i32) {
        let path = self.save_slot_path(slot);
        if let Err(e) = self.write_save(&path) {
            eprintln!("save failed: {e}");
        }
    }

    fn cmd_loadgame_slot(&mut self, slot: i32) {
        let path = self.save_slot_path(slot);
        if let Err(e) = self.read_save(&path) {
            eprintln!("load failed: {e}");
        }
    }

    fn reset_game(&mut self) {
        self.script_h.reset();
        self.nests.clear();
        self.text_state.pages.clear();
        self.text_state.pages.push(Page::default());
        self.text_state.current_page = 0;
        self.text_state.start_page = 0;
        self.clear_current_page();
        self.reset_graphics();
        self.set_current_label_if_exists(b"start");
    }

    fn reset_graphics(&mut self) {
        for s in &mut self.gfx.sprites {
            s.remove();
        }
        for s in &mut self.gfx.sprites2 {
            s.remove();
        }
        for t in &mut self.gfx.tachi {
            t.remove();
        }
        let mut bg = AnimationInfo::new();
        bg.num_of_cells = 1;
        bg.trans_mode = crate::animation_info::TRANS_COPY;
        bg.alloc_image(self.screen_width, self.screen_height);
        bg.fill(0, 0, 0, 255);
        bg.orig_pos = Rect::new(0, 0, self.screen_width, self.screen_height);
        bg.pos = bg.orig_pos;
        self.gfx.bg = bg;
        self.display_mode = DISPLAY_MODE_NORMAL;
        self.text_on_flag = false;
        self.gfx.text_info.fill(0, 0, 0, 0);
        self.sentence_font.clear();
    }

    /// Sets the current label if it exists, without raising a fatal error.
    fn set_current_label_if_exists(&mut self, label: &[u8]) {
        if let Some(info) = self
            .script_h
            .labels
            .iter()
            .find(|l| !l.is_end && l.name.eq_ignore_ascii_case(label))
            .cloned()
        {
            self.current_label = info.clone();
            self.current_line = self.script_h.get_line_by_address(info.start_address);
            self.script_h.set_current(info.start_address);
        } else if let Some(first) = self.script_h.labels.first().cloned() {
            self.current_label = first.clone();
            self.current_line = self.script_h.get_line_by_address(first.start_address);
            self.script_h.set_current(first.start_address);
        }
    }

    fn cmd_input(&mut self) -> u32 {
        self.read_str_target();
        let mut line = String::new();
        let _ = std::io::stdin().read_line(&mut line);
        let s = line.trim_end_matches(['\r', '\n']).as_bytes().to_vec();
        self.script_h
            .set_str_variable(self.script_h.current_variable.var_no, Some(s));
        RET_CONTINUE
    }

    fn cmd_yesnobox(&mut self, cmd: &str) -> u32 {
        if cmd != "mesbox" {
            self.read_int_target();
            let vi = self.script_h.current_variable.clone();
            let answer = if self.answer_dialog_with_yes_ok { 1 } else { 0 };
            self.script_h.set_int(&vi, answer, 0);
        } else {
            let _ = self.script_h.read_str();
        }
        RET_CONTINUE
    }

    /* ---------------------------------------- */
    /* get commands                             */

    fn read_int_target(&mut self) {
        let _ = self.script_h.read_int();
    }

    fn read_str_target(&mut self) {
        let _ = self.script_h.read_str();
    }

    fn get_int_to_var(&mut self, value: i32) -> u32 {
        self.script_h.read_int();
        let vi = self.script_h.current_variable.clone();
        self.script_h.set_int(&vi, value, 0);
        RET_CONTINUE
    }

    fn cmd_getzxc(&mut self) -> u32 {
        self.script_h.read_int();
        let vi = self.script_h.current_variable.clone();
        let mut v = 0;
        if self.last_keypress == b'z' as i32 {
            v |= 1;
        }
        if self.last_keypress == b'x' as i32 {
            v |= 2;
        }
        if self.last_keypress == b'c' as i32 {
            v |= 4;
        }
        self.script_h.set_int(&vi, v, 0);
        RET_CONTINUE
    }

    fn cmd_getmousepos(&mut self) -> u32 {
        self.script_h.read_int();
        let vi = self.script_h.current_variable.clone();
        self.script_h.set_int(&vi, self.last_mouse_x, 0);
        self.script_h.read_int();
        let vi = self.script_h.current_variable.clone();
        self.script_h.set_int(&vi, self.last_mouse_y, 0);
        RET_CONTINUE
    }

    fn cmd_getcursorpos(&mut self) -> u32 {
        self.script_h.read_int();
        let vi = self.script_h.current_variable.clone();
        self.script_h.set_int(&vi, self.sentence_font.xy[0] / 2, 0);
        self.script_h.read_int();
        let vi = self.script_h.current_variable.clone();
        self.script_h.set_int(&vi, self.sentence_font.xy[1] / 2, 0);
        RET_CONTINUE
    }

    fn cmd_getspsize(&mut self) -> u32 {
        let no = self.script_h.read_int();
        let sprite = self.gfx.sprites.get(no.max(0) as usize);
        let (w, h, cells) = sprite
            .map(|s| (s.orig_pos.w, s.orig_pos.h, s.num_of_cells))
            .unwrap_or((0, 0, 1));
        self.script_h.read_variable(false);
        let vi = self.script_h.current_variable.clone();
        self.script_h.set_int(&vi, w, 0);
        self.script_h.read_variable(false);
        let vi = self.script_h.current_variable.clone();
        self.script_h.set_int(&vi, h, 0);
        if self.script_h.get_end_status() & END_COMMA != 0 {
            self.script_h.read_variable(false);
            let vi = self.script_h.current_variable.clone();
            self.script_h.set_int(&vi, cells, 0);
        }
        RET_CONTINUE
    }

    fn cmd_getspmode(&mut self) -> u32 {
        self.script_h.read_variable(false);
        self.script_h.push_variable();
        let vi = self.script_h.pushed_variable.clone();
        let no = self.script_h.read_int();
        let v = self
            .gfx
            .sprites
            .get(no.max(0) as usize)
            .map(|s| if s.visible { 1 } else { 0 })
            .unwrap_or(0);
        self.script_h.set_int(&vi, v, 0);
        RET_CONTINUE
    }

    fn cmd_gettext(&mut self) -> u32 {
        self.script_h.read_variable(false);
        self.script_h.push_variable();
        let no = self.script_h.pushed_variable.var_no;
        let mut page_no = 0i32;
        if self.script_h.is_name("getlogtext") {
            page_no = self.script_h.read_int();
        }
        let page_idx = if page_no > 0 {
            self.text_state
                .current_page
                .saturating_sub(page_no as usize)
        } else {
            self.text_state.current_page
        };
        let s = if page_no > 0 && page_idx == self.text_state.current_page {
            Vec::new()
        } else {
            self.text_state
                .pages
                .get(page_idx)
                .map(|p| strip_text_controls(&p.text))
                .unwrap_or_default()
        };
        self.script_h.set_str_variable(no, Some(s));
        RET_CONTINUE
    }

    fn cmd_gettag(&mut self) -> u32 {
        self.script_h.read_variable(false);
        self.script_h.push_variable();
        let no = self.script_h.pushed_variable.var_no;
        let page_no = if self.script_h.is_name("gettaglog") {
            self.script_h.read_int()
        } else {
            0
        };
        let page_idx = self
            .text_state
            .current_page
            .saturating_sub(page_no.max(0) as usize);
        let s = self
            .text_state
            .pages
            .get(page_idx)
            .and_then(|p| p.tag.clone())
            .unwrap_or_default();
        self.script_h.set_str_variable(no, Some(s));
        RET_CONTINUE
    }

    fn cmd_checkkey(&mut self) -> u32 {
        self.read_int_target();
        let key = self.script_h.read_str();
        let want = bytes_to_string(&key);
        let ok = match want.as_str() {
            "CTRL" => self.ctrl_pressed != 0,
            "SHIFT" => self.shift_pressed != 0,
            "RETURN" | "ENTER" => self.last_keypress == crate::input::SDLK_RETURN,
            " " | "SPACE" => self.last_keypress == crate::input::SDLK_SPACE,
            "PAGEUP" => self.last_keypress == crate::input::SDLK_PAGEUP,
            "PAGEDOWN" => self.last_keypress == crate::input::SDLK_PAGEDOWN,
            "UP" => self.last_keypress == crate::input::SDLK_UP,
            "DOWN" => self.last_keypress == crate::input::SDLK_DOWN,
            "LEFT" => self.last_keypress == crate::input::SDLK_LEFT,
            "RIGHT" => self.last_keypress == crate::input::SDLK_RIGHT,
            _ => want
                .chars()
                .next()
                .map(|c| c as i32 == self.last_keypress)
                .unwrap_or(false),
        };
        let vi = self.script_h.current_variable.clone();
        self.script_h.set_int(&vi, i32::from(ok), 0);
        RET_CONTINUE
    }

    /* ---------------------------------------- */
    /* strings, bars, misc                      */

    fn cmd_strsp(&mut self) -> u32 {
        let no = self.script_h.read_int();
        let text = self.script_h.read_str();
        let x = self.script_h.read_int();
        let y = self.script_h.read_int();
        self.script_h.read_int();
        self.script_h.read_int();
        let mut font = self.sentence_font.clone();
        font.clear();
        if let Some(surf) = self.render_string_surface(&text, &font) {
            let mut anim = AnimationInfo::new();
            anim.num_of_cells = 1;
            anim.trans_mode = TRANS_STRING;
            let (w, h) = (surf.w, surf.h);
            anim.set_image(surf);
            anim.orig_pos = Rect::new(x, y, w, h);
            anim.pos = anim.orig_pos;
            anim.visible = true;
            if let Some(slot) = self.gfx.sprites.get_mut(no.max(0) as usize) {
                *slot = anim;
            }
        }
        RET_CONTINUE
    }

    fn cmd_split(&mut self) -> u32 {
        self.script_h.read_int();
        let no = self.script_h.current_variable.var_no;
        let text = self.script_h.read_str();
        let delim = self.script_h.read_str();
        let parts: Vec<Vec<u8>> = if delim.is_empty() {
            vec![text]
        } else {
            text.split(|&c| c == delim[0]).map(|s| s.to_vec()).collect()
        };
        for (i, part) in parts.iter().enumerate() {
            self.script_h
                .set_str_variable(no + i as i32, Some(part.clone()));
        }
        RET_CONTINUE
    }

    fn cmd_prnum(&mut self) -> u32 {
        let no = self.script_h.read_int();
        let value = self.script_h.read_int();
        let x = self.script_h.read_int();
        let y = self.script_h.read_int();
        let fsx = self.script_h.read_int().max(1);
        let fsy = self.script_h.read_int().max(1);
        let color_s = self.read_color_str();
        let color = parse_color(&color_s).unwrap_or([0xff, 0xff, 0xff]);
        let text = self.script_h.get_string_from_integer(value, 3, false, true);
        let mut font = self.sentence_font.clone();
        font.clear();
        font.font_size_xy = [fsx, fsy];
        font.pitch_xy = [fsx, fsy + 2];
        font.off_color = color;
        if let Some(surf) = self.render_string_surface(&text, &font) {
            let mut anim = AnimationInfo::new();
            anim.num_of_cells = 1;
            anim.trans_mode = TRANS_STRING;
            let (w, h) = (surf.w, surf.h);
            anim.set_image(surf);
            anim.orig_pos = Rect::new(x, y, w, h);
            anim.pos = anim.orig_pos;
            anim.visible = true;
            if let Some(slot) = self.gfx.prnums.get_mut(no.max(0) as usize) {
                *slot = Some(anim);
            }
        }
        RET_CONTINUE
    }

    fn cmd_bar(&mut self) -> u32 {
        let no = self.script_h.read_int();
        let value = self.script_h.read_int();
        let x = self.script_h.read_int();
        let y = self.script_h.read_int();
        let max_width = self.script_h.read_int();
        let height = self.script_h.read_int();
        let max_param = self.script_h.read_int().max(1);
        let color_s = self.read_color_str();
        let color = parse_color(&color_s).unwrap_or([0xff, 0, 0]);
        let w = (max_width * value / max_param).max(0);
        let mut anim = AnimationInfo::new();
        anim.num_of_cells = 1;
        anim.trans_mode = crate::animation_info::TRANS_COPY;
        anim.alloc_image(w, height);
        anim.fill(color[0], color[1], color[2], 0xff);
        anim.orig_pos = Rect::new(x, y, w, height);
        anim.pos = anim.orig_pos;
        anim.visible = true;
        if let Some(slot) = self.gfx.bars.get_mut(no.max(0) as usize) {
            *slot = Some(anim);
        }
        RET_CONTINUE
    }

    fn cmd_blt(&mut self) -> u32 {
        let dx = self.script_h.read_int();
        let dy = self.script_h.read_int();
        let dw = self.script_h.read_int();
        let dh = self.script_h.read_int();
        let sx = self.script_h.read_int();
        let sy = self.script_h.read_int();
        let sw = self.script_h.read_int();
        let sh = self.script_h.read_int();
        if let Some(def) = self.gfx.btndef.image_surface.clone() {
            if dw > 0 && dh > 0 && sw > 0 && sh > 0 {
                if sw == dw && sh == dh {
                    self.accumulation_surface
                        .blit_from(&def, Rect::new(sx, sy, sw, sh), dx, dy);
                } else {
                    let tmp = def.resize_nearest(sw, sh);
                    self.accumulation_surface
                        .blit_from(&tmp, Rect::new(0, 0, sw, sh), dx, dy);
                }
            }
        }
        RET_CONTINUE
    }

    fn apply_nega(&mut self) {
        if self.nega_mode == 0 {
            return;
        }
        for p in &mut self.accumulation_surface.pixels {
            let r = 255 - (*p >> 16 & 0xff);
            let g = 255 - (*p >> 8 & 0xff);
            let b = 255 - (*p & 0xff);
            *p = argb(255, r as u8, g as u8, b as u8);
        }
    }

    pub fn play_sound_by_name(&mut self, name: &str, loop_flag: bool, channel: usize) -> bool {
        let data = self
            .load_asset(name)
            .and_then(|d| crate::platform::audio::AudioSystem::decode_bytes(&d));
        match data {
            Some(d) => {
                self.audio
                    .play_data(channel, d, loop_flag, self.music_volume as f32 / 100.0);
                true
            }
            None => {
                eprintln!("warning: could not load sound {name}");
                false
            }
        }
    }

    pub fn load_asset(&mut self, name: &str) -> Option<Vec<u8>> {
        self.load_asset_bytes(name.as_bytes())
    }

    pub fn load_asset_bytes(&mut self, name: &[u8]) -> Option<Vec<u8>> {
        let mut buf = Vec::new();
        let n = self.reader.get_file(name, &mut buf);
        if n > 0 {
            Some(buf)
        } else {
            std::fs::read(bytes_to_string(name)).ok()
        }
    }
}

/// Removes control markers from backlog text (`gettext`).
fn strip_text_controls(text: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(text.len());
    for ch in crate::font::decode_text(text) {
        let c = ch as u32;
        if c == crate::script_handler::LEFT_PAREN as u32 {
            out.push(b'(');
        } else if c == crate::script_handler::RIGHT_PAREN as u32 {
            out.push(b')');
        } else if c >= 0x20 {
            let mut buf = [0u8; 4];
            out.extend_from_slice(ch.encode_utf8(&mut buf).as_bytes());
        }
    }
    out
}

fn parse_number(tag: &[u8], mut i: usize) -> (Option<i32>, usize) {
    let mut sign = 1;
    if tag.get(i) == Some(&b'-') {
        sign = -1;
        i += 1;
    }
    let start = i;
    let mut v = 0i32;
    while i < tag.len() && tag[i].is_ascii_digit() {
        v = v.saturating_mul(10).saturating_add((tag[i] - b'0') as i32);
        i += 1;
    }
    if i == start {
        (None, i)
    } else {
        (Some(v * sign), i)
    }
}
