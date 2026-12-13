//! Script storage, tokenizer and variable model.
//!
//! This is a direct port of `ScriptHandler.{h,cpp}`.  ONScripter scripts are
//! byte streams (usually Shift-JIS, sometimes UTF-8 for the English fork), so
//! everything here works on `u8` slices.  Positions in the script are byte
//! offsets (`usize`) instead of C pointers.

use crate::dir_paths::DirPaths;
use crate::math::Color;
use std::collections::HashMap;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

pub const VARIABLE_RANGE: usize = 4096;
pub const STRING_BUFFER_LENGTH: usize = 2048;
pub const MAX_ERRBUF_LEN: usize = 512;

pub const END_NONE: u32 = 0;
pub const END_COMMA: u32 = 1;
pub const END_1BYTE_CHAR: u32 = 2;
pub const END_COMMA_READ: u32 = 4;

pub const VAR_NONE: i32 = 0;
pub const VAR_INT: i32 = 1;
pub const VAR_ARRAY: i32 = 2;
pub const VAR_STR: i32 = 4;
pub const VAR_CONST: i32 = 8;
pub const VAR_PTR: i32 = 16;

pub const TXTBTN_START: u8 = 0x01;
pub const LEFT_PAREN: u8 = 0x02;
pub const RIGHT_PAREN: u8 = 0x03;
pub const TXTBTN_END: u8 = 0x04;
pub const BACKSLASH: u8 = 0x1F;

pub const SCREEN_SIZE_640X480: i32 = 0;
pub const SCREEN_SIZE_800X600: i32 = 1;
pub const SCREEN_SIZE_400X300: i32 = 2;
pub const SCREEN_SIZE_320X240: i32 = 3;

pub const CMD_NONE: i32 = 0;
pub const CMD_BUILTIN: i32 = 1;
pub const CMD_TEXT: i32 = 2;
pub const CMD_USERDEF: i32 = 3;
pub const CMD_UNKNOWN: i32 = 4;

pub const NO_SCRIPT_PREF: i32 = 0;
pub const LATIN_SCRIPT: i32 = 1;
pub const JAPANESE_SCRIPT: i32 = 2;

pub const LABEL_LOG: usize = 0;
pub const FILE_LOG: usize = 1;

const OP_INVALID: i32 = 0;
const OP_PLUS: i32 = 2;
const OP_MINUS: i32 = 3;
const OP_MULT: i32 = 4;
const OP_DIV: i32 = 5;
const OP_MOD: i32 = 6;

#[inline]
pub fn is_two_byte(ch: u8) -> bool {
    (ch & 0xe0) == 0xe0 || (ch & 0xe0) == 0x80 || (0xa1..=0xfe).contains(&ch)
}

#[inline]
pub fn at(buf: &[u8], pos: usize) -> u8 {
    buf.get(pos).copied().unwrap_or(0)
}

#[inline]
pub fn skip_space(buf: &[u8], pos: &mut usize) {
    while at(buf, *pos) == b' ' || at(buf, *pos) == b'\t' {
        *pos += 1;
    }
}

#[inline]
pub fn eq(a: &[u8], b: &[u8]) -> bool {
    a == b
}

#[inline]
pub fn eq_str(a: &[u8], b: &str) -> bool {
    a == b.as_bytes()
}

/// Case-insensitive ASCII equality (used for commands, aliases and labels).
pub fn eq_i(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    a.iter()
        .zip(b.iter())
        .all(|(x, y)| x.to_ascii_lowercase() == y.to_ascii_lowercase())
}

pub fn bytes_to_string(bytes: &[u8]) -> String {
    // Scripts in the English fork are commonly UTF-8; Japanese games are
    // Shift-JIS.  Prefer UTF-8, falling back to Shift-JIS.
    if let Ok(s) = std::str::from_utf8(bytes) {
        s.to_string()
    } else {
        let (cow, _, _) = encoding_rs::SHIFT_JIS.decode(bytes);
        cow.into_owned()
    }
}

#[derive(Clone, Debug, Default)]
pub struct VariableData {
    pub num: i32,
    pub num_limit_flag: bool,
    pub num_limit_upper: i32,
    pub num_limit_lower: i32,
    pub str_: Option<Vec<u8>>,
}

impl VariableData {
    pub fn reset(&mut self, limit_reset: bool) {
        self.num = 0;
        if limit_reset {
            self.num_limit_flag = false;
        }
        self.str_ = None;
    }
}

#[derive(Clone, Debug, Default)]
pub struct ArrayVariable {
    pub no: i32,
    pub num_dim: usize,
    pub dim: [i32; 20],
    pub data: Vec<i32>,
}

#[derive(Clone, Debug, Default)]
pub struct VariableInfo {
    pub type_: i32,
    pub var_no: i32,
    pub array: ArrayVariable,
}

#[derive(Clone, Debug, Default)]
pub struct LabelInfo {
    pub name: Vec<u8>,
    pub label_header: usize,
    pub start_address: usize,
    pub start_line: i32,
    pub num_of_lines: i32,
    /// `true` for the synthetic end-of-script entry.
    pub is_end: bool,
}

#[derive(Clone, Debug, Default)]
pub struct LogInfo {
    pub names: Vec<Vec<u8>>,
    pub filename: &'static str,
}

#[derive(Clone, Debug)]
struct TmpVariable {
    vi: VariableInfo,
    num: i32,
    str_: Option<Vec<u8>>,
}

pub struct ScriptHandler {
    pub script_buffer: Vec<u8>,
    pub script_buffer_length: usize,
    pub current_script: usize,
    pub next_script: usize,
    pushed_current_script: usize,
    pushed_next_script: usize,
    internal_current_script: Option<usize>,
    internal_next_script: usize,
    internal_end_status: u32,
    internal_current_variable: VariableInfo,
    internal_pushed_variable: VariableInfo,

    pub string_buffer: Vec<u8>,
    string_counter: usize,
    pub str_string_buffer: Vec<u8>,
    pub saved_string_buffer: Vec<u8>,
    gosub_string_buffer: Vec<u8>,
    gosub_string_offset: i32,

    pub variable_data: Vec<VariableData>,
    extended_variable_data: HashMap<i32, VariableData>,
    pub current_variable: VariableInfo,
    pub pushed_variable: VariableInfo,

    root_array_variable: Vec<ArrayVariable>,
    current_array_index: Option<usize>,

    num_aliases: HashMap<Vec<u8>, i32>,
    str_aliases: HashMap<Vec<u8>, Vec<u8>>,

    pub labels: Vec<LabelInfo>,
    pub log_info: [LogInfo; 2],

    pub screen_size: i32,
    pub global_variable_border: i32,
    pub game_identifier: Option<Vec<u8>>,
    pub save_path: Option<Vec<u8>>,
    pub savedir: Option<Vec<u8>>,
    pub game_hash: i32,
    pub strict_warnings: bool,
    pub current_cmd: Vec<u8>,
    pub current_cmd_type: i32,
    pub errbuf: String,

    pub preferred_script: i32,
    pub default_script: i32,
    pub system_menu_script: i32,

    pub rgosub_wait_pos: Vec<usize>,
    pub rgosub_wait_1byte: Vec<bool>,
    pub total_rgosub_wait_size: usize,
    pub num_rgosub_waits: usize,
    pub cur_rgosub_wait: usize,
    pub is_rgosub_click: bool,
    pub rgosub_click_newpage: bool,
    pub rgosub_1byte_mode: bool,
    pub rgosub_flag: bool,
    pub ignore_textgosub_newline: bool,

    pub archive_path: DirPaths,
    pub script_path: String,
    pub text_flag: bool,
    pub end_status: u32,
    skip_enabled: bool,
    kidokuskip_flag: bool,
    kidoku_buffer: Vec<u8>,
    linepage_flag: bool,
    textgosub_flag: bool,
    clickstr_list: Option<Vec<u8>>,
    english_mode: bool,
    key_table: [u8; 256],
    key_table_flag: bool,
    pub fatal_error: Option<String>,
    tmp_variables: Vec<TmpVariable>,
    label_dirty: bool,
}

impl Default for ScriptHandler {
    fn default() -> Self {
        Self::new()
    }
}

impl ScriptHandler {
    pub fn new() -> ScriptHandler {
        let mut h = ScriptHandler {
            script_buffer: Vec::new(),
            script_buffer_length: 0,
            current_script: 0,
            next_script: 0,
            pushed_current_script: 0,
            pushed_next_script: 0,
            internal_current_script: None,
            internal_next_script: 0,
            internal_end_status: END_NONE,
            internal_current_variable: VariableInfo::default(),
            internal_pushed_variable: VariableInfo::default(),
            string_buffer: Vec::with_capacity(STRING_BUFFER_LENGTH),
            string_counter: 0,
            str_string_buffer: Vec::with_capacity(STRING_BUFFER_LENGTH),
            saved_string_buffer: Vec::new(),
            gosub_string_buffer: Vec::new(),
            gosub_string_offset: 0,
            variable_data: vec![VariableData::default(); VARIABLE_RANGE],
            extended_variable_data: HashMap::new(),
            current_variable: VariableInfo::default(),
            pushed_variable: VariableInfo::default(),
            root_array_variable: Vec::new(),
            current_array_index: None,
            num_aliases: HashMap::new(),
            str_aliases: HashMap::new(),
            labels: Vec::new(),
            log_info: [
                LogInfo {
                    names: Vec::new(),
                    filename: "NScrllog.dat",
                },
                LogInfo {
                    names: Vec::new(),
                    filename: "NScrflog.dat",
                },
            ],
            screen_size: SCREEN_SIZE_640X480,
            global_variable_border: 200,
            game_identifier: None,
            save_path: None,
            savedir: None,
            game_hash: 0,
            strict_warnings: false,
            current_cmd: Vec::new(),
            current_cmd_type: CMD_NONE,
            errbuf: String::new(),
            preferred_script: NO_SCRIPT_PREF,
            default_script: NO_SCRIPT_PREF,
            system_menu_script: NO_SCRIPT_PREF,
            rgosub_wait_pos: Vec::new(),
            rgosub_wait_1byte: Vec::new(),
            total_rgosub_wait_size: 0,
            num_rgosub_waits: 0,
            cur_rgosub_wait: 0,
            is_rgosub_click: false,
            rgosub_click_newpage: false,
            rgosub_1byte_mode: false,
            rgosub_flag: false,
            ignore_textgosub_newline: false,
            archive_path: DirPaths::default(),
            script_path: String::new(),
            text_flag: true,
            end_status: END_NONE,
            skip_enabled: false,
            kidokuskip_flag: false,
            kidoku_buffer: Vec::new(),
            linepage_flag: false,
            textgosub_flag: false,
            clickstr_list: None,
            english_mode: false,
            key_table: std::array::from_fn(|i| i as u8),
            key_table_flag: false,
            fatal_error: None,
            tmp_variables: Vec::new(),
            label_dirty: true,
        };
        h.set_key_table(None);
        h
    }

    pub fn reset(&mut self) {
        for v in &mut self.variable_data {
            v.reset(true);
        }
        self.extended_variable_data.clear();
        self.root_array_variable.clear();
        self.current_array_index = None;
        self.log_info[LABEL_LOG].names.clear();
        self.log_info[FILE_LOG].names.clear();
        self.num_aliases.clear();
        self.str_aliases.clear();
        self.end_status = END_NONE;
        self.kidokuskip_flag = false;
        self.text_flag = true;
        self.linepage_flag = false;
        self.english_mode = false;
        self.textgosub_flag = false;
        self.skip_enabled = false;
        self.clickstr_list = None;
        self.internal_current_script = None;
        self.preferred_script = self.default_script;
        self.rgosub_wait_pos.clear();
        self.rgosub_wait_1byte.clear();
        self.total_rgosub_wait_size = 0;
        self.num_rgosub_waits = 0;
        self.cur_rgosub_wait = 0;
        self.is_rgosub_click = false;
        self.rgosub_click_newpage = false;
        self.rgosub_1byte_mode = false;
        self.fatal_error = None;
    }

    pub fn set_key_table(&mut self, table: Option<&[u8; 256]>) {
        if let Some(t) = table {
            self.key_table = *t;
            self.key_table_flag = true;
        } else {
            self.key_table = std::array::from_fn(|i| i as u8);
            self.key_table_flag = false;
        }
    }

    pub fn set_savedir(&mut self, dir: &str) {
        let base = self
            .save_path
            .as_ref()
            .map(|p| bytes_to_string(p))
            .unwrap_or_default();
        self.savedir = Some(format!("{}{}{}", base, dir, std::path::MAIN_SEPARATOR).into_bytes());
    }

    /* ---------------------------------------- */
    /* basic parser functions                   */

    fn push_char(&mut self, ch: u8) {
        if self.string_counter + 1 >= STRING_BUFFER_LENGTH {
            self.error_and_exit(
                "addStringBuffer: string length exceeds 2048.",
                "Script Error",
            );
            return;
        }
        if self.string_counter < self.string_buffer.len() {
            self.string_buffer[self.string_counter] = ch;
        } else {
            self.string_buffer.push(ch);
        }
        self.string_counter += 1;
    }

    fn set_string_buffer(&mut self, bytes: &[u8]) {
        self.string_buffer.clear();
        self.string_buffer.extend_from_slice(bytes);
        self.string_counter = self.string_buffer.len();
    }

    pub fn get_string_buffer(&self) -> &[u8] {
        &self.string_buffer[..self.string_counter.min(self.string_buffer.len())]
    }

    pub fn save_string_buffer(&mut self) -> Vec<u8> {
        self.saved_string_buffer = self.get_string_buffer().to_vec();
        self.saved_string_buffer.clone()
    }

    pub fn push_string_buffer(&mut self, offset: i32) {
        self.gosub_string_buffer = self.get_string_buffer().to_vec();
        self.gosub_string_offset = offset;
    }

    pub fn pop_string_buffer(&mut self) -> i32 {
        let saved = self.gosub_string_buffer.clone();
        self.set_string_buffer(&saved);
        self.text_flag = true;
        self.gosub_string_offset
    }

    #[allow(unused_assignments)]
    pub fn read_token(&mut self) {
        self.current_script = self.next_script;
        let mut buf = self.current_script;
        self.end_status = END_NONE;
        self.current_variable.type_ = VAR_NONE;
        self.num_rgosub_waits = 0;
        self.cur_rgosub_wait = 0;
        self.text_flag = false;
        self.string_counter = 0;
        self.string_buffer.clear();

        if self.rgosub_flag && self.is_rgosub_click {
            let ch = if self.rgosub_click_newpage {
                b'\\'
            } else {
                b'@'
            };
            self.push_char(ch);
            if self.rgosub_1byte_mode {
                self.push_char(b'`');
            }
            self.rgosub_wait_1byte.push(self.rgosub_1byte_mode);
            self.rgosub_wait_pos.push(buf);
            self.num_rgosub_waits += 1;
            self.text_flag = true;
            if !self.rgosub_1byte_mode {
                skip_space(&self.script_buffer, &mut buf);
            }
        } else {
            skip_space(&self.script_buffer, &mut buf);
        }

        self.mark_as_kidoku(Some(buf));

        'top: loop {
            if !self.is_rgosub_click {
                self.string_counter = 0;
                self.string_buffer.clear();
            }
            let mut ch = at(&self.script_buffer, buf);
            if ch == b';' && !self.is_rgosub_click {
                while ch != b'\n' && ch != 0 {
                    self.push_char(ch);
                    buf += 1;
                    ch = at(&self.script_buffer, buf);
                }
            } else if self.is_rgosub_click
                || ch & 0x80 != 0
                || ch.is_ascii_digit()
                || matches!(
                    ch,
                    b'@' | b'\\'
                        | b'/'
                        | b'%'
                        | b'?'
                        | b'$'
                        | b'['
                        | b'('
                        | b'`'
                        | b'!'
                        | b'#'
                        | b','
                        | b'{'
                        | b'<'
                        | b'>'
                        | b'"'
                )
            {
                // text
                let mut ignore_click_flag = false;
                let mut clickstr_flag;
                let mut in_pretext_tag = ch == b'[';
                let is_nscr_english = self.english_mode && ch == b'>';
                if is_nscr_english {
                    buf += 1;
                    ch = at(&self.script_buffer, buf);
                }
                let mut in_1byte_mode = is_nscr_english;
                if self.is_rgosub_click {
                    in_1byte_mode = self.rgosub_1byte_mode;
                }

                loop {
                    if self.rgosub_flag && self.num_rgosub_waits == self.total_rgosub_wait_size {
                        self.total_rgosub_wait_size = (self.total_rgosub_wait_size * 2).max(4);
                    }
                    let mut tmp = buf;
                    skip_space(&self.script_buffer, &mut tmp);
                    if !(is_nscr_english || in_1byte_mode)
                        || at(&self.script_buffer, tmp) == b'\n'
                        || at(&self.script_buffer, tmp) == 0
                    {
                        buf = tmp;
                        ch = at(&self.script_buffer, buf);
                    }
                    if ch == b'\n' || ch == 0 {
                        break;
                    }
                    if is_two_byte(ch) {
                        if !in_pretext_tag && !ignore_click_flag && self.check_clickstr_at(buf) > 0
                        {
                            clickstr_flag = true;
                        } else {
                            clickstr_flag = false;
                        }
                        self.push_char(ch);
                        buf += 1;
                        ch = at(&self.script_buffer, buf);
                        if ch == b'\n' || ch == 0 {
                            break;
                        }
                        self.push_char(ch);
                        buf += 1;
                        ch = at(&self.script_buffer, buf);
                        if clickstr_flag {
                            self.push_char(b'\\');
                            self.push_char(b'@');
                            if self.textgosub_flag {
                                let mut t = buf;
                                skip_space(&self.script_buffer, &mut t);
                                if self.ignore_textgosub_newline
                                    && at(&self.script_buffer, t) == b'\n'
                                {
                                    buf = t + 1;
                                }
                                break;
                            }
                            if self.rgosub_flag {
                                self.rgosub_wait_1byte.push(in_1byte_mode);
                                self.rgosub_wait_pos.push(buf + 1);
                                self.num_rgosub_waits += 1;
                            }
                        }
                        ignore_click_flag = false;
                        clickstr_flag = false;
                    } else {
                        if ch == b'`' {
                            self.push_char(ch);
                            buf += 1;
                            ch = at(&self.script_buffer, buf);
                            if !is_nscr_english {
                                in_1byte_mode = !in_1byte_mode;
                            }
                        } else if in_pretext_tag && ch == b']' {
                            self.push_char(ch);
                            buf += 1;
                            ch = at(&self.script_buffer, buf);
                            in_pretext_tag = false;
                            in_1byte_mode = false;
                        } else if in_1byte_mode {
                            if in_pretext_tag {
                                self.push_char(ch);
                                buf += 1;
                                continue;
                            }
                            if ch == b'$' {
                                if at(&self.script_buffer, buf + 1) == b'$' {
                                    buf += 1;
                                } else {
                                    self.add_str_variable(&mut buf);
                                    ch = at(&self.script_buffer, buf);
                                    ignore_click_flag = false;
                                    continue;
                                }
                            }
                            if ch == b'_' && self.check_clickstr_at(buf + 1) > 0 {
                                ignore_click_flag = true;
                                buf += 1;
                                continue;
                            }
                            if ch == b'@' || ch == b'\\' {
                                if !ignore_click_flag {
                                    self.push_char(ch);
                                    if self.rgosub_flag {
                                        self.rgosub_wait_1byte.push(in_1byte_mode);
                                        self.rgosub_wait_pos.push(buf + 1);
                                        self.num_rgosub_waits += 1;
                                    }
                                }
                                if self.textgosub_flag {
                                    buf += 1;
                                    let mut t = buf;
                                    skip_space(&self.script_buffer, &mut t);
                                    if self.ignore_textgosub_newline
                                        && at(&self.script_buffer, t) == b'\n'
                                    {
                                        buf = t + 1;
                                    }
                                    break;
                                }
                                buf += 1;
                                ch = at(&self.script_buffer, buf);
                                continue;
                            }
                            if !ignore_click_flag && self.check_clickstr_at(buf) > 0 {
                                clickstr_flag = true;
                            } else {
                                clickstr_flag = false;
                            }
                            if ch == b'(' {
                                self.push_char(LEFT_PAREN);
                            } else if ch == b')' {
                                self.push_char(RIGHT_PAREN);
                            } else if ch == b'\n' || ch == 0 {
                                break;
                            } else {
                                self.push_char(ch);
                            }
                            buf += 1;
                            ch = at(&self.script_buffer, buf);
                            if clickstr_flag {
                                self.push_char(b'\\');
                                self.push_char(b'@');
                                if self.textgosub_flag {
                                    break;
                                }
                                if self.rgosub_flag {
                                    self.rgosub_wait_1byte.push(in_1byte_mode);
                                    self.rgosub_wait_pos.push(buf);
                                    self.num_rgosub_waits += 1;
                                }
                            }
                            ignore_click_flag = false;
                            clickstr_flag = false;
                        } else {
                            // !in_1byte_mode
                            if in_pretext_tag {
                                self.push_char(ch);
                                buf += 1;
                                ch = at(&self.script_buffer, buf);
                                continue;
                            } else if ch == b'@' || ch == b'\\' {
                                if !ignore_click_flag {
                                    self.push_char(ch);
                                    if self.rgosub_flag {
                                        self.rgosub_wait_1byte.push(in_1byte_mode);
                                        self.rgosub_wait_pos.push(buf + 1);
                                        self.num_rgosub_waits += 1;
                                    }
                                }
                                if self.textgosub_flag {
                                    buf += 1;
                                    let mut t = buf;
                                    skip_space(&self.script_buffer, &mut t);
                                    if self.ignore_textgosub_newline
                                        && at(&self.script_buffer, t) == b'\n'
                                    {
                                        buf = t + 1;
                                    }
                                    break;
                                }
                                buf += 1;
                                ch = at(&self.script_buffer, buf);
                                continue;
                            }
                            if ch == b'%' || ch == b'?' {
                                self.add_int_variable(&mut buf, false);
                            } else if ch == b'$' {
                                self.add_str_variable(&mut buf);
                            } else if ch == b'<' {
                                self.push_char(TXTBTN_START);
                                buf += 1;
                            } else if ch == b'>' {
                                self.push_char(TXTBTN_END);
                                buf += 1;
                            } else if ch == b'{' {
                                self.read_tmp_variable_block(&mut buf);
                            } else {
                                if ch == b'_' {
                                    ignore_click_flag = true;
                                } else {
                                    ignore_click_flag = false;
                                }
                                self.push_char(ch);
                                buf += 1;
                                if at(&self.script_buffer, buf) == b' ' {
                                    self.push_char(b' ');
                                    buf += 1;
                                }
                            }
                            ch = at(&self.script_buffer, buf);
                            if ch == b'\n' || ch == 0 {
                                break;
                            }
                        }
                    }
                }

                // apply {}-style temporary variables
                let tmp = std::mem::take(&mut self.tmp_variables);
                for t in tmp {
                    if t.vi.type_ & VAR_INT != 0 {
                        self.set_int(&t.vi.clone(), t.num, 0);
                    } else if t.vi.type_ & VAR_STR != 0 {
                        let vd = self.get_variable_data_mut(t.vi.var_no);
                        vd.str_ = t.str_;
                    }
                }
                self.tmp_variables.clear();
                self.text_flag = true;
            } else if ch.is_ascii_lowercase() || ch.is_ascii_uppercase() || ch == b'_' {
                // command
                loop {
                    if ch.is_ascii_uppercase() {
                        ch = ch.to_ascii_lowercase();
                    }
                    self.push_char(ch);
                    buf += 1;
                    ch = at(&self.script_buffer, buf);
                    if !(ch.is_ascii_lowercase()
                        || ch.is_ascii_uppercase()
                        || ch.is_ascii_digit()
                        || ch == b'_')
                    {
                        break;
                    }
                }
            } else if ch == b'*' {
                self.read_label();
                return;
            } else if ch == b'\n' && !self.is_rgosub_click {
                self.push_char(ch);
                buf += 1;
                self.mark_as_kidoku(Some(buf));
            } else if ch == b'~' || ch == b':' {
                self.push_char(ch);
                buf += 1;
                self.mark_as_kidoku(Some(buf));
            } else if ch != 0 {
                eprintln!(
                    "readToken: skip unknown heading character {} ({:#x})",
                    ch as char, ch
                );
                buf += 1;
                continue 'top;
            }
            self.is_rgosub_click = false;
            self.next_script = self.check_comma(buf);
            return;
        }
    }

    fn read_tmp_variable_block(&mut self, buf: &mut usize) {
        *buf += 1;
        self.push_current(*buf);
        self.next_script = *buf;
        while at(&self.script_buffer, *buf) != b'}' {
            self.read_variable(false);
            self.push_variable();
            let vi = self.pushed_variable.clone();
            let mut num = self.get_variable_data(vi.var_no).num;
            let mut str_ = None;
            let mut b = self.next_script;
            if vi.type_ & VAR_INT != 0 {
                num = self.parse_int_expression(&mut b);
            } else if vi.type_ & VAR_STR != 0 {
                let mut invar_1byte_mode = false;
                let mut out = Vec::new();
                while at(&self.script_buffer, b) != b'\n'
                    && at(&self.script_buffer, b) != 0
                    && (invar_1byte_mode
                        || (at(&self.script_buffer, b) != b','
                            && at(&self.script_buffer, b) != b'}'))
                {
                    let c = at(&self.script_buffer, b);
                    if c == b'`' {
                        invar_1byte_mode = !invar_1byte_mode;
                    }
                    if out.len() + 1 >= STRING_BUFFER_LENGTH {
                        self.error_and_exit(
                            "readToken: var string length exceeds 2048 bytes.",
                            "Script Error",
                        );
                        break;
                    }
                    if is_two_byte(c) {
                        out.push(c);
                        b += 1;
                        out.push(at(&self.script_buffer, b));
                        b += 1;
                    } else if c == b'\\' || c == BACKSLASH {
                        out.push(b'\\');
                        b += 1;
                    } else {
                        out.push(c);
                        b += 1;
                    }
                }
                str_ = Some(out);
            }
            self.tmp_variables.push(TmpVariable { vi, num, str_ });
            self.next_script = self.check_comma(b);
            *buf = self.next_script;
            if self.end_status & END_COMMA == 0 {
                break;
            }
        }
        self.end_status = END_NONE;
        self.current_variable.type_ = VAR_NONE;
        self.pop_current();
        if at(&self.script_buffer, *buf) == b'}' {
            *buf += 1;
        }
    }

    pub fn read_name(&mut self) -> Vec<u8> {
        self.end_status = END_NONE;
        self.current_variable.type_ = VAR_NONE;
        self.current_script = self.next_script;
        let mut buf = self.current_script;
        skip_space(&self.script_buffer, &mut buf);
        self.string_counter = 0;
        self.string_buffer.clear();
        let mut ch = at(&self.script_buffer, buf);
        if ch.is_ascii_alphabetic() || ch == b'_' {
            loop {
                if ch.is_ascii_uppercase() {
                    ch = ch.to_ascii_lowercase();
                }
                self.push_char(ch);
                buf += 1;
                ch = at(&self.script_buffer, buf);
                if !(ch.is_ascii_alphanumeric() || ch == b'_') {
                    break;
                }
            }
        }
        self.next_script = self.check_comma(buf);
        self.get_string_buffer().to_vec()
    }

    pub fn read_color(&mut self, is_color: Option<&mut bool>) -> Vec<u8> {
        self.end_status = END_NONE;
        self.current_variable.type_ = VAR_NONE;
        self.current_script = self.next_script;
        let mut buf = self.current_script;
        skip_space(&self.script_buffer, &mut buf);
        self.string_counter = 0;
        self.string_buffer.clear();
        self.push_char(b'#');
        buf += 1; // skip the '#'
        let mut i = 0;
        while i < 6 {
            let ch = at(&self.script_buffer, buf);
            if ch.is_ascii_hexdigit() {
                self.push_char(ch);
                buf += 1;
                i += 1;
            } else {
                break;
            }
        }
        let mut valid = true;
        if i != 6 {
            valid = false;
            if let Some(flag) = is_color {
                *flag = false;
                self.string_counter = 0;
                self.string_buffer.clear();
                return Vec::new();
            } else {
                self.error_and_exit("readColor: not a valid color type.", "Script Error");
            }
        }
        self.next_script = self.check_comma(buf);
        if let Some(flag) = is_color {
            *flag = valid;
        }
        self.get_string_buffer().to_vec()
    }

    pub fn read_label(&mut self) -> Vec<u8> {
        self.end_status = END_NONE;
        self.current_variable.type_ = VAR_NONE;
        self.current_script = self.next_script;
        let mut buf = self.current_script;
        skip_space(&self.script_buffer, &mut buf);
        let mut tmp: Option<usize> = None;
        self.string_counter = 0;
        self.string_buffer.clear();
        let mut ch = at(&self.script_buffer, buf);
        if ch == b'$' || ch == b'"' || ch == b'`' {
            // `readLabel` accepts a label supplied through a string variable,
            // a quoted literal or a 1-byte literal.
            self.parse_str(&mut buf);
            tmp = Some(buf);
            let label_str = self.str_string_buffer.clone();
            self.string_counter = 0;
            self.string_buffer.clear();
            let mut i = 0usize;
            skip_space(&label_str, &mut i);
            let mut c = at(&label_str, i);
            if c == b'*' {
                while c == b'*' {
                    self.push_char(c);
                    i += 1;
                    c = at(&label_str, i);
                }
                skip_space(&label_str, &mut i);
                c = at(&label_str, i);
                while c.is_ascii_alphanumeric() || c == b'_' {
                    self.push_char(if c.is_ascii_uppercase() {
                        c.to_ascii_lowercase()
                    } else {
                        c
                    });
                    i += 1;
                    c = at(&label_str, i);
                }
            }
            if self.string_counter <= 1 {
                self.error_and_exit(
                    &format!(
                        "Invalid label specification '{}'",
                        bytes_to_string(&label_str)
                    ),
                    "Script Error",
                );
            }
            self.next_script = self.check_comma(tmp.unwrap_or(buf));
            return self.get_string_buffer().to_vec();
        }
        if ch == b'*' {
            while ch == b'*' {
                self.push_char(ch);
                buf += 1;
                ch = at(&self.script_buffer, buf);
            }
            skip_space(&self.script_buffer, &mut buf);
            ch = at(&self.script_buffer, buf);
            while ch.is_ascii_alphanumeric() || ch == b'_' {
                self.push_char(if ch.is_ascii_uppercase() {
                    ch.to_ascii_lowercase()
                } else {
                    ch
                });
                buf += 1;
                ch = at(&self.script_buffer, buf);
            }
        }
        if self.string_counter <= 1 {
            self.error_and_exit("Invalid label specification", "Script Error");
        }
        if let Some(t) = tmp {
            buf = t;
        }
        self.next_script = self.check_comma(buf);
        self.get_string_buffer().to_vec()
    }

    pub fn read_str(&mut self) -> Vec<u8> {
        self.end_status = END_NONE;
        self.current_variable.type_ = VAR_NONE;
        self.current_script = self.next_script;
        let mut buf = self.current_script;
        skip_space(&self.script_buffer, &mut buf);
        self.string_counter = 0;
        self.string_buffer.clear();
        loop {
            self.parse_str(&mut buf);
            buf = self.check_comma(buf);
            self.string_counter += self.str_string_buffer.len();
            if self.string_counter + 1 >= STRING_BUFFER_LENGTH {
                self.error_and_exit("readStr: string length exceeds 2048 bytes.", "Script Error");
            }
            let s = self.str_string_buffer.clone();
            self.string_buffer.extend_from_slice(&s);
            self.string_counter = self.string_buffer.len();
            if at(&self.script_buffer, buf) != b'+' {
                break;
            }
            buf += 1;
        }
        self.next_script = buf;
        self.get_string_buffer().to_vec()
    }

    pub fn read_int(&mut self) -> i32 {
        self.string_counter = 0;
        self.string_buffer.clear();
        self.end_status = END_NONE;
        self.current_variable.type_ = VAR_NONE;
        self.current_script = self.next_script;
        let mut buf = self.current_script;
        skip_space(&self.script_buffer, &mut buf);
        let ret = self.parse_int_expression(&mut buf);
        self.next_script = self.check_comma(buf);
        ret
    }

    pub fn skip_token(&mut self) {
        let mut buf = self.current_script;
        skip_space(&self.script_buffer, &mut buf);
        let mut quat_flag = false;
        let mut text_flag = false;
        loop {
            let ch = at(&self.script_buffer, buf);
            if ch == b'\n' || (!quat_flag && !text_flag && (ch == b':' || ch == b';')) {
                break;
            }
            if ch == b'"' {
                quat_flag = !quat_flag;
            }
            if is_two_byte(ch) {
                buf += 2;
                if !quat_flag {
                    text_flag = true;
                }
            } else {
                buf += 1;
            }
        }
        if text_flag && at(&self.script_buffer, buf) == b'\n' {
            buf += 1;
        }
        self.next_script = buf;
    }

    /* ---------------------------------------- */
    /* script address helpers                   */

    pub fn get_current(&self) -> usize {
        self.current_script
    }

    pub fn get_next(&self) -> usize {
        self.next_script
    }

    pub fn set_current(&mut self, pos: usize) {
        self.current_script = pos;
        self.next_script = pos;
    }

    pub fn push_current(&mut self, pos: usize) {
        self.pushed_current_script = self.current_script;
        self.pushed_next_script = self.next_script;
        self.current_script = pos;
        self.next_script = pos;
    }

    pub fn pop_current(&mut self) {
        self.current_script = self.pushed_current_script;
        self.next_script = self.pushed_next_script;
    }

    pub fn enter_external_script(&mut self, pos: usize) {
        self.internal_current_script = Some(self.current_script);
        self.current_script = pos;
        self.internal_next_script = self.next_script;
        self.next_script = pos;
        self.internal_end_status = self.end_status;
        self.internal_current_variable = self.current_variable.clone();
        self.internal_pushed_variable = self.pushed_variable.clone();
    }

    pub fn leave_external_script(&mut self) {
        if let Some(p) = self.internal_current_script.take() {
            self.current_script = p;
            self.next_script = self.internal_next_script;
            self.end_status = self.internal_end_status;
            self.current_variable = self.internal_current_variable.clone();
            self.pushed_variable = self.internal_pushed_variable.clone();
        }
    }

    pub fn is_external_script(&self) -> bool {
        self.internal_current_script.is_some()
    }

    pub fn get_offset(&self, pos: usize) -> i32 {
        pos as i32
    }

    pub fn get_address(&self, offset: i32) -> usize {
        offset.max(0) as usize
    }

    pub fn get_line_by_address(&self, address: usize) -> i32 {
        let label = self.get_label_by_address(address);
        let mut addr = label.label_header;
        let mut line = 0;
        while addr < address && addr < self.script_buffer.len() {
            if self.script_buffer[addr] == b'\n' {
                line += 1;
            }
            addr += 1;
        }
        line
    }

    pub fn get_address_by_line(&self, line: i32) -> usize {
        let label = self.get_label_by_line(line);
        let mut l = line - label.start_line;
        let mut addr = label.label_header;
        while l > 0 && addr < self.script_buffer.len() {
            while addr < self.script_buffer.len() && self.script_buffer[addr] != b'\n' {
                addr += 1;
            }
            addr += 1;
            l -= 1;
        }
        addr
    }

    pub fn get_label_by_address(&self, address: usize) -> LabelInfo {
        let mut result = self.labels.first().cloned().unwrap_or_default();
        for lab in &self.labels {
            if lab.label_header <= address {
                result = lab.clone();
            } else {
                break;
            }
        }
        result
    }

    pub fn get_label_by_line(&self, line: i32) -> LabelInfo {
        let mut result = self.labels.first().cloned().unwrap_or_default();
        for lab in &self.labels {
            if lab.start_line <= line {
                result = lab.clone();
            } else {
                break;
            }
        }
        result
    }

    pub fn is_name(&self, name: &str) -> bool {
        let sb = self.get_string_buffer();
        sb.starts_with(name.as_bytes())
    }

    pub fn is_text(&self) -> bool {
        self.text_flag
    }

    pub fn compare_string(&self, buf: &[u8]) -> bool {
        let mut pos = self.next_script;
        skip_space(&self.script_buffer, &mut pos);
        for (i, &want) in buf.iter().enumerate() {
            let mut ch = at(&self.script_buffer, pos + i);
            if ch.is_ascii_uppercase() {
                ch = ch.to_ascii_lowercase();
            }
            if ch != want.to_ascii_lowercase() {
                return false;
            }
        }
        true
    }

    pub fn skip_line(&mut self, no: i32) {
        for _ in 0..no.max(0) {
            while self.current_script < self.script_buffer.len()
                && self.script_buffer[self.current_script] != b'\n'
            {
                self.current_script += 1;
            }
            self.current_script = (self.current_script + 1).min(self.script_buffer.len());
        }
        self.next_script = self.current_script;
    }

    pub fn set_linepage(&mut self, val: bool) {
        self.linepage_flag = val;
    }

    pub fn is_kidoku(&self) -> bool {
        self.skip_enabled
    }

    pub fn mark_as_kidoku(&mut self, address: Option<usize>) {
        if !self.kidokuskip_flag || self.internal_current_script.is_some() {
            return;
        }
        let offset = address.unwrap_or(self.current_script);
        if self.kidoku_buffer.is_empty() {
            return;
        }
        let idx = offset / 8;
        if idx >= self.kidoku_buffer.len() {
            return;
        }
        let mask = 1u8 << (offset % 8);
        self.skip_enabled = (self.kidoku_buffer[idx] & mask) != 0;
        self.kidoku_buffer[idx] |= mask;
    }

    pub fn set_kidokuskip(&mut self, flag: bool) {
        self.kidokuskip_flag = flag;
    }

    pub fn save_kidoku_data(&mut self) {
        self.write_file("kidoku.dat", &self.kidoku_buffer.clone(), true, false);
    }

    pub fn load_kidoku_data(&mut self) {
        self.set_kidokuskip(true);
        let n = self.script_buffer_length / 8 + 1;
        self.kidoku_buffer = vec![0; n];
        if let Some(data) = self.read_file("kidoku.dat", false, false) {
            let n = n.min(data.len());
            self.kidoku_buffer[..n].copy_from_slice(&data[..n]);
        }
    }

    /* ---------------------------------------- */
    /* variables                                */

    pub fn arrays(&self) -> &[ArrayVariable] {
        &self.root_array_variable
    }

    pub fn replace_arrays(&mut self, arrays: Vec<ArrayVariable>) {
        self.root_array_variable = arrays;
    }

    pub fn set_variable_strings(&mut self, strings: Vec<Option<Vec<u8>>>) {
        for (i, s) in strings.into_iter().enumerate().take(VARIABLE_RANGE) {
            self.variable_data[i].str_ = s;
        }
    }

    pub fn get_variable_data(&self, no: i32) -> &VariableData {
        if no >= 0 && (no as usize) < VARIABLE_RANGE {
            &self.variable_data[no as usize]
        } else {
            self.extended_variable_data
                .get(&no)
                .unwrap_or(&EMPTY_VARIABLE)
        }
    }

    pub fn get_variable_data_mut(&mut self, no: i32) -> &mut VariableData {
        if no >= 0 && (no as usize) < VARIABLE_RANGE {
            &mut self.variable_data[no as usize]
        } else {
            self.extended_variable_data.entry(no).or_default()
        }
    }

    pub fn add_int_variable(&mut self, buf: &mut usize, no_zenkaku: bool) {
        let no = self.parse_int(buf);
        let s = self.get_string_from_integer(no, -1, false, !no_zenkaku);
        for ch in s {
            self.push_char(ch);
        }
    }

    pub fn add_str_variable(&mut self, buf: &mut usize) {
        *buf += 1;
        let no = self.parse_int(buf);
        let vd = self.get_variable_data(no).clone();
        if let Some(s) = vd.str_ {
            for ch in s {
                self.push_char(ch);
            }
        }
    }

    pub fn get_int_variable(&self, var_info: Option<&VariableInfo>) -> i32 {
        let vi = var_info.unwrap_or(&self.current_variable);
        if vi.type_ & VAR_INT != 0 {
            self.get_variable_data(vi.var_no).num
        } else if vi.type_ & VAR_ARRAY != 0 {
            self.array_value(vi.var_no, &vi.array, 0).unwrap_or(0)
        } else {
            0
        }
    }

    pub fn read_variable(&mut self, reread: bool) {
        self.end_status = END_NONE;
        self.current_variable.type_ = VAR_NONE;
        if reread {
            self.next_script = self.current_script;
        }
        self.current_script = self.next_script;
        let mut buf = self.current_script;
        skip_space(&self.script_buffer, &mut buf);
        let mut ptr_flag = false;
        let ch = at(&self.script_buffer, buf);
        if ch == b'i' || ch == b's' {
            ptr_flag = true;
            buf += 1;
        }
        let ch = at(&self.script_buffer, buf);
        if ch == b'%' {
            buf += 1;
            self.current_variable.var_no = self.parse_int(&mut buf);
            self.current_variable.type_ = VAR_INT;
        } else if ch == b'?' {
            let mut av = ArrayVariable::default();
            self.current_variable.var_no = self.parse_array(&mut buf, &mut av);
            self.current_variable.type_ = VAR_ARRAY;
            self.current_variable.array = av;
        } else if ch == b'$' {
            buf += 1;
            self.current_variable.var_no = self.parse_int(&mut buf);
            self.current_variable.type_ = VAR_STR;
        }
        if ptr_flag {
            self.current_variable.type_ |= VAR_PTR;
        }
        self.next_script = self.check_comma(buf);
    }

    pub fn set_int(&mut self, var_info: &VariableInfo, val: i32, offset: i32) {
        if var_info.type_ & VAR_INT != 0 {
            self.set_num_variable(var_info.var_no + offset, val);
        } else if var_info.type_ & VAR_ARRAY != 0 {
            let idx = self.array_index(var_info.var_no, &var_info.array, offset);
            if let Some(i) = idx {
                self.set_array_value_by_index(var_info.var_no, i, val);
            }
        }
    }

    pub fn set_num_variable(&mut self, no: i32, val: i32) {
        let vd = self.get_variable_data_mut(no);
        let mut val = val;
        if vd.num_limit_flag {
            val = val.clamp(vd.num_limit_lower, vd.num_limit_upper);
        }
        vd.num = val;
    }

    pub fn set_str_variable(&mut self, no: i32, s: Option<Vec<u8>>) {
        self.get_variable_data_mut(no).str_ = s;
    }

    pub fn push_variable(&mut self) {
        self.pushed_variable = self.current_variable.clone();
    }

    pub fn get_string_from_integer(
        &self,
        no: i32,
        num_column: i32,
        is_zero_inserted: bool,
        use_zenkaku: bool,
    ) -> Vec<u8> {
        let mut no = no;
        let num_minus = if no < 0 {
            no = -no;
            1
        } else {
            0
        };
        let mut num_digit = 1;
        let mut no2 = no;
        while no2 >= 10 {
            no2 /= 10;
            num_digit += 1;
        }
        let mut num_column = num_column;
        if num_column < 0 {
            num_column = num_digit + num_minus;
        }
        let mut num_space = 0;
        if num_digit + num_minus <= num_column {
            num_space = num_column - (num_digit + num_minus);
        } else {
            for _ in 0..(num_digit + num_minus - num_column) {
                no /= 10;
            }
            num_digit -= num_digit + num_minus - num_column;
        }
        if !use_zenkaku {
            if num_minus == 1 {
                no = -no;
            }
            if is_zero_inserted {
                format!("{:0width$}", no, width = num_column as usize).into_bytes()
            } else {
                format!("{:width$}", no, width = num_column as usize).into_bytes()
            }
        } else {
            let mut out = Vec::new();
            let fill = if is_zero_inserted {
                "\u{ff10}"
            } else {
                "\u{3000}"
            };
            for _ in 0..num_space {
                out.extend_from_slice(fill.as_bytes());
            }
            if num_minus == 1 {
                out.extend_from_slice("\u{ff0d}".as_bytes());
            }
            let digits = [
                "\u{ff10}", "\u{ff11}", "\u{ff12}", "\u{ff13}", "\u{ff14}", "\u{ff15}", "\u{ff16}",
                "\u{ff17}", "\u{ff18}", "\u{ff19}",
            ];
            let mut number = vec!["\u{ff10}"; num_digit as usize];
            for i in (0..num_digit as usize).rev() {
                number[i] = digits[(no % 10) as usize];
                no /= 10;
            }
            for d in number {
                out.extend_from_slice(d.as_bytes());
            }
            out
        }
    }
    pub fn set_english_mode(&mut self, val: bool) {
        self.english_mode = val;
    }

    pub fn enable_textgosub(&mut self, val: bool) {
        self.textgosub_flag = val;
    }

    pub fn enable_rgosub(&mut self, val: bool) {
        self.rgosub_flag = val;
        if val && self.total_rgosub_wait_size == 0 {
            self.total_rgosub_wait_size = 4;
        }
    }

    pub fn set_end_status(&mut self, val: u32) {
        self.end_status |= val;
    }

    pub fn get_end_status(&self) -> u32 {
        self.end_status
    }

    /* ---------------------------------------- */
    /* click strings                            */

    pub fn set_clickstr(&mut self, list: &[u8]) {
        self.clickstr_list = Some(list.to_vec());
    }

    pub fn check_clickstr(&self, buf: &[u8]) -> i32 {
        self.check_clickstr_slice(buf, false)
    }

    fn check_clickstr_at(&self, pos: usize) -> i32 {
        let mut tmp = Vec::new();
        let max = (self.script_buffer.len() - pos).min(16);
        for i in 0..max {
            tmp.push(at(&self.script_buffer, pos + i));
        }
        self.check_clickstr_slice(&tmp, false)
    }

    fn check_clickstr_slice(&self, buf: &[u8], recursive: bool) -> i32 {
        if buf.len() >= 2 && buf[0] == b'\\' && buf[1] == b'@' {
            return -2;
        }
        if !buf.is_empty() && (buf[0] == b'@' || buf[0] == b'\\') {
            return -1;
        }
        let list = match &self.clickstr_list {
            Some(l) => l,
            None => return 0,
        };
        let mut only_double = true;
        let mut i = 0;
        while i < list.len() {
            let c = list[i];
            if c == b'`' {
                i += 1;
                only_double = false;
                continue;
            }
            if !only_double {
                if !is_two_byte(c) && !buf.is_empty() && !is_two_byte(buf[0]) && c == buf[0] {
                    if !recursive && self.check_clickstr_slice(&buf[1..], true) != 0 {
                        return 0;
                    }
                    return 1;
                }
            }
            if is_two_byte(c)
                && buf.len() >= 2
                && is_two_byte(buf[0])
                && c == buf[0]
                && list.get(i + 1) == Some(&buf[1])
            {
                if !recursive && self.check_clickstr_slice(&buf[2..], true) != 0 {
                    return 0;
                }
                return 2;
            }
            if is_two_byte(c) {
                i += 1;
            }
            i += 1;
        }
        0
    }

    /* ---------------------------------------- */
    /* aliases                                  */

    pub fn add_num_alias(&mut self, name: &[u8], no: i32) {
        self.num_aliases.insert(name.to_ascii_lowercase(), no);
    }

    pub fn add_str_alias(&mut self, name: &[u8], value: &[u8]) {
        self.str_aliases
            .insert(name.to_ascii_lowercase(), value.to_vec());
    }

    pub fn find_num_alias(&self, name: &[u8]) -> Option<i32> {
        self.num_aliases.get(&name.to_ascii_lowercase()).copied()
    }

    pub fn find_str_alias(&self, name: &[u8]) -> Option<Vec<u8>> {
        self.str_aliases.get(&name.to_ascii_lowercase()).cloned()
    }

    /* ---------------------------------------- */
    /* arrays                                   */

    pub fn declare_dim(&mut self) {
        self.current_script = self.next_script;
        let mut buf = self.current_script;
        let mut av = ArrayVariable::default();
        av.no = self.parse_array(&mut buf, &mut av);
        let mut dim = 1i32;
        for i in 0..av.num_dim {
            av.dim[i] = av.dim[i] + 1;
            dim *= av.dim[i];
        }
        av.data = vec![0; dim.max(0) as usize];
        self.root_array_variable.push(av);
        self.current_array_index = Some(self.root_array_variable.len() - 1);
        self.next_script = buf;
    }

    fn find_array(&self, no: i32) -> Option<usize> {
        self.root_array_variable.iter().position(|a| a.no == no)
    }

    pub fn array_value(&self, no: i32, array: &ArrayVariable, offset: i32) -> Option<i32> {
        let ai = self.find_array(no)?;
        let av = &self.root_array_variable[ai];
        let mut dim = 0i32;
        let mut i = 0;
        while i < av.num_dim {
            if av.dim[i] <= array.dim[i] {
                return None;
            }
            dim = dim * av.dim[i] + array.dim[i];
            i += 1;
        }
        if i == 0 {
            return None;
        }
        if av.dim[i - 1] <= array.dim[i - 1] + offset {
            return None;
        }
        av.data.get((dim + offset) as usize).copied()
    }

    fn array_index(&self, no: i32, array: &ArrayVariable, offset: i32) -> Option<usize> {
        let ai = self.find_array(no)?;
        let av = &self.root_array_variable[ai];
        let mut dim = 0i32;
        for i in 0..av.num_dim {
            if av.dim[i] <= array.dim[i] {
                return None;
            }
            dim = dim * av.dim[i] + array.dim[i];
        }
        let idx = (dim + offset) as usize;
        if idx >= av.data.len() {
            None
        } else {
            Some(idx)
        }
    }

    fn set_array_value_by_index(&mut self, no: i32, idx: usize, val: i32) {
        if let Some(ai) = self.find_array(no) {
            if let Some(p) = self.root_array_variable[ai].data.get_mut(idx) {
                *p = val;
            }
        }
    }

    pub fn parse_array(&mut self, buf: &mut usize, array: &mut ArrayVariable) -> i32 {
        let mut p = *buf;
        skip_space(&self.script_buffer, &mut p);
        p += 1; // '?'
        let no = self.parse_int(&mut p);
        skip_space(&self.script_buffer, &mut p);
        array.num_dim = 0;
        while at(&self.script_buffer, p) == b'[' && array.num_dim < 20 {
            p += 1;
            array.dim[array.num_dim] = self.parse_int_expression(&mut p);
            array.num_dim += 1;
            skip_space(&self.script_buffer, &mut p);
            if at(&self.script_buffer, p) != b']' {
                self.error_and_exit("parseArray: missing ']'.", "Script Error");
            }
            p += 1;
        }
        *buf = p;
        no
    }

    /* ---------------------------------------- */
    /* expression parser                        */

    pub fn parse_str(&mut self, buf: &mut usize) {
        let mut p = *buf;
        skip_space(&self.script_buffer, &mut p);
        let ch = at(&self.script_buffer, p);
        if ch == b'(' {
            p += 1;
            self.parse_str(&mut p);
            let saved = self.str_string_buffer.clone();
            skip_space(&self.script_buffer, &mut p);
            if at(&self.script_buffer, p) != b')' {
                self.error_and_exit("parseStr: missing ')'.", "Script Error");
            }
            p += 1;
            if self.log_info[FILE_LOG].names.iter().any(|n| n == &saved) {
                self.parse_str(&mut p);
                let tmp = self.str_string_buffer.clone();
                self.parse_str(&mut p);
                self.str_string_buffer = tmp;
            } else {
                self.parse_str(&mut p);
                self.parse_str(&mut p);
            }
            self.current_variable.type_ |= VAR_CONST;
        } else if ch == b'$' {
            p += 1;
            let no = self.parse_int(&mut p);
            let vd = self.get_variable_data(no).clone();
            self.str_string_buffer = vd.str_.unwrap_or_default();
            self.current_variable.type_ = VAR_STR;
            self.current_variable.var_no = no;
        } else if ch == b'"' {
            p += 1;
            let mut out = Vec::new();
            while at(&self.script_buffer, p) != b'"' && at(&self.script_buffer, p) != b'\n' {
                out.push(at(&self.script_buffer, p));
                p += 1;
            }
            self.str_string_buffer = out;
            if at(&self.script_buffer, p) == b'"' {
                p += 1;
            }
            self.current_variable.type_ |= VAR_CONST;
        } else if ch == b'`' {
            p += 1;
            let mut out = vec![b'`'];
            while at(&self.script_buffer, p) != b'`' && at(&self.script_buffer, p) != b'\n' {
                out.push(at(&self.script_buffer, p));
                p += 1;
            }
            self.str_string_buffer = out;
            if at(&self.script_buffer, p) == b'`' {
                p += 1;
            }
            self.current_variable.type_ |= VAR_CONST;
            self.end_status |= END_1BYTE_CHAR;
        } else if ch == b'#' {
            let mut out = Vec::new();
            for _ in 0..7 {
                out.push(at(&self.script_buffer, p));
                p += 1;
            }
            self.str_string_buffer = out;
            self.current_variable.type_ = VAR_NONE;
        } else if ch == b'*' {
            let mut out = Vec::new();
            out.push(at(&self.script_buffer, p));
            p += 1;
            skip_space(&self.script_buffer, &mut p);
            let mut c = at(&self.script_buffer, p);
            while c.is_ascii_alphanumeric() || c == b'_' {
                if c.is_ascii_uppercase() {
                    c = c.to_ascii_lowercase();
                }
                out.push(c);
                p += 1;
                c = at(&self.script_buffer, p);
            }
            self.str_string_buffer = out;
            self.current_variable.type_ |= VAR_CONST;
        } else {
            // string alias
            let mut out = Vec::new();
            let mut first = true;
            loop {
                if out.len() == 511 {
                    break;
                }
                let c = at(&self.script_buffer, p);
                if c.is_ascii_alphabetic() || c == b'_' || c.is_ascii_digit() {
                    if c.is_ascii_digit() && first {
                        self.error_and_exit(
                            "parseStr: string alias cannot start with a digit.",
                            "Script Error",
                        );
                    }
                    first = false;
                    out.push(c.to_ascii_lowercase());
                    p += 1;
                } else {
                    break;
                }
            }
            if out.is_empty() {
                self.str_string_buffer.clear();
                self.current_variable.type_ = VAR_NONE;
                *buf = p;
                return;
            }
            match self.find_str_alias(&out) {
                Some(v) => self.str_string_buffer = v,
                None => {
                    self.error_and_exit(
                        &format!("Undefined string alias '{}'", bytes_to_string(&out)),
                        "Script Error",
                    );
                    self.str_string_buffer.clear();
                }
            }
            self.current_variable.type_ |= VAR_CONST;
        }
        *buf = p;
    }

    pub fn parse_int(&mut self, buf: &mut usize) -> i32 {
        let mut p = *buf;
        skip_space(&self.script_buffer, &mut p);
        let ch = at(&self.script_buffer, p);
        if ch == b'%' {
            p += 1;
            self.current_variable.var_no = self.parse_int(&mut p);
            self.current_variable.type_ = VAR_INT;
            *buf = p;
            return self.get_variable_data(self.current_variable.var_no).num;
        } else if ch == b'?' {
            let mut av = ArrayVariable::default();
            self.current_variable.var_no = self.parse_array(&mut p, &mut av);
            self.current_variable.type_ = VAR_ARRAY;
            self.current_variable.array = av.clone();
            *buf = p;
            return self
                .array_value(self.current_variable.var_no, &av, 0)
                .unwrap_or(0);
        }
        let start = p;
        let mut alias = Vec::new();
        let mut alias_no = 0i32;
        let mut direct_num = false;
        let mut num_alias = false;
        loop {
            let c = at(&self.script_buffer, p);
            if c.is_ascii_alphabetic() || c == b'_' {
                if direct_num {
                    break;
                }
                num_alias = true;
                alias.push(c.to_ascii_lowercase());
                p += 1;
            } else if c.is_ascii_digit() {
                if !num_alias {
                    direct_num = true;
                }
                if direct_num {
                    alias_no = alias_no
                        .saturating_mul(10)
                        .saturating_add((c - b'0') as i32);
                } else {
                    alias.push(c);
                }
                p += 1;
            } else {
                break;
            }
        }
        if p == start {
            self.current_variable.type_ = VAR_NONE;
            *buf = p;
            return 0;
        }
        if num_alias {
            match self.find_num_alias(&alias) {
                Some(v) => alias_no = v,
                None => {
                    self.current_variable.type_ = VAR_NONE;
                    *buf = start;
                    return 0;
                }
            }
        }
        self.current_variable.type_ = VAR_INT | VAR_CONST;
        *buf = p;
        alias_no
    }

    pub fn parse_int_expression(&mut self, buf: &mut usize) -> i32 {
        let mut p = *buf;
        skip_space(&self.script_buffer, &mut p);
        let mut num = [0i32; 3];
        let mut op = [OP_INVALID; 2];
        self.read_next_op(&mut p, None, &mut num[0]);
        self.read_next_op(&mut p, Some(&mut op[0]), &mut num[1]);
        if op[0] == OP_INVALID {
            *buf = p;
            return num[0];
        }
        loop {
            self.read_next_op(&mut p, Some(&mut op[1]), &mut num[2]);
            if op[1] == OP_INVALID {
                break;
            }
            if (op[0] & 0x04) == 0 && (op[1] & 0x04) != 0 {
                num[1] = self.calc_arithmetic(num[1], op[1], num[2]);
            } else {
                num[0] = self.calc_arithmetic(num[0], op[0], num[1]);
                op[0] = op[1];
                num[1] = num[2];
            }
        }
        *buf = p;
        self.calc_arithmetic(num[0], op[0], num[1])
    }

    fn read_next_op(&mut self, buf: &mut usize, mut op_out: Option<&mut i32>, num: &mut i32) {
        let mut p = *buf;
        let mut minus_flag = false;
        skip_space(&self.script_buffer, &mut p);
        let start = p;
        if let Some(op) = op_out.as_deref_mut() {
            let c = at(&self.script_buffer, p);
            let v = if c == b'+' {
                1
            } else if c == b'-' {
                1
            } else if c == b'*' {
                1
            } else if c == b'/' {
                1
            } else if c == b'm'
                && at(&self.script_buffer, p + 1) == b'o'
                && at(&self.script_buffer, p + 2) == b'd'
                && matches!(
                    at(&self.script_buffer, p + 3),
                    b' ' | b'\t' | b'$' | b'%' | b'?' | b'0'..=b'9'
                )
            {
                3
            } else {
                0
            };
            if v == 0 {
                *op = OP_INVALID;
                *buf = p;
                return;
            }
            let code = match c {
                b'+' => OP_PLUS,
                b'-' => OP_MINUS,
                b'*' => OP_MULT,
                b'/' => OP_DIV,
                _ => OP_MOD,
            };
            *op = code;
            p += v;
            skip_space(&self.script_buffer, &mut p);
        } else if at(&self.script_buffer, p) == b'-' {
            minus_flag = true;
            p += 1;
            skip_space(&self.script_buffer, &mut p);
        }
        if at(&self.script_buffer, p) == b'(' {
            p += 1;
            *num = self.parse_int_expression(&mut p);
            if minus_flag {
                *num = -*num;
            }
            skip_space(&self.script_buffer, &mut p);
            if at(&self.script_buffer, p) != b')' {
                self.error_and_exit("Missing ')' in expression", "Script Error");
            }
            p += 1;
        } else {
            *num = self.parse_int(&mut p);
            if minus_flag {
                *num = -*num;
            }
            if self.current_variable.type_ == VAR_NONE {
                if let Some(op) = op_out.as_deref_mut() {
                    *op = OP_INVALID;
                }
                p = start;
            }
        }
        *buf = p;
    }

    fn calc_arithmetic(&mut self, num1: i32, op: i32, num2: i32) -> i32 {
        let ret = match op {
            OP_PLUS => num1.wrapping_add(num2),
            OP_MINUS => num1.wrapping_sub(num2),
            OP_MULT => num1.wrapping_mul(num2),
            OP_DIV => {
                if num2 == 0 {
                    0
                } else {
                    num1 / num2
                }
            }
            OP_MOD => {
                if num2 == 0 {
                    0
                } else {
                    num1 % num2
                }
            }
            _ => 0,
        };
        self.current_variable.type_ = VAR_INT | VAR_CONST;
        ret
    }

    pub fn check_comma(&mut self, mut buf: usize) -> usize {
        skip_space(&self.script_buffer, &mut buf);
        if at(&self.script_buffer, buf) == b',' {
            self.end_status |= END_COMMA;
            buf += 1;
            skip_space(&self.script_buffer, &mut buf);
        }
        buf
    }

    /* ---------------------------------------- */
    /* script loading and labels                */

    pub fn read_script(&mut self, path: &DirPaths) -> Result<(), String> {
        self.archive_path = path.clone();
        let names = [
            "0.txt",
            "00.txt",
            "nscr_sec.dat",
            "nscript.___",
            "nscript.dat",
        ];
        let mut found: Option<(PathBuf, String, u8)> = None;
        'outer: for n in 0..path.num_paths() {
            let root = path.get_path(n).unwrap_or("");
            for name in names {
                let p = Path::new(root).join(name);
                if p.is_file() {
                    let mode = match name {
                        "nscr_sec.dat" => 2,
                        "nscript.___" => 3,
                        "nscript.dat" => 1,
                        _ => 0,
                    };
                    found = Some((p, root.to_string(), mode));
                    break 'outer;
                }
            }
        }
        let (first_path, root, encrypt_mode) =
            found.ok_or_else(|| "No game script found.".to_string())?;
        eprintln!("Script found: {}", first_path.display());
        self.script_path = root;

        let mut script = Vec::new();
        if encrypt_mode == 0 {
            // 0.txt + 0nn.txt/00nn.txt sequence
            for i in 0..100 {
                let mut name = format!("{i}.txt");
                let mut p = Path::new(&self.script_path).join(&name);
                if !p.is_file() {
                    name = format!("{i:02}.txt");
                    p = Path::new(&self.script_path).join(&name);
                }
                if p.is_file() {
                    if let Ok(data) = fs::read(&p) {
                        self.read_script_sub(&data, &mut script, 0);
                    }
                }
            }
        } else if encrypt_mode == 3 && !self.key_table_flag {
            return Err(
                "readScript: the EXE file must be specified with --key-exe option.".to_string(),
            );
        } else if let Ok(data) = fs::read(&first_path) {
            self.read_script_sub(&data, &mut script, encrypt_mode);
        }
        if script.is_empty() {
            return Err("No game script found.".to_string());
        }
        script.push(b'\n');
        self.script_buffer = script;
        self.script_buffer_length = self.script_buffer.len();
        self.game_hash = self.script_buffer_length as i32;

        // game.id override
        if self.game_identifier.is_none() {
            let p = Path::new(&self.script_path).join("game.id");
            if let Ok(data) = fs::read(&p) {
                let line = data
                    .iter()
                    .position(|&c| c == b'\r' || c == b'\n')
                    .map(|i| &data[..i])
                    .unwrap_or(&data[..]);
                self.game_identifier = Some(line.to_vec());
            }
        }

        self.parse_script_header();
        self.label_script();
        Ok(())
    }

    fn read_script_sub(&self, data: &[u8], out: &mut Vec<u8>, encrypt_mode: u8) {
        let magic = [0x79u8, 0x57, 0x0d, 0x80, 0x04];
        let mut magic_counter = 0usize;
        let mut newline_flag = true;
        let mut cr_flag = false;
        for &raw in data {
            let ch = match encrypt_mode {
                1 => raw ^ 0x84,
                2 => {
                    let c = (raw ^ magic[magic_counter]) & 0xff;
                    magic_counter = (magic_counter + 1) % 5;
                    c
                }
                3 => self.key_table[raw as usize] ^ 0x84,
                _ => raw,
            };
            if cr_flag && ch != b'\n' {
                out.push(b'\n');
                newline_flag = true;
                cr_flag = false;
            }
            if ch == b'*' && newline_flag {
                // Label counting is done again by `label_script`.
            }
            if ch == b'\r' {
                cr_flag = true;
                continue;
            }
            if ch == b'\n' {
                out.push(b'\n');
                newline_flag = true;
                cr_flag = false;
            } else {
                out.push(ch);
                if ch != b' ' && ch != b'\t' {
                    newline_flag = false;
                }
            }
        }
        if cr_flag {
            out.push(b'\n');
        }
    }

    fn parse_script_header(&mut self) {
        let mut screen_size = self.screen_size;
        let mut global_border = self.global_variable_border;
        let mut pos = 0usize;
        loop {
            let sb = &self.script_buffer;
            if at(sb, pos) != b';' || at(sb, pos + 1) == 0 {
                break;
            }
            let mut p = pos + 1;
            if sb.get(p..p + 4) == Some(b"mode") {
                p += 4;
                if sb.get(p..p + 3) == Some(b"800") {
                    screen_size = SCREEN_SIZE_800X600;
                } else if sb.get(p..p + 3) == Some(b"400") {
                    screen_size = SCREEN_SIZE_400X300;
                } else if sb.get(p..p + 3) == Some(b"320") {
                    screen_size = SCREEN_SIZE_320X240;
                } else {
                    screen_size = SCREEN_SIZE_640X480;
                }
                p += 3;
            } else if sb.get(p..p + 5) == Some(b"value") {
                p += 5;
                skip_space(sb, &mut p);
                global_border = 0;
                while at(sb, p).is_ascii_digit() {
                    global_border = global_border * 10 + (at(sb, p) - b'0') as i32;
                    p += 1;
                }
            } else {
                break;
            }
            if at(sb, p) != b',' {
                while p < sb.len() && sb[p] != b'\n' {
                    p += 1;
                }
                pos = p;
                break;
            }
            pos = p + 1;
        }
        self.screen_size = screen_size;
        self.global_variable_border = global_border;

        let sb = &self.script_buffer;
        let mut p = pos;
        if at(sb, p) == b';' && self.game_identifier.is_none() {
            p += 1;
            while at(sb, p) == b' ' || at(sb, p) == b'\t' {
                p += 1;
            }
            if sb.get(p..p + 7) == Some(b"gameid ") {
                p += 7;
                let mut end = p;
                while end < sb.len() && sb[end] != b'\n' {
                    end += 1;
                }
                self.game_identifier = Some(sb[p..end].to_vec());
            }
        }
    }

    pub fn label_script(&mut self) {
        self.labels.clear();
        let mut label_counter: i32 = -1;
        let mut current_line = 0i32;
        let mut buf = 0usize;
        while buf < self.script_buffer.len() {
            skip_space(&self.script_buffer, &mut buf);
            if at(&self.script_buffer, buf) == b'*' {
                self.set_current(buf);
                let name = self.read_label();
                let mut name = name;
                if !name.is_empty() && name[0] == b'*' {
                    name.remove(0);
                }
                label_counter += 1;
                self.labels.push(LabelInfo {
                    name,
                    label_header: buf,
                    start_address: 0,
                    start_line: current_line,
                    num_of_lines: 1,
                    is_end: false,
                });
                buf = self.next_script;
                if at(&self.script_buffer, buf) == b'\n' {
                    buf += 1;
                    skip_space(&self.script_buffer, &mut buf);
                    current_line += 1;
                }
                if let Some(l) = self.labels.last_mut() {
                    l.start_address = buf;
                }
            } else {
                if label_counter >= 0 {
                    if let Some(l) = self.labels.last_mut() {
                        l.num_of_lines += 1;
                    }
                }
                while buf < self.script_buffer.len() && self.script_buffer[buf] != b'\n' {
                    buf += 1;
                }
                buf += 1;
                current_line += 1;
            }
        }
        self.labels.push(LabelInfo {
            name: Vec::new(),
            label_header: self.script_buffer.len(),
            start_address: self.script_buffer.len(),
            start_line: current_line,
            num_of_lines: 0,
            is_end: true,
        });
        self.label_dirty = false;
    }

    pub fn lookup_label(&mut self, label: &[u8]) -> LabelInfo {
        let i = self.find_label(label);
        if i < self.labels.len() {
            let name = self.labels[i].name.clone();
            self.find_and_add_log(LABEL_LOG, &name, true);
            self.labels[i].clone()
        } else {
            LabelInfo::default()
        }
    }

    pub fn lookup_label_next(&mut self, label: &[u8]) -> LabelInfo {
        let i = self.find_label(label);
        if i + 1 < self.labels.len() {
            let name = self.labels[i + 1].name.clone();
            self.find_and_add_log(LABEL_LOG, &name, true);
            self.labels[i + 1].clone()
        } else {
            self.labels.last().cloned().unwrap_or_default()
        }
    }

    pub fn find_label(&mut self, label: &[u8]) -> usize {
        let mut capital = label.to_ascii_lowercase();
        if capital.first() == Some(&b'*') {
            capital.remove(0);
        }
        for (i, l) in self.labels.iter().enumerate() {
            if eq_i(&l.name, &capital) {
                return i;
            }
        }
        self.error_and_exit(
            &format!("Label \"*{}\" not found.", bytes_to_string(&capital)),
            "Label Error",
        );
        self.labels.len().saturating_sub(1)
    }

    pub fn find_and_add_log(&mut self, which: usize, name: &[u8], add: bool) -> bool {
        let capital: Vec<u8> = name
            .iter()
            .map(|c| {
                if c.is_ascii_lowercase() {
                    c.to_ascii_uppercase()
                } else if *c == b'/' {
                    b'\\'
                } else {
                    *c
                }
            })
            .collect();
        let exists = self.log_info[which].names.iter().any(|n| n == &capital);
        if add && !exists {
            self.log_info[which].names.push(capital);
            true
        } else {
            exists
        }
    }

    pub fn reset_log(&mut self, which: usize) {
        self.log_info[which].names.clear();
    }

    /* ---------------------------------------- */
    /* file helpers                             */

    pub fn resolve_archive_file(&self, name: &[u8]) -> Option<PathBuf> {
        let name = bytes_to_string(name);
        for i in 0..self.archive_path.num_paths() {
            if let Some(root) = self.archive_path.get_path(i) {
                let p = Path::new(root).join(&name);
                if p.is_file() {
                    return Some(p);
                }
                // case-insensitive fallback
                if let Some(parent) = p.parent() {
                    if let Ok(rd) = fs::read_dir(parent) {
                        for entry in rd.flatten() {
                            if entry
                                .file_name()
                                .to_string_lossy()
                                .eq_ignore_ascii_case(&name)
                            {
                                return Some(entry.path());
                            }
                        }
                    }
                }
            }
        }
        None
    }

    pub fn read_file(&self, name: &str, save: bool, usesavedir: bool) -> Option<Vec<u8>> {
        let path = if usesavedir && self.savedir.is_some() {
            PathBuf::from(bytes_to_string(self.savedir.as_ref()?)).join(name)
        } else if save {
            PathBuf::from(bytes_to_string(self.save_path.as_ref()?)).join(name)
        } else {
            self.resolve_archive_file(name.as_bytes())?
        };
        fs::read(path).ok()
    }

    pub fn write_file(&self, name: &str, data: &[u8], save: bool, usesavedir: bool) -> bool {
        let base = if usesavedir && self.savedir.is_some() {
            self.savedir.as_ref().map(|p| bytes_to_string(p))
        } else if save {
            self.save_path.as_ref().map(|p| bytes_to_string(p))
        } else {
            Some(self.script_path.clone())
        };
        let base = match base {
            Some(b) => b,
            None => return false,
        };
        let path = Path::new(&base).join(name);
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        match fs::File::create(&path) {
            Ok(mut f) => f.write_all(data).is_ok(),
            Err(_) => false,
        }
    }

    /* ---------------------------------------- */
    /* errors                                   */

    pub fn error_and_exit(&mut self, msg: &str, title: &str) {
        if self.fatal_error.is_none() {
            self.fatal_error = Some(msg.to_string());
        }
        eprintln!(" ***[Fatal] {}: {} ***", title, msg);
    }

    pub fn process_error(&mut self, msg: &str, title: &str, warning: bool) {
        if warning && !self.strict_warnings {
            eprintln!(" ***[Warning] {}: {} ***", title, msg);
            return;
        }
        self.error_and_exit(msg, title);
    }
}

static EMPTY_VARIABLE: VariableData = VariableData {
    num: 0,
    num_limit_flag: false,
    num_limit_upper: 0,
    num_limit_lower: 0,
    str_: None,
};

/// Splits a byte string on a delimiter, returning slices.
pub fn split_bytes<'a>(data: &'a [u8], sep: u8) -> impl Iterator<Item = &'a [u8]> {
    data.split(move |&c| c == sep)
}

/// Parses `#RRGGBB` into a colour triple.
pub fn parse_color(buf: &[u8]) -> Option<Color> {
    let mut b = buf;
    if b.first() == Some(&b'#') {
        b = &b[1..];
    }
    if b.len() < 6 {
        return None;
    }
    let v = |i: usize| -> Option<u8> {
        let hi = (b[i] as char).to_digit(16)?;
        let lo = (b[i + 1] as char).to_digit(16)?;
        Some((hi * 16 + lo) as u8)
    };
    Some([v(0)?, v(2)?, v(4)?])
}

#[cfg(test)]
mod parser_tests {
    use super::*;

    fn handler(script: &[u8]) -> ScriptHandler {
        let mut h = ScriptHandler::new();
        h.script_buffer = script.to_vec();
        h.script_buffer_length = script.len();
        h.label_script();
        h
    }

    #[test]
    fn tokenizes_command_variable_and_text() {
        let script = b"*start\nmov %0,5\n>Hello\n";
        let mut h = handler(script);
        let start = h.labels[0].start_address;
        h.set_current(start);
        h.read_token();
        assert!(h.is_name("mov"));
        h.set_current(h.get_next());
        h.read_variable(false);
        assert_eq!(h.current_variable.type_ & VAR_INT, VAR_INT);
        assert_eq!(h.read_int(), 5);
        h.set_english_mode(true);
        h.read_token();
        h.read_token();
        assert!(h.is_text());
        assert_eq!(h.get_string_buffer(), b"Hello");
    }

    #[test]
    fn parses_arithmetic_expressions() {
        let mut h = handler(b"*start\n");
        h.script_buffer = b"%0 + 2 * 3".to_vec();
        h.script_buffer_length = h.script_buffer.len();
        let mut p = 0usize;
        assert_eq!(h.parse_int_expression(&mut p), 6);
    }

    #[test]
    fn labels_are_case_insensitive() {
        let mut h = handler(b"*Start\nend\n");
        let info = h.lookup_label(b"start");
        assert!(!info.is_end);
        assert_eq!(&info.name, b"start");
    }

    #[test]
    fn formats_fullwidth_integers() {
        let h = ScriptHandler::new();
        assert_eq!(
            h.get_string_from_integer(123, 3, false, true),
            "\u{ff11}\u{ff12}\u{ff13}".as_bytes()
        );
    }
}
