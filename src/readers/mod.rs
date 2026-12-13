//! Archive and file-reader subsystem.
//!
//! This module is the Rust port of ONScripter-EN's `BaseReader`,
//! `DirectReader`, `SarReader` and `NsaReader` classes plus the `DirPaths`
//! search-path helper (which lives in [`crate::dir_paths`]).

pub mod base_reader;
pub mod direct_reader;
pub mod nsa_reader;
pub mod sar_reader;

pub use base_reader::{
    BaseReader, FileInfo, ARCHIVE_TYPE_NONE, ARCHIVE_TYPE_NS2, ARCHIVE_TYPE_NSA, ARCHIVE_TYPE_SAR,
    DELIMITER, LZSS_COMPRESSION, MAX_ERRBUF_LEN, MAX_FILE_NAME_LENGTH, NO_COMPRESSION,
    SPB_COMPRESSION,
};
pub use direct_reader::DirectReader;
pub use nsa_reader::NsaReader;
pub use sar_reader::SarReader;
