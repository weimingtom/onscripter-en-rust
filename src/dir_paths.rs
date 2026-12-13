//! Multiple search directories for game data.
//!
//! Port of `DirPaths.{h,cpp}` from ONScripter-EN. A [`DirPaths`] holds a list
//! of directory prefixes; every stored prefix ends with the native path
//! separator so it can be concatenated directly with a file name. Entries of
//! the input string are separated by the platform path-list separator (`;` on
//! Windows, `:` elsewhere); empty entries are ignored, and an empty input
//! string stands for the current directory (`"."`).

/// Native directory separator (`\` on Windows, `/` elsewhere).
pub const DELIMITER: char = std::path::MAIN_SEPARATOR;

/// Platform path-list separator (`;` on Windows, `:` elsewhere).
pub const PATH_DELIMITER: char = if cfg!(windows) { ';' } else { ':' };

/// An ordered list of directory prefixes to search for game files.
#[derive(Clone, Debug, Default)]
pub struct DirPaths {
    paths: Vec<String>,
}

impl DirPaths {
    /// Creates a path list from an optional path-list string.
    ///
    /// `None` produces an empty list. `Some("")` produces the single implicit
    /// current-directory entry (`""`), matching the C++ constructor followed
    /// by `add("")`.
    pub fn new(paths: Option<&str>) -> Self {
        let mut dir_paths = DirPaths::default();
        if let Some(paths) = paths {
            dir_paths.add(paths);
        }
        dir_paths
    }

    /// Appends every non-empty entry of `new_paths` to this list.
    ///
    /// A trailing native separator is added to each entry unless it already
    /// ends with one. An empty string only has an effect when the list is
    /// still empty, in which case it records the implicit current directory
    /// (a single empty entry, exactly like the C++ implementation).
    pub fn add(&mut self, new_paths: &str) {
        if new_paths.is_empty() {
            if self.paths.is_empty() {
                self.paths.push(String::new());
            }
            return;
        }

        let entries: Vec<&str> = new_paths
            .split(PATH_DELIMITER)
            .filter(|entry| !entry.is_empty())
            .collect();
        if entries.is_empty() {
            return;
        }

        // A previously stored "empty path" placeholder stands for "."
        // (DirPaths.cpp promotes it when the first real path is added).
        if self.paths.len() == 1 && self.paths[0].is_empty() {
            self.paths[0] = format!(".{DELIMITER}");
        }

        for entry in entries {
            let mut path = String::with_capacity(entry.len() + 1);
            path.push_str(entry);
            if !path.ends_with(DELIMITER) {
                path.push(DELIMITER);
            }
            self.paths.push(path);
        }
    }

    /// Appends all paths of `other` to this list.
    pub fn add_paths(&mut self, other: &DirPaths) {
        self.add(&other.get_all_paths());
    }

    /// Returns path number `n` (paths are numbered from 0), or `None` when
    /// `n` is out of range.
    pub fn get_path(&self, n: usize) -> Option<&str> {
        self.paths.get(n).map(String::as_str)
    }

    /// Returns all paths joined by the platform path-list separator.
    pub fn get_all_paths(&self) -> String {
        let mut all_paths = String::new();
        for (index, path) in self.paths.iter().enumerate() {
            if index > 0 {
                all_paths.push(PATH_DELIMITER);
            }
            all_paths.push_str(path);
        }
        all_paths
    }

    /// Returns the number of stored paths.
    pub fn num_paths(&self) -> usize {
        self.paths.len()
    }

    /// Returns the length in bytes of the longest stored path.
    pub fn max_path_len(&self) -> usize {
        self.paths.iter().map(String::len).max().unwrap_or(0)
    }

    /// Iterates over the stored paths in search order.
    pub fn iter(&self) -> impl Iterator<Item = &str> {
        self.paths.iter().map(String::as_str)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn with_separator(value: &str) -> String {
        format!("{value}{DELIMITER}")
    }

    #[test]
    fn none_constructor_is_empty() {
        let paths = DirPaths::new(None);
        assert_eq!(paths.num_paths(), 0);
        assert_eq!(paths.get_path(0), None);
        assert_eq!(paths.get_all_paths(), "");
        assert_eq!(paths.max_path_len(), 0);
    }

    #[test]
    fn empty_string_is_implicit_current_directory() {
        let mut paths = DirPaths::new(Some(""));
        assert_eq!(paths.num_paths(), 1);
        assert_eq!(paths.get_path(0), Some(""));
        assert_eq!(paths.get_all_paths(), "");
        assert_eq!(paths.max_path_len(), 0);

        // Adding a real path promotes the placeholder to "./" first.
        paths.add("game");
        let current = with_separator(".");
        let game = with_separator("game");
        assert_eq!(paths.num_paths(), 2);
        assert_eq!(paths.get_path(0), Some(current.as_str()));
        assert_eq!(paths.get_path(1), Some(game.as_str()));
    }

    #[test]
    fn splits_entries_and_adds_trailing_separator() {
        let input = format!("alpha{PATH_DELIMITER}beta");
        let paths = DirPaths::new(Some(&input));
        let alpha = with_separator("alpha");
        let beta = with_separator("beta");
        assert_eq!(paths.num_paths(), 2);
        assert_eq!(paths.get_path(0), Some(alpha.as_str()));
        assert_eq!(paths.get_path(1), Some(beta.as_str()));
        assert_eq!(
            paths.get_all_paths(),
            format!("alpha{DELIMITER}{PATH_DELIMITER}beta{DELIMITER}")
        );
        assert_eq!(paths.max_path_len(), alpha.len().max(beta.len()));
    }

    #[test]
    fn keeps_existing_trailing_separator() {
        let input = with_separator("alpha");
        let paths = DirPaths::new(Some(&input));
        assert_eq!(paths.num_paths(), 1);
        assert_eq!(paths.get_path(0), Some(input.as_str()));
    }

    #[test]
    fn ignores_empty_entries() {
        let input = format!("{d}alpha{d}{d}beta{d}", d = PATH_DELIMITER);
        let paths = DirPaths::new(Some(&input));
        let alpha = with_separator("alpha");
        let beta = with_separator("beta");
        assert_eq!(paths.num_paths(), 2);
        assert_eq!(paths.get_path(0), Some(alpha.as_str()));
        assert_eq!(paths.get_path(1), Some(beta.as_str()));
    }

    #[test]
    fn add_appends_and_empty_add_keeps_list() {
        let mut paths = DirPaths::new(Some("alpha"));
        paths.add("");
        assert_eq!(paths.num_paths(), 1);
        paths.add("beta");
        let beta = with_separator("beta");
        assert_eq!(paths.num_paths(), 2);
        assert_eq!(paths.get_path(1), Some(beta.as_str()));
        assert_eq!(paths.get_path(2), None);
    }

    #[test]
    fn add_paths_concatenates_lists() {
        let mut paths = DirPaths::new(Some("alpha"));
        let other = DirPaths::new(Some("beta"));
        paths.add_paths(&other);
        let beta = with_separator("beta");
        assert_eq!(paths.num_paths(), 2);
        assert_eq!(paths.get_path(1), Some(beta.as_str()));
    }

    #[test]
    fn iterates_in_search_order() {
        let paths = DirPaths::new(Some(&format!("alpha{PATH_DELIMITER}beta")));
        let collected: Vec<&str> = paths.iter().collect();
        let alpha = with_separator("alpha");
        let beta = with_separator("beta");
        assert_eq!(collected, vec![alpha.as_str(), beta.as_str()]);
    }
}
