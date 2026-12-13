//! A Rust port of ONScripter-EN 2.5, the English fork of the ONScripter
//! visual-novel engine.
//!
//! The crate mirrors the C++ source layout:
//!
//! * archive readers (`readers`)
//! * script tokenizer (`script_handler`) and command parser (`engine::commands`)
//! * image storage (`animation_info`), effects (`engine::effects`) and the
//!   software pixel buffer (`surface`)
//! * text layout (`font_info`, `font`, `engine::text`)
//! * engine core (`engine`)
//! * platform glue: window/input (`platform::window`), audio
//!   (`platform::audio`) and TrueType rasterisation (`font`)
//!
//! See `README.md` for the mapping to the original files and for known
//! limitations.

#![allow(clippy::too_many_arguments)]
#![allow(clippy::needless_range_loop)]

pub mod animation_info;
pub mod cli;
pub mod dir_paths;
pub mod dirty_rect;
pub mod engine;
pub mod font;
pub mod font_info;
pub mod input;
pub mod math;
pub mod platform;
pub mod readers;
pub mod resize_image;
pub mod script_handler;
pub mod surface;
