//! Engine core: startup, label execution, rendering, text and events.
//!
//! This is the Rust counterpart of `ONScripterLabel.cpp` and
//! `ONScripterLabel_event.cpp`; command implementations live in sibling
//! modules.

pub mod commands;
pub mod commands_visual;
pub mod effects;
pub mod text;

use crate::animation_info::{AnimationInfo, TRANS_TOPLEFT};
use crate::dir_paths::DirPaths;
use crate::dirty_rect::DirtyRect;
use crate::font_info::{Fontinfo, YOKO_MODE};
use crate::input::{Event, KEYPRESS_NULL};
use crate::math::{argb, color3_to_rgb, Color, Rect};
use crate::platform::audio::AudioSystem;
use crate::platform::window::Window;
use crate::readers::{BaseReader, DirectReader, NsaReader};
use crate::script_handler::{bytes_to_string, LabelInfo, ScriptHandler};
use crate::surface::Surface;
use std::path::Path;
use std::time::{Duration, Instant};

/* return codes of parseLine (mirrors ScriptParser.h) */
pub const RET_NOMATCH: u32 = 0;
pub const RET_SKIP_LINE: u32 = 1;
pub const RET_CONTINUE: u32 = 2;
pub const RET_NO_READ: u32 = 4;
pub const RET_EOL: u32 = 8;
pub const RET_EOT: u32 = 16;

pub const NORMAL_MODE: i32 = 0;
pub const DEFINE_MODE: i32 = 1;

pub const CLICK_NONE: i32 = 0;
pub const CLICK_WAIT: i32 = 1;
pub const CLICK_NEWPAGE: i32 = 2;
pub const CLICK_WAITEOL: i32 = 4;

pub const DISPLAY_MODE_NORMAL: i32 = 0;
pub const DISPLAY_MODE_TEXT: i32 = 1;
pub const DISPLAY_MODE_UPDATED: i32 = 2;

pub const REFRESH_NONE_MODE: i32 = 0;
pub const REFRESH_NORMAL_MODE: i32 = 1;
pub const REFRESH_SAYA_MODE: i32 = 2;
pub const REFRESH_WINDOW_MODE: i32 = 4;
pub const REFRESH_TEXT_MODE: i32 = 8;
pub const REFRESH_CURSOR_MODE: i32 = 16;

pub const SKIP_NONE: i32 = 0;
pub const SKIP_NORMAL: i32 = 1;
pub const SKIP_TO_EOP: i32 = 2;
pub const SKIP_TO_WAIT: i32 = 4;
pub const SKIP_TO_EOL: i32 = 8;

pub const WAIT_RCLICK_MODE: i32 = 1;
pub const WAIT_BUTTON_MODE: i32 = 2;
pub const WAIT_INPUT_MODE: i32 = 4;
pub const WAIT_TEXTOUT_MODE: i32 = 8;
pub const WAIT_SLEEP_MODE: i32 = 16;
pub const WAIT_TIMER_MODE: i32 = 32;
pub const WAIT_TEXTBTN_MODE: i32 = 64;
pub const WAIT_VOICE_MODE: i32 = 128;
pub const WAIT_TEXT_MODE: i32 = 256;

pub const EFFECTSPEED_NORMAL: i32 = 0;
pub const EFFECTSPEED_QUICKER: i32 = 1;
pub const EFFECTSPEED_INSTANT: i32 = 2;

pub const PNG_MASK_AUTODETECT: i32 = 0;
pub const PNG_MASK_USE_ALPHA: i32 = 1;
pub const PNG_MASK_USE_NSCRIPTER: i32 = 2;

pub const MAX_SPRITE_NUM: usize = 1000;
pub const MAX_SPRITE2_NUM: usize = 256;
pub const MAX_PARAM_NUM: usize = 100;
pub const DEFAULT_FONT_SIZE: i32 = 26;
pub const DEFAULT_VOLUME: i32 = 100;
pub const ONS_MIX_CHANNELS: usize = 50;
pub const MIX_WAVE_CHANNEL_INDEX: usize = crate::platform::audio::MIX_WAVE_CHANNEL;
pub const MIX_BGM_CHANNEL_INDEX: usize = crate::platform::audio::MIX_BGM_CHANNEL;
pub const MIX_LOOPBGM_CHANNEL0_INDEX: usize = crate::platform::audio::MIX_LOOPBGM_CHANNEL0;
pub const MIX_LOOPBGM_CHANNEL1_INDEX: usize = crate::platform::audio::MIX_LOOPBGM_CHANNEL1;

pub const BUTTON_NORMAL: i32 = 0;
pub const BUTTON_SPRITE: i32 = 1;
pub const BUTTON_EX_SPRITE: i32 = 2;
pub const BUTTON_LOOKBACK: i32 = 3;
pub const BUTTON_TMP_SPRITE: i32 = 4;
pub const BUTTON_TEXT: i32 = 5;

pub const SYSTEM_NULL: i32 = 0;
pub const SYSTEM_SKIP: i32 = 1;
pub const SYSTEM_RESET: i32 = 2;
pub const SYSTEM_SAVE: i32 = 3;
pub const SYSTEM_LOAD: i32 = 4;
pub const SYSTEM_LOOKBACK: i32 = 5;
pub const SYSTEM_WINDOWERASE: i32 = 6;
pub const SYSTEM_MENU: i32 = 7;
pub const SYSTEM_YESNO: i32 = 8;
pub const SYSTEM_AUTOMODE: i32 = 9;
pub const SYSTEM_END: i32 = 10;

pub const MESSAGE_SAVE_EXIST: usize = 0;
pub const MESSAGE_SAVE_EMPTY: usize = 1;
pub const MESSAGE_SAVE_CONFIRM: usize = 2;
pub const MESSAGE_LOAD_CONFIRM: usize = 3;
pub const MESSAGE_RESET_CONFIRM: usize = 4;
pub const MESSAGE_END_CONFIRM: usize = 5;
pub const MESSAGE_YES: usize = 6;
pub const MESSAGE_NO: usize = 7;

/// Command-line / configuration options.
#[derive(Clone, Debug, Default)]
pub struct Config {
    pub archive_path: Option<String>,
    pub save_path: Option<String>,
    pub font: Option<String>,
    pub registry: Option<String>,
    pub dll: Option<String>,
    pub fullscreen: bool,
    pub window: bool,
    pub scaled: bool,
    pub preferred_width: i32,
    pub game_id: Option<String>,
    pub nsa_offset: i32,
    pub cdaudio: bool,
    pub cdnumber: i32,
    pub edit: bool,
    pub strict: bool,
    pub debug: i32,
    pub english: bool,
    pub japanese: bool,
    pub english_menu: bool,
    pub japanese_menu: bool,
    pub mask_type: i32,
    pub file_version: Option<i32>,
    pub key_exe: Option<String>,
    pub force_button_shortcut: bool,
    pub wheeldown_advance: bool,
    pub disable_rescale: bool,
    pub allow_color_type_only: bool,
    pub tag_page_origin_to_1: bool,
    pub answer_dialog_with_yes_ok: bool,
    pub ignore_textgosub_newline: bool,
    pub skip_past_newline: bool,
}

#[derive(Clone, Debug, Default)]
pub struct ButtonState {
    pub x: i32,
    pub y: i32,
    pub button: i32,
    pub down_flag: bool,
    pub valid_flag: bool,
}

impl ButtonState {
    pub fn reset(&mut self) {
        self.button = 0;
        self.valid_flag = false;
    }
    pub fn set(&mut self, val: i32) {
        self.button = val;
        self.valid_flag = true;
    }
}

#[derive(Clone, Debug)]
pub struct ButtonLink {
    pub button_type: i32,
    pub no: i32,
    pub sprite_no: i32,
    pub exbtn_ctl: Option<Vec<u8>>,
    pub show_flag: i32,
    pub select_rect: Rect,
    pub image_rect: Rect,
    pub anim: [Option<AnimationInfo>; 2],
    pub group: i32,
}

impl ButtonLink {
    pub fn new() -> ButtonLink {
        ButtonLink {
            button_type: BUTTON_NORMAL,
            no: 0,
            sprite_no: -1,
            exbtn_ctl: None,
            show_flag: 0,
            select_rect: Rect::ZERO,
            image_rect: Rect::ZERO,
            anim: [None, None],
            group: 0,
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct TextButtonInfo {
    pub text: Option<Vec<u8>>,
    pub prtext: Option<Vec<u8>>,
    pub button: Option<usize>,
    pub xy: [i32; 2],
    pub no: i32,
}

#[derive(Clone, Debug, Default)]
pub struct SelectLink {
    pub text: Option<Vec<u8>>,
    pub label: Option<Vec<u8>>,
    pub no: i32,
}

#[derive(Clone, Debug, Default)]
pub struct RMenuLink {
    pub label: Option<Vec<u8>>,
    pub system_call_no: i32,
}

#[derive(Clone, Debug, Default)]
pub struct EffectLink {
    pub no: i32,
    pub effect: i32,
    pub duration: i32,
    pub anim: AnimationInfo,
}

#[derive(Clone, Debug, Default)]
pub struct Page {
    pub text: Vec<u8>,
    pub tag: Option<Vec<u8>>,
}

#[derive(Clone, Debug)]
pub struct NestInfo {
    pub next_script: usize,
    pub nest_mode: i32,
    pub var_no: i32,
    pub to: i32,
    pub step: i32,
    pub textgosub_flag: bool,
    pub rgosub_click_state: i32,
    pub rgosub_1byte_mode: bool,
}

impl Default for NestInfo {
    fn default() -> Self {
        NestInfo {
            next_script: 0,
            nest_mode: 0,
            var_no: 0,
            to: 0,
            step: 0,
            textgosub_flag: false,
            rgosub_click_state: 0,
            rgosub_1byte_mode: false,
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct SaveFileInfo {
    pub valid: bool,
    pub month: i32,
    pub day: i32,
    pub hour: i32,
    pub minute: i32,
    pub no_str: String,
    pub month_str: String,
    pub day_str: String,
    pub hour_str: String,
    pub minute_str: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FontKind {
    Sentence,
    Menu,
    Ruby,
}

pub struct GfxState {
    pub bg: AnimationInfo,
    pub tachi: [AnimationInfo; 3],
    pub sprites: Vec<AnimationInfo>,
    pub sprites2: Vec<AnimationInfo>,
    pub text_info: AnimationInfo,
    pub shelter_text_info: AnimationInfo,
    pub text_window: AnimationInfo,
    pub btndef: AnimationInfo,
    pub cursor: [AnimationInfo; 2],
    pub lookback: [AnimationInfo; 4],
    pub bars: Vec<Option<AnimationInfo>>,
    pub prnums: Vec<Option<AnimationInfo>>,
    pub buttons: Vec<ButtonLink>,
    pub text_buttons: Vec<TextButtonInfo>,
    pub select_links: Vec<SelectLink>,
    pub rmenu_links: Vec<RMenuLink>,
    pub effects: Vec<EffectLink>,
    pub window_effect: EffectLink,
    pub system_menu_title: Option<AnimationInfo>,
    pub all_sprite_hide: bool,
    pub all_sprite2_hide: bool,
    pub human_order: [i32; 3],
    pub current_button: Option<usize>,
    pub current_over_button: i32,
    pub is_exbtn_enabled: bool,
    pub txtbtn_show: bool,
    pub txtbtn_visible: bool,
    pub in_txtbtn: bool,
}

impl GfxState {
    fn new(screen_w: i32, screen_h: i32) -> GfxState {
        let mut sprites = Vec::with_capacity(MAX_SPRITE_NUM);
        for _ in 0..MAX_SPRITE_NUM {
            sprites.push(AnimationInfo::new());
        }
        let mut sprites2 = Vec::with_capacity(MAX_SPRITE2_NUM);
        for _ in 0..MAX_SPRITE2_NUM {
            let mut a = AnimationInfo::new();
            a.affine_flag = true;
            sprites2.push(a);
        }
        let mut effects = Vec::new();
        effects.push(EffectLink {
            no: 0,
            effect: 0,
            duration: 0,
            anim: AnimationInfo::new(),
        });
        let mut text_info = AnimationInfo::new();
        text_info.num_of_cells = 1;
        text_info.alloc_image(screen_w, screen_h);
        text_info.fill(0, 0, 0, 0);
        let mut text_window = AnimationInfo::new();
        text_window.trans_mode = TRANS_TOPLEFT;
        GfxState {
            bg: AnimationInfo::new(),
            tachi: [
                AnimationInfo::new(),
                AnimationInfo::new(),
                AnimationInfo::new(),
            ],
            sprites,
            sprites2,
            text_info,
            shelter_text_info: AnimationInfo::new(),
            text_window,
            btndef: AnimationInfo::new(),
            cursor: [AnimationInfo::new(), AnimationInfo::new()],
            lookback: [
                AnimationInfo::new(),
                AnimationInfo::new(),
                AnimationInfo::new(),
                AnimationInfo::new(),
            ],
            bars: (0..MAX_PARAM_NUM).map(|_| None).collect(),
            prnums: (0..MAX_PARAM_NUM).map(|_| None).collect(),
            buttons: Vec::new(),
            text_buttons: Vec::new(),
            select_links: Vec::new(),
            rmenu_links: Vec::new(),
            effects,
            window_effect: EffectLink {
                no: 0,
                effect: 1,
                duration: 0,
                anim: AnimationInfo::new(),
            },
            system_menu_title: None,
            all_sprite_hide: false,
            all_sprite2_hide: false,
            human_order: [1, 0, 2],
            current_button: None,
            current_over_button: -1,
            is_exbtn_enabled: false,
            txtbtn_show: false,
            txtbtn_visible: false,
            in_txtbtn: false,
        }
    }
}

pub struct TextState {
    pub pages: Vec<Page>,
    pub current_page: usize,
    pub start_page: usize,
    pub line_enter_status: i32,
    pub page_enter_status: i32,
    pub draw_cursor_flag: bool,
    pub num_chars_in_sentence: i32,
    pub new_line_skip_flag: bool,
    pub indent_offset: i32,
    pub last_textpos: [i32; 2],
    pub line_has_nonspace: bool,
    pub textgosub_clickstr_state: i32,
}

impl TextState {
    fn new() -> TextState {
        TextState {
            pages: vec![Page::default()],
            current_page: 0,
            start_page: 0,
            line_enter_status: 0,
            page_enter_status: 0,
            draw_cursor_flag: false,
            num_chars_in_sentence: 0,
            new_line_skip_flag: false,
            indent_offset: 0,
            last_textpos: [0, 0],
            line_has_nonspace: false,
            textgosub_clickstr_state: 0,
        }
    }
}

pub struct Engine {
    pub config: Config,
    pub script_h: ScriptHandler,
    pub reader: Box<dyn BaseReader>,
    pub archive_path: DirPaths,
    pub nsa_path: DirPaths,
    pub nsa_offset: i32,
    pub key_table: Option<[u8; 256]>,

    pub current_mode: i32,
    pub current_label: LabelInfo,
    pub current_line: i32,
    pub string_buffer_offset: usize,
    pub nests: Vec<NestInfo>,
    pub break_flag: bool,
    pub debug_level: i32,
    pub running: bool,

    pub window: Option<Window>,
    pub screen_surface: Surface,
    pub accumulation_surface: Surface,
    pub backup_surface: Surface,
    pub effect_dst_surface: Surface,
    pub effect_src_surface: Surface,
    pub effect_tmp_surface: Surface,
    pub screenshot_surface: Option<Surface>,
    pub dirty_rect: DirtyRect,

    pub gfx: GfxState,
    pub text_state: TextState,
    pub sentence_font: Fontinfo,
    pub menu_font: Fontinfo,
    pub ruby_font: Fontinfo,
    pub current_font: FontKind,
    pub font_file: Vec<u8>,
    pub default_font: Option<Vec<u8>>,

    pub screen_width: i32,
    pub screen_height: i32,
    pub screen_bpp: i32,
    pub script_width: i32,
    pub script_height: i32,
    pub screen_ratio1: i32,
    pub screen_ratio2: i32,
    pub preferred_width: i32,
    pub scaled_flag: bool,
    pub disable_rescale_flag: bool,

    pub display_mode: i32,
    pub event_mode: i32,
    pub skip_mode: i32,
    pub draw_cursor_flag: bool,
    pub text_on_flag: bool,
    pub erase_text_window_mode: i32,
    pub skip_past_newline: bool,
    pub clickskippage_flag: bool,
    pub automode_flag: bool,
    pub automode_time: i32,
    pub autoclick_time: i32,
    pub internal_timer: Instant,
    pub effect_start_time: Instant,
    pub effect_counter: i32,
    pub effect_duration: i32,
    pub effectspeed: i32,
    pub effect_blank: i32,
    pub effect_cut_flag: bool,

    pub last_keypress: i32,
    pub key_pressed_flag: bool,
    pub shift_pressed: i32,
    pub ctrl_pressed: i32,
    pub last_mouse_x: i32,
    pub last_mouse_y: i32,
    pub current_button_state: ButtonState,
    pub volatile_button_state: ButtonState,
    pub last_mouse_state: ButtonState,

    pub audio: AudioSystem,
    pub music_volume: i32,
    pub voice_volume: i32,
    pub se_volume: i32,
    pub channel_volumes: [i32; ONS_MIX_CHANNELS],
    pub cdaudio_flag: bool,
    pub cdaudio_on_flag: bool,
    pub volume_on_flag: bool,
    pub music_file_name: Option<Vec<u8>>,
    pub wave_file_name: Option<Vec<u8>>,
    pub loop_bgm_name: [Option<Vec<u8>>; 2],
    pub music_play_loop: bool,
    pub wave_play_loop: bool,
    pub mp3fadeout_duration: u32,
    pub mp3fadein_duration: u32,
    pub mp3fade_start: Instant,

    pub save_path: Option<String>,
    pub game_identifier: Option<Vec<u8>>,
    pub fileversion: i32,
    pub num_save_file: u32,
    pub save_menu_name: Option<Vec<u8>>,
    pub load_menu_name: Option<Vec<u8>>,
    pub save_item_name: Option<Vec<u8>>,
    pub file_io_buf: Vec<u8>,
    pub file_io_buf_ptr: usize,
    pub save_data_buf: Vec<u8>,
    pub errorsave: bool,

    pub sentence_font_info: AnimationInfo,
    pub tateyoko_mode: i32,
    pub shade_distance: [i32; 2],
    pub default_text_speed: [i32; 3],
    pub text_speed_no: i32,
    pub new_line_skip_flag: bool,

    pub lookback_sp: [i32; 2],
    pub lookback_color: Color,
    pub humanpos: [i32; 3],
    pub underline_value: i32,
    pub z_order: i32,
    pub trans_mode: i32,
    pub win_title: String,

    pub windowback_flag: bool,
    pub btnnowindowerase_flag: bool,
    pub usewheel_flag: bool,
    pub useescspc_flag: bool,
    pub mode_wave_demo_flag: bool,
    pub mode_saya_flag: bool,
    pub mode_ext_flag: bool,
    pub force_button_shortcut_flag: bool,
    pub rubyon_flag: bool,
    pub rubyon2_flag: bool,
    pub zenkakko_flag: bool,
    pub pagetag_flag: bool,
    pub windowchip_sprite_no: i32,
    pub png_mask_type: i32,
    pub clickstr_line: i32,
    pub clickstr_state: i32,
    pub linepage_mode: i32,
    pub english_mode: bool,
    pub edit_flag: bool,
    pub fullscreen_mode: bool,
    pub window_mode: bool,

    pub textgosub_label: Option<Vec<u8>>,
    pub pretextgosub_label: Option<Vec<u8>>,
    pub loadgosub_label: Option<Vec<u8>>,
    pub rgosub_label: Option<Vec<u8>>,
    pub user_funcs: Vec<Vec<u8>>,
    pub clickvoice_files: [Option<Vec<u8>>; 2],
    pub selectvoice_files: [Option<Vec<u8>>; 3],
    pub menuselectvoice_files: [Option<Vec<u8>>; 7],
    pub start_kinsoku: Vec<[u8; 2]>,
    pub end_kinsoku: Vec<[u8; 2]>,
    pub globalon_flag: bool,
    pub labellog_flag: bool,
    pub filelog_flag: bool,
    pub kidokuskip_flag: bool,
    pub kidokumode_flag: bool,
    pub allow_color_type_only: bool,
    pub set_tag_page_origin_to_1: bool,
    pub answer_dialog_with_yes_ok: bool,
    pub ignore_textgosub_newline: bool,
    pub system_menu_enter_flag: bool,
    pub system_menu_mode: i32,
    pub btntime_value: i32,
    pub btntime2_flag: bool,
    pub btndown_flag: bool,
    pub transbtn_flag: bool,
    pub bgmdownmode_flag: bool,
    pub nega_mode: i32,
    pub monocro_flag: bool,
    pub monocro_color: Color,
    pub trap_mode: i32,
    pub trap_dest: Option<Vec<u8>>,
    pub refresh_window_text_mode: i32,
    pub saveon_flag: bool,
    pub internal_saveon_flag: bool,
    pub variable_edit_mode: i32,
    pub variable_edit_index: i32,
    pub variable_edit_num: i32,
    pub variable_edit_sign: i32,
    pub shortcut_mouse_line: i32,
    pub movie_click_flag: bool,
    pub movie_loop_flag: bool,
    pub btnwait_time: i32,
    pub last_tilde_next: Option<usize>,
    pub cache_font_path: Option<Vec<u8>>,
    pub warned_commands: Vec<String>,
}

impl Default for Engine {
    fn default() -> Self {
        Self::new(Config::default())
    }
}

impl Engine {
    pub fn new(config: Config) -> Engine {
        let mut script_h = ScriptHandler::new();
        script_h.default_script = crate::script_handler::LATIN_SCRIPT;
        script_h.preferred_script = crate::script_handler::LATIN_SCRIPT;
        script_h.system_menu_script = crate::script_handler::LATIN_SCRIPT;

        let archive_path = DirPaths::new(config.archive_path.as_deref());
        let mut sentence_font = Fontinfo::new();
        sentence_font.color = [0xff, 0xff, 0xff];
        sentence_font.font_size_xy = [DEFAULT_FONT_SIZE, DEFAULT_FONT_SIZE];
        sentence_font.top_xy = [21, 16];
        sentence_font.num_xy = [23, 16];
        sentence_font.pitch_xy = [DEFAULT_FONT_SIZE, DEFAULT_FONT_SIZE + 2];
        sentence_font.window_color = [0x99, 0x99, 0x99];
        sentence_font.wait_time = 20;
        sentence_font.is_transparent = true;
        let mut menu_font = Fontinfo::new();
        menu_font.font_size_xy = [DEFAULT_FONT_SIZE, DEFAULT_FONT_SIZE];
        menu_font.top_xy = [0, 16];
        menu_font.num_xy = [32, 23];
        menu_font.pitch_xy = [DEFAULT_FONT_SIZE, DEFAULT_FONT_SIZE + 2];
        menu_font.window_color = [0xcc, 0xcc, 0xcc];

        Engine {
            config: config.clone(),
            script_h,
            reader: Box::new(DirectReader::new(archive_path.clone())),
            archive_path,
            nsa_path: DirPaths::default(),
            nsa_offset: config.nsa_offset,
            key_table: None,
            current_mode: DEFINE_MODE,
            current_label: LabelInfo::default(),
            current_line: 0,
            string_buffer_offset: 0,
            nests: Vec::new(),
            break_flag: false,
            debug_level: config.debug,
            running: true,
            window: None,
            screen_surface: Surface::new(640, 480),
            accumulation_surface: Surface::black(640, 480),
            backup_surface: Surface::black(640, 480),
            effect_dst_surface: Surface::black(640, 480),
            effect_src_surface: Surface::black(640, 480),
            effect_tmp_surface: Surface::black(640, 480),
            screenshot_surface: None,
            dirty_rect: DirtyRect::new(),
            gfx: GfxState::new(640, 480),
            text_state: TextState::new(),
            sentence_font,
            menu_font,
            ruby_font: Fontinfo::new(),
            current_font: FontKind::Sentence,
            font_file: Vec::new(),
            default_font: config.font.as_ref().map(|s| s.as_bytes().to_vec()),
            screen_width: 640,
            screen_height: 480,
            screen_bpp: 32,
            script_width: 640,
            script_height: 480,
            screen_ratio1: 1,
            screen_ratio2: 1,
            preferred_width: config.preferred_width,
            scaled_flag: config.scaled,
            disable_rescale_flag: config.disable_rescale,
            display_mode: DISPLAY_MODE_NORMAL,
            event_mode: 0,
            skip_mode: SKIP_NONE,
            draw_cursor_flag: false,
            text_on_flag: false,
            erase_text_window_mode: 0,
            skip_past_newline: config.skip_past_newline,
            clickskippage_flag: false,
            automode_flag: false,
            automode_time: 0,
            autoclick_time: 0,
            internal_timer: Instant::now(),
            effect_start_time: Instant::now(),
            effect_counter: 0,
            effect_duration: 1,
            effectspeed: EFFECTSPEED_NORMAL,
            effect_blank: 10,
            effect_cut_flag: false,
            last_keypress: KEYPRESS_NULL,
            key_pressed_flag: false,
            shift_pressed: 0,
            ctrl_pressed: 0,
            last_mouse_x: 0,
            last_mouse_y: 0,
            current_button_state: ButtonState::default(),
            volatile_button_state: ButtonState::default(),
            last_mouse_state: ButtonState::default(),
            audio: AudioSystem::new(),
            music_volume: DEFAULT_VOLUME,
            voice_volume: DEFAULT_VOLUME,
            se_volume: DEFAULT_VOLUME,
            channel_volumes: [DEFAULT_VOLUME; ONS_MIX_CHANNELS],
            cdaudio_flag: config.cdaudio,
            cdaudio_on_flag: false,
            volume_on_flag: true,
            music_file_name: None,
            wave_file_name: None,
            loop_bgm_name: [None, None],
            music_play_loop: false,
            wave_play_loop: false,
            mp3fadeout_duration: 0,
            mp3fadein_duration: 0,
            mp3fade_start: Instant::now(),
            save_path: config.save_path.clone(),
            game_identifier: config.game_id.as_ref().map(|s| s.as_bytes().to_vec()),
            fileversion: 206,
            num_save_file: 9,
            save_menu_name: None,
            load_menu_name: None,
            save_item_name: None,
            file_io_buf: Vec::new(),
            file_io_buf_ptr: 0,
            save_data_buf: Vec::new(),
            errorsave: false,
            sentence_font_info: AnimationInfo::new(),
            tateyoko_mode: YOKO_MODE,
            shade_distance: [1, 1],
            default_text_speed: [40, 20, 10],
            text_speed_no: 1,
            new_line_skip_flag: false,
            lookback_sp: [-1, -1],
            lookback_color: [0xff, 0xff, 0],
            humanpos: [160, 320, 480],
            underline_value: 479,
            z_order: 499,
            trans_mode: TRANS_TOPLEFT,
            win_title: "ONScripter-EN".to_string(),
            windowback_flag: false,
            btnnowindowerase_flag: false,
            usewheel_flag: false,
            useescspc_flag: false,
            mode_wave_demo_flag: false,
            mode_saya_flag: false,
            mode_ext_flag: false,
            force_button_shortcut_flag: config.force_button_shortcut,
            rubyon_flag: false,
            rubyon2_flag: false,
            zenkakko_flag: false,
            pagetag_flag: false,
            windowchip_sprite_no: -1,
            png_mask_type: config.mask_type,
            clickstr_line: 0,
            clickstr_state: CLICK_NONE,
            linepage_mode: 0,
            english_mode: false,
            edit_flag: config.edit,
            fullscreen_mode: config.fullscreen,
            window_mode: config.window,
            textgosub_label: None,
            pretextgosub_label: None,
            loadgosub_label: None,
            rgosub_label: None,
            user_funcs: Vec::new(),
            clickvoice_files: [None, None],
            selectvoice_files: [None, None, None],
            menuselectvoice_files: [None, None, None, None, None, None, None],
            start_kinsoku: Vec::new(),
            end_kinsoku: Vec::new(),
            globalon_flag: false,
            labellog_flag: false,
            filelog_flag: false,
            kidokuskip_flag: false,
            kidokumode_flag: false,
            allow_color_type_only: config.allow_color_type_only,
            set_tag_page_origin_to_1: config.tag_page_origin_to_1,
            answer_dialog_with_yes_ok: config.answer_dialog_with_yes_ok,
            ignore_textgosub_newline: config.ignore_textgosub_newline,
            system_menu_enter_flag: false,
            system_menu_mode: SYSTEM_NULL,
            btntime_value: 0,
            btntime2_flag: false,
            btndown_flag: false,
            transbtn_flag: false,
            bgmdownmode_flag: false,
            nega_mode: 0,
            monocro_flag: false,
            monocro_color: [0, 0, 0],
            trap_mode: 0,
            trap_dest: None,
            refresh_window_text_mode: REFRESH_TEXT_MODE,
            saveon_flag: false,
            internal_saveon_flag: true,
            variable_edit_mode: 0,
            variable_edit_index: 0,
            variable_edit_num: 0,
            variable_edit_sign: 0,
            shortcut_mouse_line: -1,
            movie_click_flag: false,
            movie_loop_flag: false,
            btnwait_time: 0,
            last_tilde_next: None,
            cache_font_path: None,
            warned_commands: Vec::new(),
        }
    }

    /* ---------------------------------------- */
    /* startup                                  */

    pub fn init(&mut self) -> Result<(), String> {
        if self.archive_path.num_paths() == 0 {
            self.archive_path.add(".");
            self.archive_path.add("..");
        }
        let mut reader: Box<dyn BaseReader> =
            Box::new(DirectReader::new(self.archive_path.clone()));
        if reader.open(None).is_err() && reader.num_files() == 0 {
            // DirectReader::open is allowed to fail when there are no
            // archives; direct file access still works.
        }
        self.reader = reader;
        self.script_h.read_script(&self.archive_path)?;
        if let Some(id) = self.game_identifier.take() {
            if self.script_h.game_identifier.is_none() {
                self.script_h.game_identifier = Some(id);
            }
        }

        match self.script_h.screen_size {
            crate::script_handler::SCREEN_SIZE_800X600 => (800, 600),
            crate::script_handler::SCREEN_SIZE_400X300 => (400, 300),
            crate::script_handler::SCREEN_SIZE_320X240 => (320, 240),
            _ => (640, 480),
        }
        .pipe(|(w, h)| {
            self.script_width = w;
            self.script_height = h;
        });

        // The engine renders at the script resolution; window scaling is done
        // when presenting the frame, so all game coordinates stay unscaled.
        self.screen_ratio1 = 1;
        self.screen_ratio2 = 1;
        self.screen_width = self.script_width;
        self.screen_height = self.script_height;
        if self.screen_width <= 0 {
            self.screen_width = 640;
        }
        if self.screen_height <= 0 {
            self.screen_height = 480;
        }
        self.underline_value = self.script_height - 1;
        for i in 0..3 {
            self.humanpos[i] = (self.script_width / 4) * (i as i32 + 1);
        }

        // screen surfaces
        self.accumulation_surface = Surface::black(self.screen_width, self.screen_height);
        self.backup_surface = Surface::black(self.screen_width, self.screen_height);
        self.effect_dst_surface = Surface::black(self.screen_width, self.screen_height);
        self.effect_src_surface = Surface::black(self.screen_width, self.screen_height);
        self.effect_tmp_surface = Surface::black(self.screen_width, self.screen_height);
        self.screen_surface = Surface::black(self.screen_width, self.screen_height);
        self.dirty_rect
            .set_dimension(self.screen_width, self.screen_height);
        self.gfx
            .text_info
            .alloc_image(self.screen_width, self.screen_height);
        self.gfx.text_info.fill(0, 0, 0, 0);

        let (win_w, win_h) = if self.preferred_width > 160 {
            (
                self.preferred_width,
                (self.preferred_width * self.screen_height / self.screen_width.max(1)).max(1),
            )
        } else {
            (self.screen_width, self.screen_height)
        };
        self.window = Some(Window::new(&self.win_title, win_w, win_h)?);

        if self.save_path.is_none() {
            let id = self
                .script_h
                .game_identifier
                .clone()
                .map(|b| bytes_to_string(&b))
                .unwrap_or_else(|| format!("onscripter-{:x}", self.script_h.game_hash));
            let base = std::env::current_dir().unwrap_or_else(|_| Path::new(".").to_path_buf());
            let dir = base.join(&id);
            let _ = std::fs::create_dir_all(&dir);
            self.save_path = Some(format!("{}{}", dir.display(), std::path::MAIN_SEPARATOR));
            self.script_h.save_path = Some(self.save_path.clone().unwrap_or_default().into_bytes());
        } else if let Some(p) = &self.save_path {
            self.script_h.save_path = Some(p.clone().into_bytes());
        }

        self.setup_font();
        self.init_default_window();
        self.load_env_data();
        Ok(())
    }

    fn setup_font(&mut self) {
        let mut candidates: Vec<Vec<u8>> = Vec::new();
        if let Some(f) = &self.default_font {
            candidates.push(f.clone());
        }
        for path in self.archive_path.iter() {
            candidates.push(format!("{}default.ttf", path).into_bytes());
            candidates.push(format!("{}default.otf", path).into_bytes());
        }
        if cfg!(windows) {
            candidates.push(b"C:\\Windows\\Fonts\\msgothic.ttc".to_vec());
            candidates.push(b"C:\\Windows\\Fonts\\meiryo.ttc".to_vec());
            candidates.push(b"C:\\Windows\\Fonts\\arial.ttf".to_vec());
        } else if cfg!(target_os = "macos") {
            candidates.push(b"/System/Library/Fonts/Supplemental/Arial.ttf".to_vec());
        } else {
            candidates.push(b"/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf".to_vec());
        }
        for c in candidates {
            if std::path::Path::new(&bytes_to_string(&c)).is_file() {
                self.font_file = c;
                break;
            }
        }
        if self.font_file.is_empty() {
            eprintln!(
                "warning: no TrueType font found; put default.ttf next to the game or use --font"
            );
            return;
        }
        if self
            .sentence_font
            .open_font(
                &self.font_file,
                self.screen_ratio1.max(1),
                self.screen_ratio2.max(1),
            )
            .is_none()
        {
            eprintln!(
                "warning: could not load font '{}'",
                bytes_to_string(&self.font_file)
            );
        }
    }

    fn init_default_window(&mut self) {
        let x = self.sentence_font.top_xy[0];
        let y = (self.sentence_font.top_xy[1] - self.sentence_font.pitch_xy[1] / 2).max(0);
        let w =
            (self.sentence_font.num_xy[0] * self.sentence_font.pitch_xy[0]).min(self.screen_width);
        let h =
            (self.sentence_font.num_xy[1] * self.sentence_font.pitch_xy[1]).min(self.screen_height);
        self.sentence_font_info.orig_pos = Rect::new(x, y, w, h);
        self.sentence_font_info.pos = self.sentence_font_info.orig_pos;
        self.sentence_font_info.visible = true;
        self.sentence_font_info.trans_mode = TRANS_TOPLEFT;
    }

    fn setup_default_kinsoku(&mut self) {
        if self.start_kinsoku.is_empty() {
            let s = "」』）］｝、。，．・？！ヽヾゝゞ々ー";
            let (cow, _, _) = encoding_rs::SHIFT_JIS.encode(s);
            let b = cow.into_owned();
            let mut i = 0;
            while i + 1 < b.len() {
                self.start_kinsoku.push([b[i], b[i + 1]]);
                i += 2;
            }
        }
        if self.end_kinsoku.is_empty() {
            let s = "「『（［｛";
            let (cow, _, _) = encoding_rs::SHIFT_JIS.encode(s);
            let b = cow.into_owned();
            let mut i = 0;
            while i + 1 < b.len() {
                self.end_kinsoku.push([b[i], b[i + 1]]);
                i += 2;
            }
        }
    }

    pub fn run(&mut self) -> Result<(), String> {
        self.init()?;
        self.execute_label();
        Ok(())
    }

    /* ---------------------------------------- */
    /* label execution                          */

    pub fn execute_label(&mut self) {
        if self.script_h.labels.is_empty() {
            return;
        }
        let first = self.script_h.labels[0].clone();
        self.set_current_label_info(first);
        self.script_h.read_token();
        self.read_token_extra();
        let mut last_pos = usize::MAX;
        let mut idle = 0;
        while self.running {
            if self.script_h.fatal_error.is_some() {
                break;
            }
            if self.window.as_ref().map(|w| !w.is_open()).unwrap_or(false) {
                self.running = false;
                break;
            }
            // A safe-guard against scripts that contain only whitespace.
            let pos = self.script_h.get_current();
            self.current_line = self
                .script_h
                .get_line_by_address(pos)
                .saturating_sub(self.current_label.start_line);
            if pos == last_pos {
                idle += 1;
                if idle > 10000 {
                    break;
                }
            } else {
                idle = 0;
                last_pos = pos;
            }

            let token = self.script_h.get_string_buffer().to_vec();
            if token.first() == Some(&b'~') {
                self.last_tilde_next = Some(self.script_h.get_next());
                self.script_h.read_token();
                self.read_token_extra();
                continue;
            }
            if token.is_empty() {
                if pos >= self.script_h.script_buffer.len().saturating_sub(1) {
                    break;
                }
            }
            let ret = self.parse_line();
            if ret & RET_EOT != 0 {
                self.process_eot();
            }
            if ret & RET_SKIP_LINE != 0 {
                self.script_h.skip_line(1);
            }
            if !(ret & RET_NO_READ != 0) {
                if pos >= self.script_h.script_buffer.len().saturating_sub(1) {
                    break;
                }
                self.script_h.read_token();
                self.read_token_extra();
            }
            if self.window.is_some() {
                let _ = self.present();
            }
        }
    }

    pub fn read_token_extra(&mut self) {
        self.string_buffer_offset = 0;
        if self.script_h.is_text()
            && self.linepage_mode > 0
            && self.script_h.get_string_buffer().first() == Some(&b'\n')
        {
            // Mirrors ScriptParser::readToken's linepage workaround.
        }
    }

    pub fn set_current_label(&mut self, label: &[u8]) {
        let info = self.script_h.lookup_label(label);
        self.set_current_label_info(info);
    }

    fn set_current_label_info(&mut self, info: LabelInfo) {
        self.current_label = info.clone();
        // `current_line` is label-relative, like the C++ engine.
        self.current_line = 0;
        self.script_h.set_current(info.start_address);
    }

    pub fn gosub_real(
        &mut self,
        label: &[u8],
        next_script: usize,
        textgosub: bool,
        rgosub_state: i32,
        rgosub_1byte: bool,
    ) {
        self.nests.push(NestInfo {
            next_script,
            nest_mode: 0,
            var_no: 0,
            to: 0,
            step: 0,
            textgosub_flag: textgosub,
            rgosub_click_state: rgosub_state,
            rgosub_1byte_mode: rgosub_1byte,
        });
        if textgosub {
            self.script_h
                .push_string_buffer(self.string_buffer_offset as i32);
        }
        self.set_current_label(label);
    }

    /* ---------------------------------------- */
    /* rendering                                */

    pub fn refresh_mode(&self) -> i32 {
        if self.display_mode & DISPLAY_MODE_TEXT != 0 {
            REFRESH_TEXT_MODE | REFRESH_WINDOW_MODE
        } else {
            REFRESH_NORMAL_MODE
        }
    }

    pub fn present(&mut self) -> Result<(), String> {
        self.render_frame();
        if let Some(w) = self.window.as_mut() {
            w.present(&self.screen_surface)?;
        }
        Ok(())
    }

    pub fn flush(&mut self, _refresh_mode: i32) {
        let _ = self.present();
    }

    pub fn render_frame(&mut self) {
        let w = self.screen_width;
        let h = self.screen_height;
        self.accumulation_surface.fill(argb(255, 0, 0, 0));

        // background
        if let Some(img) = self.gfx.bg.image_surface.clone() {
            self.accumulation_surface.blit(&img, 0, 0);
        }
        // tachi-e
        for i in 0..3 {
            let idx = self.gfx.human_order[i];
            if idx < 0 || idx >= 3 {
                continue;
            }
            let a = &self.gfx.tachi[idx as usize];
            if a.visible {
                let clip = Rect::new(0, 0, w, h);
                a.blend_on_surface(
                    &mut self.accumulation_surface,
                    a.pos.x,
                    a.pos.y,
                    clip,
                    a.trans,
                );
            }
        }
        // sprites in z order (array order)
        if !self.gfx.all_sprite_hide {
            for s in self.gfx.sprites.iter() {
                if s.visible {
                    let clip = Rect::new(0, 0, w, h);
                    s.blend_on_surface(
                        &mut self.accumulation_surface,
                        s.pos.x,
                        s.pos.y,
                        clip,
                        s.trans,
                    );
                }
            }
        }
        // affine sprites
        if !self.gfx.all_sprite2_hide {
            for s in self.gfx.sprites2.iter() {
                if s.visible && s.affine_flag {
                    let clip = Rect::new(0, 0, w, h);
                    s.blend_on_surface2(
                        &mut self.accumulation_surface,
                        s.pos.x,
                        s.pos.y,
                        clip,
                        s.trans,
                    );
                }
            }
        }
        // bars / prnums
        for b in self.gfx.bars.iter().flatten() {
            if b.visible {
                b.blend_on_surface(
                    &mut self.accumulation_surface,
                    b.pos.x,
                    b.pos.y,
                    Rect::new(0, 0, w, h),
                    b.trans,
                );
            }
        }
        for p in self.gfx.prnums.iter().flatten() {
            if p.visible {
                p.blend_on_surface(
                    &mut self.accumulation_surface,
                    p.pos.x,
                    p.pos.y,
                    Rect::new(0, 0, w, h),
                    p.trans,
                );
            }
        }

        // text window background
        if self.display_mode & DISPLAY_MODE_TEXT != 0 || self.text_on_flag {
            self.draw_text_window_background();
        }

        // text (alpha-blend the transparent text layer)
        if let Some(img) = self.gfx.text_info.image_surface.clone() {
            self.accumulation_surface.blend_from(
                &img,
                Rect::new(0, 0, img.w, img.h),
                0,
                0,
                None,
                256,
                None,
            );
        }

        // buttons
        self.draw_buttons();

        // cursor
        if self.text_state.draw_cursor_flag {
            self.draw_cursor();
        }

        self.screen_surface = self.accumulation_surface.clone();
    }

    fn draw_text_window_background(&mut self) {
        let rect = self.window_rect();
        if self.sentence_font.is_transparent {
            let c = self.sentence_font.window_color;
            self.accumulation_surface.multiply_rect(rect, c);
        } else if let Some(img) = self.sentence_font_info.image_surface.clone() {
            self.accumulation_surface.blit(
                &img,
                self.sentence_font_info.pos.x,
                self.sentence_font_info.pos.y,
            );
        }
    }

    pub fn window_rect(&self) -> Rect {
        if !self.sentence_font_info.orig_pos.is_empty() {
            return self.sentence_font_info.pos;
        }
        Rect::new(
            self.sentence_font.top_xy[0],
            self.sentence_font.top_xy[1].saturating_sub(self.sentence_font.pitch_xy[1] / 2),
            (self.sentence_font.num_xy[0] * self.sentence_font.pitch_xy[0]).min(self.screen_width),
            (self.sentence_font.num_xy[1] * self.sentence_font.pitch_xy[1]).min(self.screen_height),
        )
    }

    fn draw_buttons(&mut self) {
        for i in 0..self.gfx.buttons.len() {
            let b = self.gfx.buttons[i].clone();
            if b.show_flag == 0 {
                continue;
            }
            if b.button_type == BUTTON_SPRITE || b.button_type == BUTTON_EX_SPRITE {
                continue;
            }
            let cell = if b.show_flag >= 2 { 1 } else { 0 };
            if let Some(anim) = b.anim[cell].as_ref().or(b.anim[0].as_ref()) {
                if let Some(img) = anim.image_surface.clone() {
                    self.accumulation_surface.blend_from(
                        &img,
                        Rect::new(0, 0, img.w, img.h),
                        b.image_rect.x,
                        b.image_rect.y,
                        None,
                        256,
                        None,
                    );
                }
            }
        }
    }

    fn draw_cursor(&mut self) {
        let x = self.sentence_font.x();
        let y = self.sentence_font.y() + self.sentence_font.font_size_xy[1];
        let c = self.sentence_font.color;
        self.accumulation_surface.fill_rect(
            Rect::new(x, y, self.sentence_font.font_size_xy[0] / 2, 2),
            color3_to_rgb(c),
        );
    }

    /* ---------------------------------------- */
    /* text geometry                            */

    pub fn update_sentence_font_pos(&mut self) {
        self.sentence_font_info.orig_pos = self.window_rect();
        self.sentence_font_info.pos = self.sentence_font_info.orig_pos;
    }

    /* ---------------------------------------- */
    /* events                                   */

    pub fn poll_events(&mut self) -> Vec<Event> {
        self.window.as_mut().map(|w| w.poll()).unwrap_or_default()
    }

    pub fn handle_events(&mut self, events: Vec<Event>) -> bool {
        let mut advance = false;
        for ev in events {
            match ev {
                Event::Quit => {
                    self.running = false;
                    return true;
                }
                Event::KeyDown { key, .. } => {
                    self.last_keypress = key;
                    self.key_pressed_flag = true;
                    if key == crate::input::SDLK_LCTRL || key == crate::input::SDLK_RCTRL {
                        self.ctrl_pressed = 1;
                    }
                    if key == crate::input::SDLK_LSHIFT || key == crate::input::SDLK_RSHIFT {
                        self.shift_pressed = 1;
                    }
                    if key == crate::input::SDLK_RETURN
                        || key == crate::input::SDLK_SPACE
                        || key == crate::input::SDLK_ESCAPE
                    {
                        advance = true;
                    }
                    if key == b's' as i32 {
                        self.skip_mode ^= SKIP_NORMAL;
                    }
                    if key == b'o' as i32 {
                        self.skip_mode |= SKIP_TO_EOP;
                    }
                }
                Event::KeyUp { key } => {
                    if key == crate::input::SDLK_LCTRL || key == crate::input::SDLK_RCTRL {
                        self.ctrl_pressed = 0;
                    }
                    if key == crate::input::SDLK_LSHIFT || key == crate::input::SDLK_RSHIFT {
                        self.shift_pressed = 0;
                    }
                }
                Event::MouseMotion { x, y } => {
                    let (sx, sy) = self
                        .window
                        .as_ref()
                        .map(|w| w.to_screen(self.screen_width, self.screen_height))
                        .unwrap_or((x, y));
                    self.last_mouse_x = sx;
                    self.last_mouse_y = sy;
                    self.mouse_over_check(sx, sy);
                }
                Event::MouseButtonDown { x, y, button } => {
                    let (sx, sy) = self
                        .window
                        .as_ref()
                        .map(|w| w.to_screen(self.screen_width, self.screen_height))
                        .unwrap_or((x, y));
                    self.last_mouse_x = sx;
                    self.last_mouse_y = sy;
                    self.current_button_state.x = sx;
                    self.current_button_state.y = sy;
                    self.current_button_state.down_flag = true;
                    if button == crate::input::MouseButton::Left {
                        self.current_button_state.button = 1;
                        advance = true;
                    } else if button == crate::input::MouseButton::Right {
                        self.current_button_state.button = 2;
                        self.system_menu_mode = SYSTEM_MENU;
                        advance = true;
                    }
                    self.mouse_over_check(sx, sy);
                }
                Event::MouseButtonUp { .. } => {
                    self.current_button_state.down_flag = false;
                }
                Event::MouseWheel { up } => {
                    if up {
                        advance = true;
                    } else if self.usewheel_flag {
                        advance = true;
                    }
                }
                Event::WindowResized => {}
            }
        }
        advance
    }

    pub fn wait_event(&mut self, timeout_ms: i32) -> bool {
        let start = Instant::now();
        let timeout = if timeout_ms < 0 {
            None
        } else {
            Some(Duration::from_millis(timeout_ms as u64))
        };
        loop {
            if !self.running {
                return false;
            }
            let events = self.poll_events();
            let advance = self.handle_events(events);
            let _ = self.present();
            if self.ctrl_pressed != 0 || self.skip_mode & (SKIP_NORMAL | SKIP_TO_EOP) != 0 {
                self.key_pressed_flag = false;
                return true;
            }
            if advance {
                self.key_pressed_flag = false;
                return true;
            }
            if let Some(t) = timeout {
                if start.elapsed() >= t {
                    return false;
                }
            }
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    pub fn mouse_over_check(&mut self, x: i32, y: i32) {
        let mut found = -1;
        for (i, b) in self.gfx.buttons.iter_mut().enumerate() {
            if b.show_flag == 0 {
                continue;
            }
            let r = if b.select_rect.is_empty() {
                b.image_rect
            } else {
                b.select_rect
            };
            if r.contains_point(x, y) {
                if found < 0 {
                    found = i as i32;
                }
                b.show_flag = 2;
            } else {
                b.show_flag = 1;
            }
        }
        self.gfx.current_over_button = found;
    }

    /* ---------------------------------------- */
    /* misc helpers                             */

    pub fn error_and_cont(&mut self, msg: &str) {
        eprintln!(" ***[Warning] {msg} ***");
    }

    pub fn set_window_cursor(&mut self) {
        self.sentence_font.clear();
        self.gfx.text_info.fill(0, 0, 0, 0);
    }

    pub fn page_text_mut(&mut self) -> &mut Vec<u8> {
        let idx = self.text_state.current_page;
        &mut self.text_state.pages[idx].text
    }

    pub fn current_font_mut(&mut self) -> &mut Fontinfo {
        match self.current_font {
            FontKind::Sentence => &mut self.sentence_font,
            FontKind::Menu => &mut self.menu_font,
            FontKind::Ruby => &mut self.ruby_font,
        }
    }

    pub fn current_font_ref(&self) -> &Fontinfo {
        match self.current_font {
            FontKind::Sentence => &self.sentence_font,
            FontKind::Menu => &self.menu_font,
            FontKind::Ruby => &self.ruby_font,
        }
    }

    pub fn load_env_data(&mut self) {
        // environment defaults are optional; the original reads envdata.dat
        self.setup_default_kinsoku();
    }

    pub fn get_message_string(&self, which: usize) -> &'static str {
        match which {
            MESSAGE_SAVE_EXIST => "Save data exists. Overwrite?",
            MESSAGE_SAVE_EMPTY => "No save data.",
            MESSAGE_SAVE_CONFIRM => "Save to this slot?",
            MESSAGE_LOAD_CONFIRM => "Load this save?",
            MESSAGE_RESET_CONFIRM => "Reset the game?",
            MESSAGE_END_CONFIRM => "Quit the game?",
            MESSAGE_YES => "Yes",
            MESSAGE_NO => "No",
            _ => "",
        }
    }
}

/// Tiny helper so initialisation can use a `match` expression for screen size.
trait Pipe: Sized {
    fn pipe<R>(self, f: impl FnOnce(Self) -> R) -> R {
        f(self)
    }
}
impl<T> Pipe for T {}
