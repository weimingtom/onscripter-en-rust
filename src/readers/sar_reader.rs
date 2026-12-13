//! Reader for SAR, NSA and NS2 archives.
//!
//! Port of `SarReader.{h,cpp}` from ONScripter-EN. A `SarReader` keeps a list
//! of opened archives and searches them in insertion order after trying the
//! game directory itself (the C++ class inherits that fallback from
//! [`DirectReader`]).
//!
//! SAR and NSA headers share the same layout (`u16` member count, `u32` base
//! offset, then NUL-terminated names); NSA additionally stores a compression
//! byte and the uncompressed length of every member. NS2 headers start with a
//! byte-swapped `u32` base offset, quote-delimited names and byte-swapped
//! `u32` lengths, with no compression.

use std::fs::File;
use std::io::{Seek, SeekFrom};

use super::base_reader::{
    lookup_file, read_keyed_u16, read_keyed_u32, read_keyed_u32_le, read_keyed_u8, BaseReader,
    FileInfo, ARCHIVE_TYPE_NS2, ARCHIVE_TYPE_NSA, ARCHIVE_TYPE_SAR, LZSS_COMPRESSION,
    MAX_FILE_NAME_LENGTH, NO_COMPRESSION, SPB_COMPRESSION,
};
use super::direct_reader::{read_n, DirectReader};
use crate::dir_paths::DirPaths;

/// One opened archive: its file handle, resolved path, member table and data
/// base offset.
pub(crate) struct Archive {
    pub(crate) file: File,
    pub(crate) file_name: String,
    pub(crate) files: Vec<FileInfo>,
    pub(crate) base_offset: u64,
}

/// Reader for SAR archives, with direct-file and compression support.
pub struct SarReader {
    direct: DirectReader,
    archives: Vec<Archive>,
}

impl SarReader {
    /// Creates a reader that searches `path` and uses the identity key table.
    pub fn new(path: DirPaths) -> Self {
        Self::new_with_key(path, None)
    }

    /// Creates a reader with an optional key table.
    pub fn new_with_key(path: DirPaths, key_table: Option<[u8; 256]>) -> Self {
        SarReader {
            direct: DirectReader::new_with_key(path, key_table),
            archives: Vec::new(),
        }
    }

    /// Returns the underlying direct-file reader.
    pub fn direct(&self) -> &DirectReader {
        &self.direct
    }

    /// Returns the underlying direct-file reader mutably.
    pub fn direct_mut(&mut self) -> &mut DirectReader {
        &mut self.direct
    }

    /// Returns the directory search list used for archive and file lookups.
    pub fn path_ref(&self) -> &DirPaths {
        self.direct.path_ref()
    }

    /// Returns the directory search list mutably.
    pub fn path_mut(&mut self) -> &mut DirPaths {
        self.direct.path_mut()
    }

    /// Returns the resolved paths of the archives that are currently open.
    pub fn archive_file_names(&self) -> Vec<&str> {
        self.archives
            .iter()
            .map(|archive| archive.file_name.as_str())
            .collect()
    }

    /// Returns the data base offset of every archive that is currently open.
    pub fn archive_base_offsets(&self) -> Vec<u64> {
        self.archives
            .iter()
            .map(|archive| archive.base_offset)
            .collect()
    }

    fn open_archive(&mut self, name: &str, archive_type: i32) -> Result<(), String> {
        let file = self
            .direct
            .open_file(name.as_bytes())
            .ok_or_else(|| format!("can't open archive file '{name}'"))?;
        let archive = read_archive(&self.direct, file, name.to_string(), archive_type, 0)?;
        self.archives.push(archive);
        Ok(())
    }
}

impl BaseReader for SarReader {
    /// Opens an archive.
    ///
    /// `Some(name)` parses that file as a SAR archive (the C++ behaviour).
    /// `None` uses this reader's own search path and tries `arc.sar`,
    /// `arc.nsa` and `arc.ns2` in that order, selecting the matching format
    /// from the file name.
    fn open(&mut self, name: Option<&str>) -> Result<(), String> {
        match name {
            Some(name) => self.open_archive(name, ARCHIVE_TYPE_SAR),
            None => {
                let candidates = [
                    ("arc.sar", ARCHIVE_TYPE_SAR),
                    ("arc.nsa", ARCHIVE_TYPE_NSA),
                    ("arc.ns2", ARCHIVE_TYPE_NS2),
                ];
                let mut last_error = None;
                for (archive_name, archive_type) in candidates {
                    match self.open_archive(archive_name, archive_type) {
                        Ok(()) => return Ok(()),
                        Err(error) => last_error = Some(error),
                    }
                }
                Err(last_error.unwrap_or_else(|| "can't open archive file".to_string()))
            }
        }
    }

    fn close(&mut self) {
        self.archives.clear();
    }

    fn archive_name(&self) -> &str {
        "sar"
    }

    fn num_files(&self) -> usize {
        self.archives
            .iter()
            .map(|archive| archive.files.len())
            .sum()
    }

    fn register_compression_type(&mut self, ext: &str, compression_type: i32) {
        self.direct.register_compression_type(ext, compression_type);
    }

    fn file_by_index(&self, mut index: usize) -> Option<FileInfo> {
        for archive in &self.archives {
            if index < archive.files.len() {
                return archive.files.get(index).cloned();
            }
            index -= archive.files.len();
        }
        None
    }

    fn file_length(&mut self, name: &[u8]) -> u64 {
        let direct_length = BaseReader::file_length(&mut self.direct, name);
        if direct_length != 0 {
            return direct_length;
        }
        let SarReader { direct, archives } = self;
        for archive in archives.iter_mut() {
            let length = file_length_sub(direct, archive, name);
            if length != 0 {
                return length;
            }
        }
        0
    }

    fn get_file(&mut self, name: &[u8], buffer: &mut Vec<u8>) -> usize {
        let direct_length = BaseReader::get_file(&mut self.direct, name, buffer);
        if direct_length != 0 {
            return direct_length;
        }
        let SarReader { direct, archives } = self;
        for archive in archives.iter_mut() {
            let length = get_file_sub(direct, archive, name, buffer);
            if length != 0 {
                return length;
            }
        }
        buffer.clear();
        0
    }
}

/// Parses an archive header and returns the resulting [`Archive`].
///
/// `offset` skips that many padding bytes at the start of the file (the NSA
/// `nsa_offset` option).
pub(crate) fn read_archive(
    direct: &DirectReader,
    mut file: File,
    file_name: String,
    archive_type: i32,
    offset: i32,
) -> Result<Archive, String> {
    let offset = u64::try_from(offset)
        .map_err(|_| format!("archive offset must not be negative for '{file_name}'"))?;
    let file_length = file
        .seek(SeekFrom::End(0))
        .map_err(|error| format!("can't seek archive '{file_name}': {error}"))?;
    if offset > file_length {
        return Err(format!(
            "archive offset {offset} is beyond the end of '{file_name}'"
        ));
    }
    if let Err(error) = file.seek(SeekFrom::Start(offset)) {
        return Err(format!("can't seek archive '{file_name}': {error}"));
    }
    let key_table = *direct.key_table();
    if archive_type == ARCHIVE_TYPE_NS2 {
        read_ns2_archive(direct, file, file_name, offset, file_length, &key_table)
    } else {
        read_sar_archive(direct, file, file_name, archive_type, offset, &key_table)
    }
}

fn header_read_error(file_name: &str, error: std::io::Error) -> String {
    format!("can't read archive header of '{file_name}': {error}")
}

fn ns2_read_error(file_name: &str, error: std::io::Error) -> String {
    format!("can't read NS2 archive header of '{file_name}': {error}")
}

fn invalid_ns2(file_name: &str) -> String {
    format!("file does not seem to be a valid NS2 archive: '{file_name}'")
}

/// Parses a SAR or NSA header.
fn read_sar_archive(
    direct: &DirectReader,
    mut file: File,
    file_name: String,
    archive_type: i32,
    offset: u64,
    key_table: &[u8; 256],
) -> Result<Archive, String> {
    let num_of_files = read_keyed_u16(&mut file, key_table)
        .map_err(|error| header_read_error(&file_name, error))? as usize;
    let base_offset = read_keyed_u32(&mut file, key_table)
        .map_err(|error| header_read_error(&file_name, error))? as u64
        + offset;

    let mut files = Vec::with_capacity(num_of_files.min(0xffff));
    for _ in 0..num_of_files {
        let mut name = Vec::new();
        loop {
            let byte = read_keyed_u8(&mut file, key_table)
                .map_err(|error| header_read_error(&file_name, error))?;
            if byte == 0 {
                break;
            }
            if name.len() >= MAX_FILE_NAME_LENGTH - 1 {
                return Err(format!("archive member name too long in '{file_name}'"));
            }
            name.push(byte);
        }

        let mut compression_type = if archive_type == ARCHIVE_TYPE_NSA {
            read_keyed_u8(&mut file, key_table)
                .map_err(|error| header_read_error(&file_name, error))? as i32
        } else {
            NO_COMPRESSION
        };
        let member_offset = read_keyed_u32(&mut file, key_table)
            .map_err(|error| header_read_error(&file_name, error))?
            as u64
            + base_offset;
        let length = read_keyed_u32(&mut file, key_table)
            .map_err(|error| header_read_error(&file_name, error))? as u64;
        let mut original_length = if archive_type == ARCHIVE_TYPE_NSA {
            read_keyed_u32(&mut file, key_table)
                .map_err(|error| header_read_error(&file_name, error))? as u64
        } else {
            length
        };

        if compression_type == NO_COMPRESSION {
            compression_type = direct.get_registered_compression_type(&name);
        }
        // The C++ reader postpones determining the decompressed size of SPB
        // members until they are actually needed.
        if compression_type == SPB_COMPRESSION {
            original_length = 0;
        }

        files.push(FileInfo {
            name,
            compression_type,
            offset: member_offset,
            length,
            original_length,
        });
    }

    Ok(Archive {
        file,
        file_name,
        files,
        base_offset,
    })
}

/// Parses an NS2 header.
fn read_ns2_archive(
    direct: &DirectReader,
    mut file: File,
    file_name: String,
    offset: u64,
    file_length: u64,
    key_table: &[u8; 256],
) -> Result<Archive, String> {
    let read_error = |error: std::io::Error| ns2_read_error(&file_name, error);

    let base_offset = read_keyed_u32_le(&mut file, key_table).map_err(read_error)? as u64 + offset;
    if base_offset > file_length {
        return Err(format!(
            "NS2 header offset {base_offset} is beyond the end of '{file_name}'"
        ));
    }

    // First pass: count the members by walking the header.
    let mut num_of_files = 0usize;
    let mut current_offset = offset + 5;
    while current_offset < base_offset {
        // Skip the opening double quote (the C++ code does not validate it in
        // this pass).
        read_keyed_u8(&mut file, key_table).map_err(read_error)?;
        current_offset += 1;
        loop {
            current_offset += 1;
            let byte = read_keyed_u8(&mut file, key_table).map_err(read_error)?;
            if byte == b'"' {
                break;
            }
            if current_offset > base_offset {
                return Err(invalid_ns2(&file_name));
            }
        }
        read_keyed_u32_le(&mut file, key_table).map_err(read_error)?;
        current_offset += 4;
        num_of_files += 1;
    }

    // Second pass: read the member table.
    if let Err(error) = file.seek(SeekFrom::Start(4 + offset)) {
        return Err(format!("can't seek NS2 archive '{file_name}': {error}"));
    }
    let mut files = Vec::with_capacity(num_of_files);
    let mut member_offset = base_offset;
    for _ in 0..num_of_files {
        let byte = read_keyed_u8(&mut file, key_table).map_err(read_error)?;
        if byte != b'"' {
            return Err(invalid_ns2(&file_name));
        }
        let mut name = Vec::new();
        loop {
            let byte = read_keyed_u8(&mut file, key_table).map_err(read_error)?;
            if byte == b'"' {
                break;
            }
            if name.len() >= MAX_FILE_NAME_LENGTH - 1 {
                return Err(format!("archive member name too long in '{file_name}'"));
            }
            name.push(byte);
        }
        let compression_type = direct.get_registered_compression_type(&name);
        let length = read_keyed_u32_le(&mut file, key_table).map_err(read_error)? as u64;
        files.push(FileInfo {
            name,
            compression_type,
            offset: member_offset,
            length,
            original_length: length,
        });
        member_offset = member_offset.saturating_add(length);
    }

    Ok(Archive {
        file,
        file_name,
        files,
        base_offset,
    })
}

/// Returns the (uncompressed) length of `file_name` inside `archive`
/// (C++ `SarReader::getFileLength` / `NsaReader::getFileLengthSub` body).
pub(crate) fn file_length_sub(
    direct: &mut DirectReader,
    archive: &mut Archive,
    file_name: &[u8],
) -> u64 {
    let index = match lookup_file(&archive.files, file_name) {
        Some(index) => index,
        None => return 0,
    };
    let info = &archive.files[index];
    if info.original_length != 0 {
        return info.original_length;
    }
    let mut compression_type = info.compression_type;
    if compression_type == NO_COMPRESSION {
        compression_type = direct.get_registered_compression_type(file_name);
    }
    if compression_type != SPB_COMPRESSION {
        return 0;
    }
    let offset = info.offset;
    let length = direct.get_decompressed_file_length(compression_type, &mut archive.file, offset);
    archive.files[index].original_length = length;
    length
}

/// Reads `file_name` out of `archive` (C++ `SarReader::getFileSub`).
pub(crate) fn get_file_sub(
    direct: &mut DirectReader,
    archive: &mut Archive,
    file_name: &[u8],
    buffer: &mut Vec<u8>,
) -> usize {
    let index = match lookup_file(&archive.files, file_name) {
        Some(index) => index,
        None => {
            buffer.clear();
            return 0;
        }
    };
    let info = &archive.files[index];
    let mut compression_type = info.compression_type;
    if compression_type == NO_COMPRESSION {
        compression_type = direct.get_registered_compression_type(file_name);
    }
    let offset = info.offset;
    let length = info.length;
    let original_length = info.original_length;

    match compression_type {
        LZSS_COMPRESSION => direct.decode_lzss(&mut archive.file, offset, original_length, buffer),
        SPB_COMPRESSION => direct.decode_spb(&mut archive.file, offset, buffer),
        _ => {
            if archive.file.seek(SeekFrom::Start(offset)).is_err() {
                buffer.clear();
                return 0;
            }
            let read = read_n(&mut archive.file, length, buffer);
            direct.decrypt_bytes(buffer);
            read
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::readers::base_reader::BaseReader;
    use std::io::Write;

    fn create_sar(path: &std::path::Path, files: &[(&[u8], &[u8])]) {
        // SAR header: member count, base offset (start of the data), then one
        // record per member: NUL-terminated name, relative offset, length.
        let mut body = Vec::new();
        let mut entries = Vec::new();
        for (name, data) in files {
            entries.extend_from_slice(name);
            entries.push(0);
            entries.extend_from_slice(&(body.len() as u32).to_be_bytes());
            entries.extend_from_slice(&(data.len() as u32).to_be_bytes());
            body.extend_from_slice(data);
        }
        let base_offset = (6 + entries.len()) as u32;

        let mut header = Vec::new();
        header.extend_from_slice(&(files.len() as u16).to_be_bytes());
        header.extend_from_slice(&base_offset.to_be_bytes());
        header.extend_from_slice(&entries);

        let mut file = File::create(path).unwrap();
        file.write_all(&header).unwrap();
        file.write_all(&body).unwrap();
    }

    fn test_dir(name: &str) -> std::path::PathBuf {
        let candidates = [
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("target")
                .join("reader-tests")
                .join(name),
            std::env::temp_dir()
                .join("onscripter-reader-tests")
                .join(name),
        ];
        for directory in candidates {
            let _ = std::fs::remove_dir_all(&directory);
            if std::fs::create_dir_all(&directory).is_ok() {
                return directory;
            }
        }
        panic!("can't create a temporary test directory");
    }

    #[test]
    fn reads_members_from_sar_archive() {
        let directory = test_dir("sar_reader");
        let archive_path = directory.join("arc.sar");
        create_sar(
            &archive_path,
            &[(b"foo.txt", b"hello"), (b"bar/baz.bin", b"xyz")],
        );

        let mut reader = SarReader::new(DirPaths::new(Some(directory.to_str().unwrap())));
        reader.open(Some("arc.sar")).unwrap();
        assert_eq!(reader.num_files(), 2);
        assert!(reader.archive_file_names()[0].ends_with("arc.sar"));
        assert_eq!(reader.archive_base_offsets().len(), 1);

        let mut buffer = Vec::new();
        assert_eq!(reader.get_file(b"FOO.TXT", &mut buffer), 5);
        assert_eq!(buffer, b"hello".to_vec());
        assert_eq!(reader.file_length(b"foo.txt"), 5);
        assert_eq!(reader.get_file(b"bar/baz.bin", &mut buffer), 3);
        assert_eq!(buffer, b"xyz".to_vec());
        assert_eq!(reader.get_file(b"missing", &mut buffer), 0);

        let info = reader.file_by_index(0).unwrap();
        assert_eq!(info.name, b"foo.txt".to_vec());
        // Member offsets are absolute, i.e. relative to the data base offset.
        assert_eq!(info.offset, reader.archive_base_offsets()[0]);
        assert!(reader.file_by_index(2).is_none());
        reader.close();
        assert_eq!(reader.num_files(), 0);

        let _ = std::fs::remove_dir_all(&directory);
    }
}
