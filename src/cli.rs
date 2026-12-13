//! Command-line front end (port of `onscripter.cpp`).

use crate::engine::{Config, Engine};
use std::ffi::OsString;
use std::path::Path;

const CFG_FILE: &str = "ons.cfg";
const VERSION: &str = "20110314-en";
const NSC_VERSION: i32 = 294;

fn option_help() {
    println!("Usage: onscripter [option ...]");
    println!("      --cdaudio          use CD audio if available");
    println!("      --cdnumber no      choose the CD-ROM drive number");
    println!("  -f, --font file        set a TTF font file");
    println!("      --registry file    set a registry file");
    println!("      --dll file         set a dll file");
    println!("      --english          set preferred text mode to English (default)");
    println!("      --japanese         set preferred text mode to Japanese");
    println!("      --english-menu     use English system menu messages (default)");
    println!("      --japanese-menu    use Japanese system menu messages");
    println!("  -r, --root path        set the root path to the archives");
    println!("  -s, --save path        set the path to use for saved games");
    println!("      --fullscreen       start in fullscreen mode");
    println!("      --window           start in window mode");
    println!("      --window-width w   set preferred window width");
    println!("      --gameid id        set game identifier (like with game.id)");
    println!("      --scale            scale game to native display size");
    println!("      --force-png-alpha  always use PNG alpha channels");
    println!("      --force-png-nscmask  always use NScripter-style masks");
    println!("      --detect-png-nscmask detect PNG alpha images that actually use masks");
    println!("      --force-button-shortcut  ignore useescspc and getenter command");
    println!("      --enable-wheeldown-advance  advance text on mouse wheel down");
    println!("      --disable-rescale  do not rescale images in the archives");
    println!("      --edit             enable editing volumes/variables when 'z' is pressed");
    println!("      --fileversion n    set the ONS file version for loading unversioned files");
    println!("      --key-exe file     set a file (*.EXE) that includes a key table");
    println!("      --nsa-offset n     byte offset when reading arc*.nsa files");
    println!("      --allow-color-type-only  only recognize color type for color args");
    println!("      --set-tag-page-origin-to-1  set 'gettaglog' origin to 1");
    println!("      --answer-dialog-with-yes-ok  answer dialogs with yes/ok");
    println!("      --ignore-textgosub-newline  ignore newline after clickwait in textgosub mode");
    println!("      --skip-past-newline  don't leave click-to-skip at newlines");
    println!("      --strict           treat warnings more like errors");
    println!("      --debug            generate runtime debugging output");
    println!("  -h, --help             show this help and exit");
    println!("  -v, --version          show the version information and exit");
}

fn option_version() {
    println!(
        "ONScripter-EN (Rust port) version {VERSION} ({}.{:02})",
        NSC_VERSION / 100,
        NSC_VERSION % 100
    );
    println!("Original written by Ogapee, English fork maintained by \"Uncle\" Mion Sonozaki");
    println!("Rust port: see the README for details.");
}

/// Parses `ons.cfg` style `key=value` lines into arguments.
fn read_option_file(path: &Path) -> Vec<String> {
    let Ok(text) = std::fs::read_to_string(path) else {
        return Vec::new();
    };
    println!("Reading command-line options from '{}'", path.display());
    let mut out = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        match line.split_once('=') {
            Some((k, v)) => {
                out.push(format!("--{}", k.trim()));
                out.push(v.trim().to_string());
            }
            None => out.push(format!("--{}", line)),
        }
    }
    out
}

fn next_arg(args: &[String], i: &mut usize, opt: &str) -> Result<String, String> {
    *i += 1;
    args.get(*i)
        .cloned()
        .ok_or_else(|| format!("option {opt} requires an argument"))
}

fn parse_options(
    args: &[String],
    cfg: &mut Config,
    has_archive_path: &mut bool,
) -> Result<(), String> {
    let mut i = 0;
    while i < args.len() {
        let arg = &args[i];
        if arg.starts_with('-') {
            let name = arg.trim_start_matches('-');
            match name {
                "h" | "help" => {
                    option_help();
                    std::process::exit(0);
                }
                "v" | "version" => {
                    option_version();
                    std::process::exit(0);
                }
                "cdaudio" => cfg.cdaudio = true,
                "cdnumber" => {
                    cfg.cdnumber = next_arg(args, &mut i, arg)?.parse().unwrap_or(0);
                }
                "f" | "font" => cfg.font = Some(next_arg(args, &mut i, arg)?),
                "registry" => cfg.registry = Some(next_arg(args, &mut i, arg)?),
                "dll" => cfg.dll = Some(next_arg(args, &mut i, arg)?),
                "english" => cfg.english = true,
                "japanese" => cfg.japanese = true,
                "english-menu" => cfg.english_menu = true,
                "japanese-menu" => cfg.japanese_menu = true,
                "r" | "root" => {
                    *has_archive_path = true;
                    cfg.archive_path = Some(next_arg(args, &mut i, arg)?);
                }
                "s" | "save" => cfg.save_path = Some(next_arg(args, &mut i, arg)?),
                "fullscreen" => cfg.fullscreen = true,
                "window" => cfg.window = true,
                "window-width" => {
                    cfg.preferred_width = next_arg(args, &mut i, arg)?.parse().unwrap_or(0);
                }
                "gameid" => cfg.game_id = Some(next_arg(args, &mut i, arg)?),
                "nsa-offset" => {
                    cfg.nsa_offset = next_arg(args, &mut i, arg)?.parse().unwrap_or(0);
                }
                "force-button-shortcut" => cfg.force_button_shortcut = true,
                "enable-wheeldown-advance" => cfg.wheeldown_advance = true,
                "debug" => cfg.debug += 1,
                "disable-rescale" => cfg.disable_rescale = true,
                "allow-color-type-only" => cfg.allow_color_type_only = true,
                "set-tag-page-origin-to-1" => cfg.tag_page_origin_to_1 = true,
                "answer-dialog-with-yes-ok" => cfg.answer_dialog_with_yes_ok = true,
                "ignore-textgosub-newline" => cfg.ignore_textgosub_newline = true,
                "skip-past-newline" => cfg.skip_past_newline = true,
                "edit" => cfg.edit = true,
                "strict" => cfg.strict = true,
                "key-exe" => cfg.key_exe = Some(next_arg(args, &mut i, arg)?),
                "scale" => cfg.scaled = true,
                "detect-png-nscmask" => cfg.mask_type = crate::engine::PNG_MASK_AUTODETECT,
                "force-png-alpha" => cfg.mask_type = crate::engine::PNG_MASK_USE_ALPHA,
                "force-png-nscmask" => cfg.mask_type = crate::engine::PNG_MASK_USE_NSCRIPTER,
                "fileversion" => {
                    cfg.file_version = next_arg(args, &mut i, arg)?.parse().ok();
                }
                _ => eprintln!("warning: unknown option {arg}"),
            }
        } else if !*has_archive_path {
            *has_archive_path = true;
            cfg.archive_path = Some(arg.clone());
        } else {
            option_help();
            std::process::exit(0);
        }
        i += 1;
    }
    Ok(())
}

/// Runs ONScripter with the given command-line arguments.
pub fn run<I: IntoIterator<Item = OsString>>(args: I) -> Result<u8, String> {
    let argv: Vec<String> = args
        .into_iter()
        .map(|a| a.to_string_lossy().into_owned())
        .collect();

    let mut cfg = Config::default();
    cfg.mask_type = crate::engine::PNG_MASK_USE_ALPHA;
    let mut has_archive_path = false;

    let cfg_args = read_option_file(Path::new(CFG_FILE));
    if !cfg_args.is_empty() {
        parse_options(&cfg_args, &mut cfg, &mut has_archive_path)?;
    }
    parse_options(&argv, &mut cfg, &mut has_archive_path)?;

    if cfg.english {
        cfg.japanese = false;
    }
    if cfg.japanese {
        cfg.english = false;
    }

    let mut engine = Engine::new(cfg);
    if let Some(ver) = engine.config.file_version {
        if (199..=206).contains(&ver) {
            engine.fileversion = ver;
        }
    }
    engine.run().map_err(|e| e)?;
    Ok(0)
}
