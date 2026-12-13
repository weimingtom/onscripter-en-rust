//! Reader for files stored directly in a game directory.
//!
//! Port of `DirectReader.{h,cpp}` from ONScripter-EN. It resolves file names
//! against a [`DirPaths`] search list (case-insensitively when needed),
//! recognises registered compression extensions (SPB by default), and hosts
//! the SPB and LZSS decompressors used by the archive readers.

use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom};
use std::path::PathBuf;

use encoding_rs::SHIFT_JIS;

use super::base_reader::{
    read_keyed_u16, BaseReader, FileInfo, DELIMITER, MAX_FILE_NAME_LENGTH, NO_COMPRESSION,
    SPB_COMPRESSION,
};
use crate::dir_paths::DirPaths;

/// Size of the bit-reader buffer (C++ `READ_LENGTH`).
const READ_LENGTH: usize = 4096;

/// LZSS literal/length bit counts (C++ `EI`, `EJ`, `P`).
const EI: usize = 8;
const EJ: usize = 4;
const P: usize = 1;
/// LZSS window size (C++ `N`).
const N: usize = 1 << EI;
/// LZSS lookahead buffer size (C++ `F`).
const F: usize = (1 << EJ) + P;

/// Upper bound for a decoded SPB image, to reject absurd headers instead of
/// attempting a gigantic allocation.
const MAX_SPB_IMAGE_BYTES: u64 = 512 * 1024 * 1024;
/// Upper bound for a decoded LZSS payload, for the same reason.
const MAX_DECOMPRESSED_BYTES: u64 = 1024 * 1024 * 1024;

/// One entry of the registered compression-type table.
struct RegisteredCompressionType {
    ext: String,
    compression_type: i32,
}

/// Reader for files that are not stored inside an archive.
///
/// The C++ class doubles as the base class of [`SarReader`](super::SarReader),
/// which reuses its path lookup, key table and decompressors; here the SAR /
/// NSA readers own a `DirectReader` and delegate to it.
pub struct DirectReader {
    archive_path: DirPaths,
    key_table: [u8; 256],
    key_table_flag: bool,
    getbit_mask: i32,
    getbit_len: usize,
    getbit_count: usize,
    getbit_buf: u8,
    read_buf: Vec<u8>,
    decomp_buffer: Vec<u8>,
    registered_compression_types: Vec<RegisteredCompressionType>,
}

impl DirectReader {
    /// Creates a reader that searches `path` and uses the identity key table.
    pub fn new(path: DirPaths) -> Self {
        Self::new_with_key(path, None)
    }

    /// Creates a reader with an optional key table.
    ///
    /// The key table is applied to archive headers and to compressed SPB /
    /// LZSS bit streams, mirroring the C++ reader. Passing `None` selects the
    /// identity table.
    pub fn new_with_key(path: DirPaths, key_table: Option<[u8; 256]>) -> Self {
        let key_table_flag = key_table.is_some();
        let mut reader = DirectReader {
            archive_path: path,
            key_table: [0u8; 256],
            key_table_flag,
            getbit_mask: 0,
            getbit_len: 0,
            getbit_count: 0,
            getbit_buf: 0,
            read_buf: vec![0u8; READ_LENGTH],
            decomp_buffer: vec![0u8; N],
            registered_compression_types: Vec::new(),
        };
        match key_table {
            Some(table) => reader.key_table = table,
            None => {
                for (index, slot) in reader.key_table.iter_mut().enumerate() {
                    *slot = index as u8;
                }
            }
        }
        reader.register_compression_type("SPB", SPB_COMPRESSION);
        reader.register_compression_type("JPG", NO_COMPRESSION);
        reader.register_compression_type("GIF", NO_COMPRESSION);
        reader
    }

    /// Returns the directory search list.
    pub fn path_ref(&self) -> &DirPaths {
        &self.archive_path
    }

    /// Returns the directory search list mutably.
    pub fn path_mut(&mut self) -> &mut DirPaths {
        &mut self.archive_path
    }

    /// Returns whether a non-default key table was supplied.
    pub fn has_key_table(&self) -> bool {
        self.key_table_flag
    }

    /// Returns the effective key table.
    pub(crate) fn key_table(&self) -> &[u8; 256] {
        &self.key_table
    }

    /// Resolves `name` against the search path and opens it.
    ///
    /// Both raw name bytes and their Shift-JIS decoding are tried; when no
    /// exact match exists a case-insensitive walk of the directory entries is
    /// performed, like the C++ `fopen` override.
    pub fn open_file(&self, name: &[u8]) -> Option<File> {
        let candidates = name_candidates(name);
        for index in 0..self.archive_path.num_paths() {
            let base = self.archive_path.get_path(index).unwrap_or("");
            for candidate in &candidates {
                let full_path = format!("{base}{candidate}");
                if let Ok(file) = File::open(&full_path) {
                    return Some(file);
                }
            }
        }
        for index in 0..self.archive_path.num_paths() {
            let base = self.archive_path.get_path(index).unwrap_or("");
            for candidate in &candidates {
                if let Some(file) = open_case_insensitive(base, candidate) {
                    return Some(file);
                }
            }
        }
        None
    }

    /// Opens `name` and returns its handle together with resolved metadata.
    ///
    /// Mirrors C++ `getFileHandle`: the compression type is looked up from
    /// the file extension, and SPB files report their decompressed length.
    /// The C++ code ignores names shorter than three bytes when computing
    /// metadata; the same quirk is preserved here.
    pub fn get_file_info(&mut self, name: &[u8]) -> Option<(File, FileInfo)> {
        let mut file = self.open_file(name)?;
        let mut info = FileInfo {
            name: name.to_vec(),
            compression_type: NO_COMPRESSION,
            offset: 0,
            length: 0,
            original_length: 0,
        };
        if name.len().min(MAX_FILE_NAME_LENGTH) >= 3 {
            let compression_type = self.get_registered_compression_type(name);
            info.compression_type = compression_type;
            let length = if compression_type == SPB_COMPRESSION {
                self.get_decompressed_file_length(compression_type, &mut file, 0)
            } else {
                match file.seek(SeekFrom::End(0)) {
                    Ok(length) => length,
                    Err(_) => return None,
                }
            };
            info.length = length;
            info.original_length = length;
        }
        Some((file, info))
    }

    /// Reads the file described by `info` into `buffer`.
    ///
    /// Direct files are read verbatim (the C++ `DirectReader::getFile` does
    /// not apply the key table to them); SPB payloads are decoded.
    pub fn read_file_by_info(
        &mut self,
        file: &mut File,
        info: &FileInfo,
        buffer: &mut Vec<u8>,
    ) -> usize {
        if info.compression_type & SPB_COMPRESSION != 0 {
            return self.decode_spb(file, info.offset, buffer);
        }
        if file.seek(SeekFrom::Start(info.offset)).is_err() {
            buffer.clear();
            return 0;
        }
        read_n(file, info.length, buffer)
    }

    /// Converts Shift-JIS bytes to EUC-JP bytes (C++ `convertFromSJISToEUC`).
    pub fn convert_from_sjis_to_euc(src: &[u8]) -> Vec<u8> {
        let mut converted = src.to_vec();
        let mut index = 0usize;
        while index < converted.len() && converted[index] != 0 {
            if converted[index] > 0x80 {
                if index + 1 >= converted.len() {
                    break;
                }
                let mut first = converted[index];
                let second = converted[index + 1];
                first = first.wrapping_sub(if first <= 0x9f { 0x71 } else { 0xb1 });
                first = first.wrapping_mul(2).wrapping_add(1);
                let mut second = second;
                if second > 0x9e {
                    second = second.wrapping_sub(0x7e);
                    first = first.wrapping_add(1);
                } else if second >= 0x80 {
                    second = second.wrapping_sub(0x20);
                } else {
                    second = second.wrapping_sub(0x1f);
                }
                converted[index] = first | 0x80;
                converted[index + 1] = second | 0x80;
                index += 1;
            }
            index += 1;
        }
        converted
    }

    /// Converts Shift-JIS bytes to a UTF-8 string (C++
    /// `convertFromSJISToUTF8`).
    pub fn convert_from_sjis_to_utf8(src: &[u8]) -> String {
        let (decoded, _, _) = SHIFT_JIS.decode(src);
        decoded.into_owned()
    }

    /// Returns the registered compression type for `file_name`'s extension,
    /// or [`NO_COMPRESSION`].
    pub fn get_registered_compression_type(&self, file_name: &[u8]) -> i32 {
        let dot = match file_name.iter().rposition(|&byte| byte == b'.') {
            Some(position) => position,
            None => return NO_COMPRESSION,
        };
        let extension: Vec<u8> = file_name[dot + 1..]
            .iter()
            .take(MAX_FILE_NAME_LENGTH - 1)
            .map(|byte| byte.to_ascii_uppercase())
            .collect();
        if extension.is_empty() {
            return NO_COMPRESSION;
        }
        for registered in &self.registered_compression_types {
            if registered.ext.as_bytes() == extension.as_slice() {
                return registered.compression_type;
            }
        }
        NO_COMPRESSION
    }

    /// Applies the key table to already-read bytes (C++ `getFileSub` does this
    /// for uncompressed archive members).
    pub(crate) fn decrypt_bytes(&self, buffer: &mut [u8]) {
        for byte in buffer.iter_mut() {
            *byte = self.key_table[*byte as usize];
        }
    }

    fn reset_bits(&mut self) {
        self.getbit_mask = 0;
        self.getbit_len = 0;
        self.getbit_count = 0;
        self.getbit_buf = 0;
    }

    /// Reads `n` bits (C++ `getbit`). Returns `None` on EOF.
    fn getbit<R: Read>(&mut self, file: &mut R, n: usize) -> Option<i32> {
        let mut value: i32 = 0;
        for _ in 0..n {
            if self.getbit_mask == 0 {
                if self.getbit_len == self.getbit_count {
                    let length = file.read(&mut self.read_buf).ok()?;
                    if length == 0 {
                        return None;
                    }
                    self.getbit_len = length;
                    self.getbit_count = 0;
                }
                let byte = *self.read_buf.get(self.getbit_count)?;
                self.getbit_count += 1;
                self.getbit_buf = self.key_table[byte as usize];
                self.getbit_mask = 128;
            }
            value <<= 1;
            if (self.getbit_buf as i32) & self.getbit_mask != 0 {
                value |= 1;
            }
            self.getbit_mask >>= 1;
        }
        Some(value)
    }

    /// Decodes an SPB compressed image into a BMP byte stream (C++
    /// `decodeSPB`) and returns the BMP size, or 0 on malformed input.
    pub fn decode_spb<R: Read + Seek>(
        &mut self,
        file: &mut R,
        offset: u64,
        buffer: &mut Vec<u8>,
    ) -> usize {
        self.reset_bits();
        buffer.clear();
        if file.seek(SeekFrom::Start(offset)).is_err() {
            return 0;
        }
        let width = match read_keyed_u16(file, &self.key_table) {
            Ok(value) => value as u64,
            Err(_) => return 0,
        };
        let height = match read_keyed_u16(file, &self.key_table) {
            Ok(value) => value as u64,
            Err(_) => return 0,
        };

        let width_pad = (4 - (width * 3) % 4) % 4;
        let total_size = match (width * 3)
            .checked_add(width_pad)
            .and_then(|stride| stride.checked_mul(height))
            .and_then(|body| body.checked_add(54))
        {
            Some(size) if size > 0 && size <= MAX_SPB_IMAGE_BYTES => size,
            _ => return 0,
        };
        let decompressed_size = match (width * height).checked_add(4) {
            Some(size) if size <= MAX_SPB_IMAGE_BYTES => size as usize,
            _ => return 0,
        };
        if self.decomp_buffer.len() < decompressed_size {
            self.decomp_buffer.resize(decompressed_size, 0);
        }

        let total_size = total_size as usize;
        buffer.resize(total_size, 0);

        // BMP header, exactly as written by the C++ decoder.
        buffer[0] = b'B';
        buffer[1] = b'M';
        buffer[2..6].copy_from_slice(&(total_size as u32).to_le_bytes());
        buffer[10] = 54;
        buffer[14] = 40;
        buffer[18..20].copy_from_slice(&(width as u16).to_le_bytes());
        buffer[22..24].copy_from_slice(&(height as u16).to_le_bytes());
        buffer[26] = 1;
        buffer[28] = 24;
        // Faithful to the C++ code, only the low byte of the body size is
        // stored here.
        buffer[34] = (total_size - 54) as u8;

        let pixel_count = (width * height) as usize;
        let stride = (width * 3 + width_pad) as usize;
        for channel in 0..3usize {
            let mut count = 0usize;
            let mut current: i32 = match self.getbit(file, 8) {
                Some(value) => value,
                None => {
                    buffer.clear();
                    return 0;
                }
            };
            if let Some(slot) = self.decomp_buffer.get_mut(count) {
                *slot = current as u8;
            }
            count += 1;

            while count < pixel_count {
                let n = match self.getbit(file, 3) {
                    Some(value) => value as usize,
                    None => {
                        buffer.clear();
                        return 0;
                    }
                };
                if n == 0 {
                    let value = current as u8;
                    for _ in 0..4 {
                        if let Some(slot) = self.decomp_buffer.get_mut(count) {
                            *slot = value;
                        }
                        count += 1;
                    }
                    continue;
                }
                let m = if n == 7 {
                    match self.getbit(file, 1) {
                        Some(value) => value as usize + 1,
                        None => {
                            buffer.clear();
                            return 0;
                        }
                    }
                } else {
                    n + 2
                };
                for _ in 0..4 {
                    if m == 8 {
                        current = match self.getbit(file, 8) {
                            Some(value) => value,
                            None => {
                                buffer.clear();
                                return 0;
                            }
                        };
                    } else {
                        let k = match self.getbit(file, m) {
                            Some(value) => value,
                            None => {
                                buffer.clear();
                                return 0;
                            }
                        };
                        if k & 1 != 0 {
                            current = current.wrapping_add((k >> 1) + 1);
                        } else {
                            current = current.wrapping_sub(k >> 1);
                        }
                    }
                    if let Some(slot) = self.decomp_buffer.get_mut(count) {
                        *slot = current as u8;
                    }
                    count += 1;
                }
            }

            // Interleave the channel into the bottom-up BMP pixel data. Rows
            // are written in alternating direction, but the decoded channel
            // data is always consumed in raster order.
            let mut source_index = 0usize;
            for row in 0..height as usize {
                let row_start = 54 + stride * (height as usize - 1 - row) + channel;
                if row & 1 != 0 {
                    for column in 0..width as usize {
                        let index = row_start + 3 * (width as usize - 1 - column);
                        if let (Some(destination), Some(source)) =
                            (buffer.get_mut(index), self.decomp_buffer.get(source_index))
                        {
                            *destination = *source;
                        }
                        source_index += 1;
                    }
                } else {
                    for column in 0..width as usize {
                        let index = row_start + 3 * column;
                        if let (Some(destination), Some(source)) =
                            (buffer.get_mut(index), self.decomp_buffer.get(source_index))
                        {
                            *destination = *source;
                        }
                        source_index += 1;
                    }
                }
            }
        }

        total_size
    }

    /// Returns the decompressed length of an SPB payload (C++
    /// `getDecompressedFileLength`); 0 for other compression types or on
    /// malformed input.
    pub fn get_decompressed_file_length<R: Read + Seek>(
        &mut self,
        compression_type: i32,
        file: &mut R,
        offset: u64,
    ) -> u64 {
        if compression_type != SPB_COMPRESSION {
            return 0;
        }
        if file.seek(SeekFrom::Start(offset)).is_err() {
            return 0;
        }
        let width = match read_keyed_u16(file, &self.key_table) {
            Ok(value) => value as u64,
            Err(_) => return 0,
        };
        let height = match read_keyed_u16(file, &self.key_table) {
            Ok(value) => value as u64,
            Err(_) => return 0,
        };
        let width_pad = (4 - (width * 3) % 4) % 4;
        (width * 3)
            .checked_add(width_pad)
            .and_then(|stride| stride.checked_mul(height))
            .and_then(|body| body.checked_add(54))
            .unwrap_or(0)
    }

    /// Decodes an LZSS compressed payload (C++ `decodeLZSS`).
    ///
    /// `original_length` is the expected uncompressed size; decoding stops
    /// once that many bytes have been produced.
    pub fn decode_lzss<R: Read + Seek>(
        &mut self,
        file: &mut R,
        offset: u64,
        original_length: u64,
        buffer: &mut Vec<u8>,
    ) -> usize {
        self.reset_bits();
        buffer.clear();
        if original_length > MAX_DECOMPRESSED_BYTES {
            return 0;
        }
        if file.seek(SeekFrom::Start(offset)).is_err() {
            return 0;
        }
        let total_length = original_length as usize;

        self.decomp_buffer.clear();
        self.decomp_buffer.resize(N, 0);
        let mut write_index = N - F;

        while buffer.len() < total_length {
            match self.getbit(file, 1) {
                None => break,
                Some(1) => {
                    let byte = match self.getbit(file, 8) {
                        Some(value) => value as u8,
                        None => break,
                    };
                    buffer.push(byte);
                    self.decomp_buffer[write_index] = byte;
                    write_index = (write_index + 1) & (N - 1);
                }
                Some(_) => {
                    let source = match self.getbit(file, EI) {
                        Some(value) => value as usize,
                        None => break,
                    };
                    let length = match self.getbit(file, EJ) {
                        Some(value) => value as usize,
                        None => break,
                    };
                    for step in 0..=length + 1 {
                        if buffer.len() >= total_length {
                            break;
                        }
                        let byte = self.decomp_buffer[(source + step) & (N - 1)];
                        buffer.push(byte);
                        self.decomp_buffer[write_index] = byte;
                        write_index = (write_index + 1) & (N - 1);
                    }
                }
            }
        }

        buffer.len()
    }
}

impl BaseReader for DirectReader {
    fn open(&mut self, _name: Option<&str>) -> Result<(), String> {
        Ok(())
    }

    fn close(&mut self) {}

    fn archive_name(&self) -> &str {
        "direct"
    }

    fn num_files(&self) -> usize {
        0
    }

    fn register_compression_type(&mut self, ext: &str, compression_type: i32) {
        self.registered_compression_types
            .push(RegisteredCompressionType {
                ext: ext.to_ascii_uppercase(),
                compression_type,
            });
    }

    fn file_by_index(&self, _index: usize) -> Option<FileInfo> {
        None
    }

    fn file_length(&mut self, name: &[u8]) -> u64 {
        match self.get_file_info(name) {
            Some((_, info)) => info.length,
            None => 0,
        }
    }

    fn get_file(&mut self, name: &[u8], buffer: &mut Vec<u8>) -> usize {
        match self.get_file_info(name) {
            Some((mut file, info)) => self.read_file_by_info(&mut file, &info, buffer),
            None => {
                buffer.clear();
                0
            }
        }
    }
}

/// Reads up to `length` bytes from `file`, appending them to `buffer`.
pub(crate) fn read_n<R: Read>(file: &mut R, length: u64, buffer: &mut Vec<u8>) -> usize {
    buffer.clear();
    let mut remaining = length;
    let mut chunk = [0u8; 4096];
    while remaining > 0 {
        let wanted = remaining.min(chunk.len() as u64) as usize;
        match file.read(&mut chunk[..wanted]) {
            Ok(0) => break,
            Ok(read) => {
                buffer.extend_from_slice(&chunk[..read]);
                remaining -= read as u64;
            }
            Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(_) => break,
        }
    }
    buffer.len()
}

/// Builds the textual candidate names for raw file-name bytes.
fn name_candidates(name: &[u8]) -> Vec<String> {
    let mut candidates: Vec<String> = Vec::new();
    if let Ok(text) = std::str::from_utf8(name) {
        candidates.push(normalize_separators(text));
    }
    let shift_jis = normalize_separators(&DirectReader::convert_from_sjis_to_utf8(name));
    if !candidates.contains(&shift_jis) {
        candidates.push(shift_jis);
    }
    #[cfg(unix)]
    {
        let euc = DirectReader::convert_from_sjis_to_euc(name);
        if let Ok(text) = std::str::from_utf8(&euc) {
            let text = normalize_separators(text);
            if !candidates.contains(&text) {
                candidates.push(text);
            }
        }
    }
    candidates
}

fn normalize_separators(text: &str) -> String {
    text.chars()
        .map(|character| {
            if character == '/' || character == '\\' {
                DELIMITER
            } else {
                character
            }
        })
        .collect()
}

/// Case-insensitive directory walk equivalent to the C++ `fopen` fallback.
fn open_case_insensitive(base: &str, relative: &str) -> Option<File> {
    let mut current = if base.is_empty() {
        PathBuf::from(".")
    } else {
        PathBuf::from(base)
    };
    for component in relative.split(DELIMITER) {
        if component.is_empty() || component == "." {
            continue;
        }
        if component == ".." {
            current.push("..");
            continue;
        }
        let entries = fs::read_dir(&current).ok()?;
        let mut found = None;
        for entry in entries.flatten() {
            let file_name = entry.file_name();
            let file_name = file_name.to_string_lossy();
            if file_name == component || file_name.eq_ignore_ascii_case(component) {
                found = Some(entry.path());
                break;
            }
        }
        current = found?;
    }
    File::open(&current).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    /// Packs bits the way the SPB / LZSS streams expect them (MSB first).
    struct BitWriter {
        bits: Vec<bool>,
    }

    impl BitWriter {
        fn new() -> Self {
            BitWriter { bits: Vec::new() }
        }

        fn put(&mut self, value: u32, count: usize) {
            for shift in (0..count).rev() {
                self.bits.push((value >> shift) & 1 == 1);
            }
        }

        fn finish(self) -> Vec<u8> {
            let mut bytes = Vec::new();
            for chunk in self.bits.chunks(8) {
                let mut byte = 0u8;
                for (index, bit) in chunk.iter().enumerate() {
                    if *bit {
                        byte |= 1 << (7 - index);
                    }
                }
                bytes.push(byte);
            }
            bytes
        }
    }

    fn reader() -> DirectReader {
        DirectReader::new(DirPaths::new(None))
    }

    #[test]
    fn lzss_decodes_literals() {
        let mut writer = BitWriter::new();
        writer.put(1, 1);
        writer.put(u32::from(b'A'), 8);
        writer.put(1, 1);
        writer.put(u32::from(b'B'), 8);
        let data = writer.finish();

        let mut cursor = Cursor::new(data);
        let mut output = Vec::new();
        let written = reader().decode_lzss(&mut cursor, 0, 2, &mut output);
        assert_eq!(written, 2);
        assert_eq!(output, b"AB".to_vec());
    }

    #[test]
    fn lzss_decodes_back_reference() {
        let mut writer = BitWriter::new();
        writer.put(1, 1);
        writer.put(u32::from(b'X'), 8);
        // Copy from the window slot that received the literal; the copy
        // overlaps itself, producing "XXX".
        writer.put(0, 1);
        writer.put((N - F) as u32, EI);
        writer.put(0, EJ);
        let data = writer.finish();

        let mut cursor = Cursor::new(data);
        let mut output = Vec::new();
        let written = reader().decode_lzss(&mut cursor, 0, 3, &mut output);
        assert_eq!(written, 3);
        assert_eq!(output, b"XXX".to_vec());
    }

    #[test]
    fn spb_decodes_one_pixel_image() {
        // 1x1 SPB image: width/height are keyed big-endian shorts, followed by
        // one byte per channel and no run-length data.
        let data = vec![0x00, 0x01, 0x00, 0x01, 0x11, 0x22, 0x33];
        let mut cursor = Cursor::new(data);

        let mut length_cursor = Cursor::new(vec![0x00, 0x01, 0x00, 0x01]);
        assert_eq!(
            reader().get_decompressed_file_length(SPB_COMPRESSION, &mut length_cursor, 0),
            58
        );

        let mut output = Vec::new();
        let written = reader().decode_spb(&mut cursor, 0, &mut output);
        assert_eq!(written, 58);
        assert_eq!(output.len(), 58);
        assert_eq!(output[0], b'B');
        assert_eq!(output[1], b'M');
        assert_eq!(
            u32::from_le_bytes([output[2], output[3], output[4], output[5]]),
            58
        );
        assert_eq!(output[10], 54);
        assert_eq!(output[14], 40);
        assert_eq!(u16::from_le_bytes([output[18], output[19]]), 1);
        assert_eq!(u16::from_le_bytes([output[22], output[23]]), 1);
        assert_eq!(output[26], 1);
        assert_eq!(output[28], 24);
        assert_eq!(output[54], 0x11);
        assert_eq!(output[55], 0x22);
        assert_eq!(output[56], 0x33);
        assert_eq!(output[57], 0);
    }

    #[test]
    fn spb_decodes_two_by_two_image_with_padding() {
        // 2x2 SPB image. Each channel stores one initial sample followed by a
        // run of four equal samples (the decoder allows runs to overshoot the
        // pixel count by up to three bytes).
        let mut writer = BitWriter::new();
        for value in [0x10u32, 0x20, 0x30] {
            writer.put(value, 8);
            writer.put(0, 3);
        }
        let mut data = vec![0x00, 0x02, 0x00, 0x02];
        data.extend_from_slice(&writer.finish());
        let mut cursor = Cursor::new(data);

        let mut output = Vec::new();
        let written = reader().decode_spb(&mut cursor, 0, &mut output);
        // stride = 2 * 3 + 2 (padding) = 8, total = 54 + 8 * 2 = 70.
        assert_eq!(written, 70);
        assert_eq!(output.len(), 70);
        assert_eq!(
            u32::from_le_bytes([output[2], output[3], output[4], output[5]]),
            70
        );
        assert_eq!(u16::from_le_bytes([output[18], output[19]]), 2);
        assert_eq!(u16::from_le_bytes([output[22], output[23]]), 2);

        // BMP rows are stored bottom-up and written in alternating direction.
        for (channel, value) in [0x10u8, 0x20, 0x30].iter().enumerate() {
            assert_eq!(output[54 + channel], *value); // bottom row, left
            assert_eq!(output[57 + channel], *value); // bottom row, right
            assert_eq!(output[62 + channel], *value); // top row, left
            assert_eq!(output[65 + channel], *value); // top row, right
        }
        // Row padding is zero.
        assert_eq!(output[60], 0);
        assert_eq!(output[61], 0);
        assert_eq!(output[68], 0);
        assert_eq!(output[69], 0);
    }
}
