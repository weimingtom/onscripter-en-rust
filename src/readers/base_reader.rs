//! Base definitions shared by every file / archive reader.
//!
//! Port of `BaseReader.h` from ONScripter-EN. The C++ abstract class becomes
//! the [`BaseReader`] trait, and the C++ `FileInfo` record becomes
//! [`FileInfo`]. The small key-table reading helpers mirror `DirectReader`'s
//! `readChar` / `readShort` / `readLong`.

use std::io::{self, Read};
use std::path::MAIN_SEPARATOR;

use encoding_rs::SHIFT_JIS;

/// Native path component separator (`\` on Windows, `/` elsewhere).
pub const DELIMITER: char = MAIN_SEPARATOR;

/// File is stored without compression.
pub const NO_COMPRESSION: i32 = 0;
/// File is a "SPB" compressed BMP image.
pub const SPB_COMPRESSION: i32 = 1;
/// File is LZSS compressed (used by NSA archives).
pub const LZSS_COMPRESSION: i32 = 2;

/// No archive container ("direct" file access).
pub const ARCHIVE_TYPE_NONE: i32 = 0;
/// SAR archive container.
pub const ARCHIVE_TYPE_SAR: i32 = 1;
/// NSA archive container.
pub const ARCHIVE_TYPE_NSA: i32 = 2;
/// NS2 archive container (new format since NScr2.91, extension `.ns2`).
pub const ARCHIVE_TYPE_NS2: i32 = 3;

/// Maximum length of an archive member name in bytes (`MAX_FILE_NAME_LENGTH`).
pub const MAX_FILE_NAME_LENGTH: usize = 256;

/// Maximum length of an error message buffer (`MAX_ERRBUF_LEN`).
pub const MAX_ERRBUF_LEN: usize = 512;

/// Metadata describing one file inside an archive, or one directly
/// accessible file.
#[derive(Clone, Debug, Default)]
pub struct FileInfo {
    /// Raw member name bytes as stored in the archive (usually Shift-JIS or
    /// plain ASCII), without a trailing NUL.
    pub name: Vec<u8>,
    /// Compression type: [`NO_COMPRESSION`], [`SPB_COMPRESSION`] or
    /// [`LZSS_COMPRESSION`].
    pub compression_type: i32,
    /// Byte offset of the (possibly compressed) payload.
    pub offset: u64,
    /// Stored byte length of the payload.
    pub length: u64,
    /// Uncompressed byte length; 0 means it still has to be determined.
    pub original_length: u64,
}

/// Common interface implemented by all readers.
///
/// Mirrors the virtual methods of the C++ `BaseReader` class. Errors are
/// reported as `Err(String)` instead of by exiting the process.
pub trait BaseReader {
    /// Opens an archive. `None` lets the reader choose a default archive (see
    /// the individual implementations).
    fn open(&mut self, name: Option<&str>) -> Result<(), String>;

    /// Closes every archive held by this reader.
    fn close(&mut self);

    /// Returns the archive type name: `"direct"`, `"sar"` or `"nsa"`.
    fn archive_name(&self) -> &str;

    /// Returns the total number of indexed archive members.
    fn num_files(&self) -> usize;

    /// Registers a compression type for files with the given extension.
    fn register_compression_type(&mut self, ext: &str, compression_type: i32);

    /// Returns metadata for archive member number `index`.
    fn file_by_index(&self, index: usize) -> Option<FileInfo>;

    /// Returns the (uncompressed) length of `name`, or 0 when it is not
    /// found.
    fn file_length(&mut self, name: &[u8]) -> u64;

    /// Reads `name` into `buffer` and returns the number of bytes written
    /// (0 when the file is not found).
    fn get_file(&mut self, name: &[u8], buffer: &mut Vec<u8>) -> usize;
}

/// Reads one key-table scrambled byte (C++ `readChar`).
pub(crate) fn read_keyed_u8<R: Read>(file: &mut R, key_table: &[u8; 256]) -> io::Result<u8> {
    let mut byte = [0u8; 1];
    file.read_exact(&mut byte)?;
    Ok(key_table[byte[0] as usize])
}

/// Reads a key-table scrambled big-endian 16-bit value (C++ `readShort`).
pub(crate) fn read_keyed_u16<R: Read>(file: &mut R, key_table: &[u8; 256]) -> io::Result<u16> {
    let mut bytes = [0u8; 2];
    file.read_exact(&mut bytes)?;
    Ok(((key_table[bytes[0] as usize] as u16) << 8) | (key_table[bytes[1] as usize] as u16))
}

/// Reads a key-table scrambled big-endian 32-bit value (C++ `readLong`).
pub(crate) fn read_keyed_u32<R: Read>(file: &mut R, key_table: &[u8; 256]) -> io::Result<u32> {
    let mut bytes = [0u8; 4];
    file.read_exact(&mut bytes)?;
    Ok(((key_table[bytes[0] as usize] as u32) << 24)
        | ((key_table[bytes[1] as usize] as u32) << 16)
        | ((key_table[bytes[2] as usize] as u32) << 8)
        | (key_table[bytes[3] as usize] as u32))
}

/// Reads a key-table scrambled 32-bit value that is byte-swapped relative to
/// [`read_keyed_u32`] (C++ `swapLong(readLong(...))`, used by NS2 headers).
pub(crate) fn read_keyed_u32_le<R: Read>(file: &mut R, key_table: &[u8; 256]) -> io::Result<u32> {
    let mut bytes = [0u8; 4];
    file.read_exact(&mut bytes)?;
    Ok((key_table[bytes[0] as usize] as u32)
        | ((key_table[bytes[1] as usize] as u32) << 8)
        | ((key_table[bytes[2] as usize] as u32) << 16)
        | ((key_table[bytes[3] as usize] as u32) << 24))
}

/// Returns the usable prefix of a raw member name: it ends at the first NUL
/// and is truncated to [`MAX_FILE_NAME_LENGTH`].
fn name_prefix(name: &[u8]) -> &[u8] {
    let end = name
        .iter()
        .position(|&byte| byte == 0)
        .unwrap_or(name.len())
        .min(MAX_FILE_NAME_LENGTH);
    &name[..end]
}

/// Normalises an archive member name the way the C++ byte-wise lookups do:
/// ASCII letters are upper-cased and `/` becomes `\`.
///
/// Note that this byte-wise case folding corrupts the trailing byte of a
/// Shift-JIS character that happens to fall in the ASCII letter range; the
/// Unicode fallback in [`archive_name_matches`] compensates for that by
/// comparing the raw bytes as text.
pub(crate) fn normalize_archive_name(name: &[u8]) -> Vec<u8> {
    name_prefix(name)
        .iter()
        .map(|&byte| match byte {
            b'a'..=b'z' => byte - (b'a' - b'A'),
            b'/' => b'\\',
            _ => byte,
        })
        .collect()
}

/// Normalises separators inside a decoded name.
fn normalize_decoded_name(text: &str) -> String {
    text.chars()
        .map(|character| if character == '/' { '\\' } else { character })
        .collect()
}

/// Returns the possible textual interpretations of raw name bytes: valid
/// UTF-8 as-is, plus the Shift-JIS decoding used by the original engine.
fn name_variants(bytes: &[u8]) -> Vec<String> {
    let mut variants = Vec::new();
    if let Ok(text) = std::str::from_utf8(bytes) {
        variants.push(normalize_decoded_name(text));
    }
    let (decoded, _, _) = SHIFT_JIS.decode(bytes);
    let decoded = normalize_decoded_name(&decoded);
    if !variants.contains(&decoded) {
        variants.push(decoded);
    }
    variants
}

fn eq_case_insensitive(left: &str, right: &str) -> bool {
    left.to_lowercase() == right.to_lowercase()
}

/// Compares an archive member name with a wanted name.
///
/// Byte comparison is done after normalisation (upper-case ASCII, `\`
/// separators); when that fails both sides are decoded as UTF-8 and as
/// Shift-JIS and compared case-insensitively, so callers may pass either
/// Shift-JIS bytes or UTF-8 text.
pub(crate) fn archive_name_matches(stored: &[u8], wanted: &[u8]) -> bool {
    let stored = name_prefix(stored);
    let wanted = name_prefix(wanted);
    if normalize_archive_name(stored) == normalize_archive_name(wanted) {
        return true;
    }
    let stored_variants = name_variants(stored);
    let wanted_variants = name_variants(wanted);
    stored_variants.iter().any(|stored| {
        wanted_variants
            .iter()
            .any(|wanted| eq_case_insensitive(stored, wanted))
    })
}

/// Returns the index of `name` within `files`, if present.
pub(crate) fn lookup_file(files: &[FileInfo], name: &[u8]) -> Option<usize> {
    files
        .iter()
        .position(|info| archive_name_matches(&info.name, name))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn info(name: &[u8]) -> FileInfo {
        FileInfo {
            name: name.to_vec(),
            ..FileInfo::default()
        }
    }

    #[test]
    fn normalizes_names() {
        assert_eq!(
            normalize_archive_name(b"foo/bar.bmp"),
            b"FOO\\BAR.BMP".to_vec()
        );
        assert_eq!(normalize_archive_name(b"abc\0def"), b"ABC".to_vec());
    }

    #[test]
    fn matches_ascii_case_insensitively() {
        let files = vec![info(b"IMAGE\\BG.BMP"), info(b"SCRIPT.TXT")];
        assert_eq!(lookup_file(&files, b"image/bg.bmp"), Some(0));
        assert_eq!(lookup_file(&files, b"Script.Txt"), Some(1));
        assert_eq!(lookup_file(&files, b"missing"), None);
    }

    #[test]
    fn matches_shift_jis_and_utf8_callers() {
        // "テスト" in Shift-JIS and in UTF-8.
        let sjis = [0x83, 0x65, 0x83, 0x58, 0x83, 0x67];
        let utf8 = "テスト".as_bytes().to_vec();
        let files = vec![info(&sjis)];
        assert_eq!(lookup_file(&files, &sjis), Some(0));
        assert_eq!(lookup_file(&files, &utf8), Some(0));
    }

    #[test]
    fn keyed_readers_apply_key_table() {
        let mut key_table = [0u8; 256];
        for (index, slot) in key_table.iter_mut().enumerate() {
            *slot = index as u8;
        }
        key_table[0x12] = 0xab;
        let data = [0x12u8, 0x34, 0x56, 0x78];
        let mut cursor = std::io::Cursor::new(data);
        assert_eq!(read_keyed_u8(&mut cursor, &key_table).unwrap(), 0xab);
        cursor.set_position(0);
        assert_eq!(read_keyed_u16(&mut cursor, &key_table).unwrap(), 0xab34);
        cursor.set_position(0);
        assert_eq!(read_keyed_u32(&mut cursor, &key_table).unwrap(), 0xab345678);
        cursor.set_position(0);
        assert_eq!(
            read_keyed_u32_le(&mut cursor, &key_table).unwrap(),
            0x785634ab
        );
    }
}
