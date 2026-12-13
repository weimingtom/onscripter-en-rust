# onscripter-en-rust
[WIP] My onscripter-en rust port by AI DeepSeek V4.1 Flash

## Ref
* https://github.com/weimingtom/onscripter_en_fork2/tree/v5

## How to build and run in Windows 11
* cargo --version
* cargo 1.100.1 (3acc79c0c 2026-11-05)
* rustc --version
* rustc 1.100.1 (20ddd0171 2026-11-25)
* cargo build
* target\debug\onscripter.exe onscripter_jp_test
* cargo clean

# ONScripter-EN — Rust port

A Rust re-implementation of **ONScripter-EN 2.5** (`onscripter_en_fork2-5`, the
English fork of Ogapee's ONScripter visual-novel engine).

The port keeps the original architecture: a software 32bpp renderer, a
byte-oriented script parser for NScripter scripts, SAR/NSA/NS2 archive readers,
an AnimationInfo sprite system, and the same command names and label semantics.
The C++ SDL/SDL_image/SDL_ttf/SMPEG/libvorbis dependencies are replaced by
pure-Rust crates, except for `minifb`/`cpal` window and audio backends.

```
rust/
  Cargo.toml
  src/
    main.rs                  entry point
    cli.rs                   onscripter.cpp option parsing
    dir_paths.rs             DirPaths
    readers/                 DirectReader, SarReader, NsaReader (LZSS/SPB/NS2)
    script_handler.rs        ScriptHandler (tokenizer, variables, labels)
    engine/
      mod.rs                 ONScripterLabel core, startup, rendering, events
      commands.rs            ScriptParser core commands (flow, vars, defines)
      commands_visual.rs     ONScripterLabel commands (graphics/audio/system/save)
      text.rs                text drawing, clickwait/newpage
      effects.rs             screen transitions
    animation_info.rs        AnimationInfo
    font.rs / font_info.rs   TrueType rasterisation + Fontinfo
    surface.rs               software Surface (0xAARRGGBB)
    dirty_rect.rs            dirty region bookkeeping
    resize_image.rs          image scaling
    platform/window.rs       minifb window + input
    platform/audio.rs        cpal + symphonia mixer
```

## Building

```sh
cd rust
cargo build --release
```

The binary is `target/release/onscripter` (`onscripter.exe` on Windows).

## Running

Put the game data (`0.txt` / `00.txt` / `nscript.dat`, `arc.nsa`, images,
`default.ttf`, ...) in a directory and run:

```sh
onscripter -r /path/to/game
```

Common options (see `--help` for all of them):

```
-r, --root PATH      game data directory
-s, --save PATH      save-file directory
-f, --font FILE      default TTF font
    --window         start windowed (default)
    --fullscreen     requested, but minifb has no portable fullscreen switch
    --window-width N scale the game window to N pixels wide
    --english        prefer English text handling
    --japanese       prefer Japanese/Shift-JIS text handling
    --nsa-offset N   byte offset for arc*.nsa files
    --gameid ID      override the game identifier
    --scale          scale the game to the window
    --debug          verbose output
```

An `ons.cfg` file in the working directory is read first (same `key=value`
syntax as the original).

## Ported functionality

* **Archives**: SAR, NSA, NS2, direct file access, LZSS and SPB decompression,
  key-table decryption, case-insensitive member lookup, `arc*.nsa` /
  `##.ns2` discovery.
* **Script**: `readToken`, labels (`*label`), comments, text mode, UTF-8 and
  Shift-JIS text, `numalias`/`stralias`, integer/string/array variables,
  arithmetic expressions, `if`/`notif`, `for`/`next`/`break`, `goto`,
  `gosub`/`return`, `getparam`, `mov`/`add`/`sub`/`mul`/`div`/`mod`, `inc`,
  `dec`, `rnd`, `itoa`, `atoi`, `len`, `cmp`, `mid`, `dim`, `intlimit`,
  `date`, `time`, trigonometry, `defsub` user commands.
* **Graphics**: background (`bg`, `ld`), tachi-e, 1000 sprites (`lsp`),
  256 affine sprites (`lsp2`, `msp2`), show/hide (`vsp`), movement (`msp`),
  `csp`, `amsp`, `cell`, `btndef`/`btn`/`btnwait`, `spbtn`, `select`/`selnum`/
  `selgosub`, text buttons (basic), `bar`, `prnum`, `draw*`, `blt`,
  `savescreenshot` (BMP), `bgcopy`.
* **Text**: `setwindow`, `setwindow2`, `texton/off`, `textclear`, `locate`,
  `indent`, `br`, `click`, `textspeed`, colour tags, ruby (body rendered),
  clickwait/newpage, line wrapping, scrolling, `gettext`, `gettag`.
* **Audio**: BGM (`bgm`/`mp3`/`mp3loop`), `wave`, `waveloop`, `sevol`,
  `voicevol`, `chvol`, `mp3vol`, `mp3fadein/out`, `loopbgm`, `dwave`,
  `play`, `stop`; MP3/OGG/WAV decoding and software mixing.
* **System**: `rmenu` (right-click menu), `systemcall`, `savegame`/`loadgame`
  (native format), `savefileexist`, `savetime`, `saveon/off`, `reset`,
  `definereset`, `game`, `end`, `caption`, `trap`, `delay`, `wait`,
  `waittimer`, `resettimer`, `gettimer`, most `get*` and `is*` commands,
  `seteffectspeed`, `quake`, `nega`, `monocro`, `flushout`.
* **CLI**: `ons.cfg`, root/save/font paths, language selection, mask modes,
  debug/strict flags, and the remaining original switches are accepted (some
  are no-ops; see limitations).

All **362 command names** from the original `func_lut` are recognized by the
dispatcher.  Most are implemented with the original semantics; commands listed
under limitations are accepted as no-ops so scripts keep running.

## Differences / limitations

This is a practical port, not a byte-identical reimplementation.  Known gaps:

* **Video playback** (`movie`, `avi`) is not implemented; the commands are
  accepted and skipped.
* **Layer effects** (`setlayer`, `layermessage`, oldmovie/snow/hana emulation
  from `Layer.cpp`) are not ported.
* **Effects**: fade/crossfade/wipe are approximated; the full set of
  dissolve/mosaic/breakup/trvswave effects from `ONScripterLabel_effect.cpp`
  is not implemented.
* **Text layout** is simplified: no full kinsoku/space-break algorithm and no
  exact page/backlog ring; ruby bodies are drawn without the ruby glyphs.
* **Save files** use a Rust-native format (`ONSRUST1`), not the original
  NScripter save format.
* `systemcall save/load` uses slot 0 directly instead of opening the original
  save/load screen; `input`/`yesnobox`/`mesbox` fall back to stdin/defaults.
* CD audio, `--fullscreen`, Windows registry/dll support, LUA, and
  `exec_dll` are not implemented.
* Audio device selection and window scaling are handled by `cpal`/`minifb`
  rather than SDL; fullscreen is window-scaling only.

## Tests

```sh
cargo test
```

Tests cover the archive readers (LZSS/SPB/SAR/NSA/NS2), DirPaths, the script
tokenizer/expression parser, surfaces and image resizing.

## License

GPL-2.0-or-later, matching the original ONScripter-EN source.  See `COPYING`.
