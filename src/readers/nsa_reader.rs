//! Reader for NSA and NS2 archives.
//!
//! Port of `NsaReader.{h,cpp}` from ONScripter-EN. In addition to the SAR
//! archives handled by [`SarReader`], this reader discovers the numbered NSA
//! archives (`arc.nsa`, `arc1.nsa` ... `arc9.nsa`) and the NScr2.9x NS2
//! archives (`00.ns2` ... `99.ns2`) in the configured search paths.
//!
//! Lookup order follows the C++ implementation: direct files first, then NS2
//! archives, `arc.nsa`, the numbered NSA archives, and finally any SAR archive
//! that was opened as `arc.sar`.

use std::fs::File;

use super::base_reader::{BaseReader, FileInfo, ARCHIVE_TYPE_NS2, ARCHIVE_TYPE_NSA};
use super::sar_reader::{file_length_sub, get_file_sub, read_archive, Archive, SarReader};
use crate::dir_paths::DirPaths;

/// Maximum number of extra NSA archives (`arc1.nsa` .. `arc9.nsa`).
pub const MAX_EXTRA_ARCHIVE: usize = 9;
/// Highest NS2 archive number (`99.ns2`).
pub const MAX_NS2_ARCHIVE_NUM: usize = 99;
/// Maximum number of NS2 archives.
pub const MAX_NS2_ARCHIVE: usize = 100;

/// Reader for NSA / NS2 game archives.
pub struct NsaReader {
    sar: SarReader,
    sar_flag: bool,
    nsa_offset: i32,
    nsa_archive_ext: &'static str,
    ns2_archive_ext: &'static str,
    archive_info_nsa: Option<Archive>,
    archive_info2: Vec<Archive>,
    archive_info_ns2: Vec<Archive>,
    num_of_nsa_archives: usize,
    num_of_ns2_archives: usize,
}

impl NsaReader {
    /// Creates a reader that searches `path`, with no NSA padding offset and
    /// the identity key table.
    pub fn new(path: DirPaths) -> Self {
        Self::new_with_args(path, 0, None)
    }

    /// Creates a reader with an NSA padding offset and an optional key table.
    ///
    /// A key table switches the NSA extension from `nsa` to `___`, exactly as
    /// the C++ constructor does.
    pub fn new_with_args(path: DirPaths, nsa_offset: i32, key_table: Option<[u8; 256]>) -> Self {
        let nsa_archive_ext = if key_table.is_some() { "___" } else { "nsa" };
        NsaReader {
            sar: SarReader::new_with_key(path, key_table),
            sar_flag: true,
            nsa_offset,
            nsa_archive_ext,
            ns2_archive_ext: "ns2",
            archive_info_nsa: None,
            archive_info2: Vec::new(),
            archive_info_ns2: Vec::new(),
            num_of_nsa_archives: 0,
            num_of_ns2_archives: 0,
        }
    }

    /// Number of NSA archives currently open (including `arc.nsa`).
    pub fn num_nsa_archives(&self) -> usize {
        self.num_of_nsa_archives
    }

    /// Number of NS2 archives currently open.
    pub fn num_ns2_archives(&self) -> usize {
        self.num_of_ns2_archives
    }

    /// Searches for and opens the NSA / NS2 archives described by `path`.
    ///
    /// `path` is the NSA sub-directory list (`nsadir`); each candidate is
    /// prefixed with every entry of this reader's own directory list, which is
    /// what the C++ `processArchives` does. An error is returned when neither
    /// an NSA nor an NS2 archive could be found.
    pub fn process_archives(&mut self, path: &DirPaths) -> Result<(), String> {
        self.sar_flag = BaseReader::open(&mut self.sar, Some("arc.sar")).is_ok();

        let archive_path_count = self.sar.path_ref().num_paths();
        let nsa_path_count = path.num_paths().max(1);

        // NSA archives: arc.nsa, then arc1.nsa .. arc9.nsa. When a numbered
        // archive is missing, the search continues with the next nsa_path /
        // archive_path combination (re-trying "arc.nsa" there).
        let mut i: i32 = -1;
        let mut j: i32 = -1;
        let mut n = 0usize;
        let mut nd = 0usize;
        while i < MAX_EXTRA_ARCHIVE as i32 && n < archive_path_count {
            let relative_name = if j < 0 {
                format!("{}arc.{}", path_prefix(path, nd), self.nsa_archive_ext)
            } else {
                format!(
                    "{}arc{}.{}",
                    path_prefix(path, nd),
                    j + 1,
                    self.nsa_archive_ext
                )
            };
            let full_name = format!("{}{}", path_prefix(self.sar.path_ref(), n), relative_name);
            match File::open(&full_name) {
                Ok(file) => {
                    let archive = read_archive(
                        self.sar.direct(),
                        file,
                        full_name,
                        ARCHIVE_TYPE_NSA,
                        self.nsa_offset,
                    )?;
                    if i < 0 {
                        self.archive_info_nsa = Some(archive);
                    } else {
                        self.archive_info2.push(archive);
                    }
                    i += 1;
                    j += 1;
                }
                Err(_) => {
                    j = -1;
                    nd += 1;
                    if nd >= nsa_path_count {
                        nd = 0;
                        n += 1;
                    }
                }
            }
        }

        // NS2 archives. A directory only contributes when it contains
        // "00.ns2"; all existing "99.ns2" .. "00.ns2" files are then opened in
        // descending order, matching the C++ loop.
        let mut k = 0usize;
        let mut n = 0usize;
        let mut nd = 0usize;
        while k < MAX_NS2_ARCHIVE && n < archive_path_count {
            let probe = format!("{}00.{}", path_prefix(path, nd), self.ns2_archive_ext);
            let probe_full = format!("{}{}", path_prefix(self.sar.path_ref(), n), probe);
            if File::open(&probe_full).is_ok() {
                let mut j = MAX_NS2_ARCHIVE_NUM as i32;
                while j >= 0 && k < MAX_NS2_ARCHIVE {
                    let relative_name =
                        format!("{}{:02}.{}", path_prefix(path, nd), j, self.ns2_archive_ext);
                    let full_name =
                        format!("{}{}", path_prefix(self.sar.path_ref(), n), relative_name);
                    match File::open(&full_name) {
                        Err(_) => {
                            if j == 0 {
                                break;
                            }
                        }
                        Ok(file) => {
                            let archive = read_archive(
                                self.sar.direct(),
                                file,
                                full_name,
                                ARCHIVE_TYPE_NS2,
                                0,
                            )?;
                            self.archive_info_ns2.push(archive);
                            k += 1;
                        }
                    }
                    j -= 1;
                }
            }
            nd += 1;
            if nd >= nsa_path_count {
                nd = 0;
                n += 1;
            }
        }

        if i < 0 && k == 0 {
            return Err(format!(
                "can't open nsa archive file arc.{} or ns2 archive file 00.{}",
                self.nsa_archive_ext, self.ns2_archive_ext
            ));
        }
        self.num_of_nsa_archives = if i < 0 { 0 } else { (i + 1) as usize };
        self.num_of_ns2_archives = k;
        Ok(())
    }
}

impl BaseReader for NsaReader {
    /// Opens the NSA archives.
    ///
    /// `Some(path)` uses that NSA sub-directory list; `None` searches the
    /// reader's own directory list for `arc.nsa` / the NS2 archives (the C++
    /// engine passes the combined `nsa_path`, which is empty by default).
    fn open(&mut self, name: Option<&str>) -> Result<(), String> {
        let paths = DirPaths::new(Some(name.unwrap_or("")));
        self.process_archives(&paths)
    }

    fn close(&mut self) {
        self.sar.close();
        self.archive_info_nsa = None;
        self.archive_info2.clear();
        self.archive_info_ns2.clear();
        self.num_of_nsa_archives = 0;
        self.num_of_ns2_archives = 0;
        self.sar_flag = false;
    }

    fn archive_name(&self) -> &str {
        "nsa"
    }

    fn num_files(&self) -> usize {
        let mut total = self.sar.num_files();
        if let Some(archive) = &self.archive_info_nsa {
            total += archive.files.len();
        }
        total += self
            .archive_info2
            .iter()
            .map(|archive| archive.files.len())
            .sum::<usize>();
        total += self
            .archive_info_ns2
            .iter()
            .map(|archive| archive.files.len())
            .sum::<usize>();
        total
    }

    fn register_compression_type(&mut self, ext: &str, compression_type: i32) {
        self.sar.register_compression_type(ext, compression_type);
    }

    fn file_by_index(&self, mut index: usize) -> Option<FileInfo> {
        for archive in &self.archive_info_ns2 {
            if index < archive.files.len() {
                return archive.files.get(index).cloned();
            }
            index -= archive.files.len();
        }
        if let Some(archive) = &self.archive_info_nsa {
            if index < archive.files.len() {
                return archive.files.get(index).cloned();
            }
            index -= archive.files.len();
        }
        for archive in &self.archive_info2 {
            if index < archive.files.len() {
                return archive.files.get(index).cloned();
            }
            index -= archive.files.len();
        }
        // The C++ implementation stops here (SAR members are not indexed);
        // indexing them after the NSA/NS2 members keeps `num_files` and
        // `file_by_index` consistent.
        BaseReader::file_by_index(&self.sar, index)
    }

    fn file_length(&mut self, name: &[u8]) -> u64 {
        let direct_length = BaseReader::file_length(self.sar.direct_mut(), name);
        if direct_length != 0 {
            return direct_length;
        }
        for archive in self.archive_info_ns2.iter_mut() {
            let length = file_length_sub(self.sar.direct_mut(), archive, name);
            if length != 0 {
                return length;
            }
        }
        if let Some(archive) = self.archive_info_nsa.as_mut() {
            let length = file_length_sub(self.sar.direct_mut(), archive, name);
            if length != 0 {
                return length;
            }
        }
        for archive in self.archive_info2.iter_mut() {
            let length = file_length_sub(self.sar.direct_mut(), archive, name);
            if length != 0 {
                return length;
            }
        }
        if self.sar_flag {
            return BaseReader::file_length(&mut self.sar, name);
        }
        0
    }

    fn get_file(&mut self, name: &[u8], buffer: &mut Vec<u8>) -> usize {
        let direct_length = BaseReader::get_file(self.sar.direct_mut(), name, buffer);
        if direct_length != 0 {
            return direct_length;
        }
        for archive in self.archive_info_ns2.iter_mut() {
            let length = get_file_sub(self.sar.direct_mut(), archive, name, buffer);
            if length != 0 {
                return length;
            }
        }
        if let Some(archive) = self.archive_info_nsa.as_mut() {
            let length = get_file_sub(self.sar.direct_mut(), archive, name, buffer);
            if length != 0 {
                return length;
            }
        }
        for archive in self.archive_info2.iter_mut() {
            let length = get_file_sub(self.sar.direct_mut(), archive, name, buffer);
            if length != 0 {
                return length;
            }
        }
        if self.sar_flag {
            return BaseReader::get_file(&mut self.sar, name, buffer);
        }
        buffer.clear();
        0
    }
}

/// Returns directory prefix number `index`, or `""` when out of range.
///
/// The C++ code passes a NULL pointer to `sprintf` in the out-of-range case
/// (which prints `(null)`); using an empty prefix is the safe equivalent and
/// only affects unreachable search combinations.
fn path_prefix(paths: &DirPaths, index: usize) -> &str {
    paths.get_path(index).unwrap_or("")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::readers::base_reader::BaseReader;
    use std::io::Write;

    fn create_nsa(path: &std::path::Path, files: &[(&[u8], &[u8], u8)]) {
        // NSA header: member count, base offset, then one record per member:
        // NUL-terminated name, compression byte, relative offset, length and
        // original length.
        let mut body = Vec::new();
        let mut entries = Vec::new();
        for (name, data, compression_type) in files {
            entries.extend_from_slice(name);
            entries.push(0);
            entries.push(*compression_type);
            entries.extend_from_slice(&(body.len() as u32).to_be_bytes());
            entries.extend_from_slice(&(data.len() as u32).to_be_bytes());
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

    fn create_ns2(path: &std::path::Path, files: &[(&[u8], &[u8])]) {
        let mut entries = Vec::new();
        for (name, data) in files {
            entries.push(b'"');
            entries.extend_from_slice(name);
            entries.push(b'"');
            entries.extend_from_slice(&(data.len() as u32).to_le_bytes());
        }
        // NS2 header: byte-swapped base offset (start of data), then the
        // quote-delimited member table.
        let base_offset = (4 + entries.len()) as u32;

        let mut file = File::create(path).unwrap();
        file.write_all(&base_offset.to_le_bytes()).unwrap();
        file.write_all(&entries).unwrap();
        for (_, data) in files {
            file.write_all(data).unwrap();
        }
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
    fn discovers_nsa_and_ns2_archives() {
        let directory = test_dir("nsa_reader");
        create_nsa(
            &directory.join("arc.nsa"),
            &[
                (b"main.txt".as_slice(), b"main".as_slice(), 0u8),
                (b"extra.txt".as_slice(), b"extra".as_slice(), 0u8),
            ],
        );
        create_nsa(
            &directory.join("arc1.nsa"),
            &[(b"one.txt".as_slice(), b"one".as_slice(), 0u8)],
        );

        let mut reader = NsaReader::new(DirPaths::new(Some(directory.to_str().unwrap())));
        reader.open(None).unwrap();
        assert_eq!(reader.num_nsa_archives(), 2);
        assert_eq!(reader.num_ns2_archives(), 0);
        assert_eq!(reader.num_files(), 3);
        assert_eq!(reader.archive_name(), "nsa");

        let mut buffer = Vec::new();
        assert_eq!(reader.get_file(b"main.txt", &mut buffer), 4);
        assert_eq!(buffer, b"main".to_vec());
        assert_eq!(reader.get_file(b"one.txt", &mut buffer), 3);
        assert_eq!(buffer, b"one".to_vec());
        assert_eq!(reader.file_length(b"extra.txt"), 5);
        assert_eq!(reader.get_file(b"missing.txt", &mut buffer), 0);

        let names: Vec<Vec<u8>> = (0..reader.num_files())
            .filter_map(|index| reader.file_by_index(index))
            .map(|info| info.name)
            .collect();
        assert!(names.contains(&b"main.txt".to_vec()));

        reader.close();
        assert_eq!(reader.num_files(), 0);

        let _ = std::fs::remove_dir_all(&directory);
    }

    #[test]
    fn discovers_ns2_archive() {
        let directory = test_dir("ns2_reader");
        create_ns2(
            &directory.join("00.ns2"),
            &[
                (b"a.txt".as_slice(), b"A".as_slice()),
                (b"b.txt".as_slice(), b"BC".as_slice()),
            ],
        );

        let mut reader = NsaReader::new(DirPaths::new(Some(directory.to_str().unwrap())));
        reader.open(None).unwrap();
        assert_eq!(reader.num_nsa_archives(), 0);
        assert_eq!(reader.num_ns2_archives(), 1);
        assert_eq!(reader.num_files(), 2);

        let mut buffer = Vec::new();
        assert_eq!(reader.get_file(b"a.txt", &mut buffer), 1);
        assert_eq!(buffer, b"A".to_vec());
        assert_eq!(reader.get_file(b"b.txt", &mut buffer), 2);
        assert_eq!(buffer, b"BC".to_vec());
        assert_eq!(reader.file_length(b"b.txt"), 2);

        let _ = std::fs::remove_dir_all(&directory);
    }

    #[test]
    fn errors_when_no_archive_exists() {
        let directory = test_dir("nsa_reader_empty");
        let mut reader = NsaReader::new(DirPaths::new(Some(directory.to_str().unwrap())));
        let error = reader.open(None).unwrap_err();
        assert!(error.contains("can't open nsa archive file"));
        let _ = std::fs::remove_dir_all(&directory);
    }
}
