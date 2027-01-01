// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Paths in the home folder as people write them, with `~`: how a path is shown and stored, and
//! back.

use std::path::{Path, PathBuf};

/// The home folder, from `HOME`.
pub fn dir() -> Option<PathBuf> {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .filter(|home| home.is_absolute())
}

/// `path` with `~` for the home folder.
pub fn tilde(path: &Path) -> String {
    tilde_in(path, dir().as_deref())
}

/// `path` with `~` for `home`.
pub fn tilde_in(path: &Path, home: Option<&Path>) -> String {
    match home.and_then(|home| path.strip_prefix(home).ok()) {
        Some(rest) if rest.as_os_str().is_empty() => "~".to_owned(),
        Some(rest) => format!("~/{}", rest.display()),
        None => path.display().to_string(),
    }
}

/// `text` with a leading `~` replaced by `home`: what [`tilde_in`] wrote, as a path again.
pub fn expand(text: &str, home: Option<&Path>) -> PathBuf {
    match home {
        Some(home) if text == "~" => home.to_path_buf(),
        Some(home) => match text.strip_prefix("~/") {
            Some(rest) => home.join(rest),
            None => PathBuf::from(text),
        },
        None => PathBuf::from(text),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_path_in_the_home_folder_is_written_with_a_tilde_and_read_back() {
        let home = Path::new("/home/me");
        for (path, text) in [
            ("/home/me/Pictures/a b.png", "~/Pictures/a b.png"),
            ("/home/me", "~"),
            ("/home/meg/a", "/home/meg/a"),
            ("/srv/a.png", "/srv/a.png"),
        ] {
            assert_eq!(tilde_in(Path::new(path), Some(home)), text);
            assert_eq!(expand(text, Some(home)), Path::new(path));
            assert_eq!(tilde_in(Path::new(path), None), path);
        }
        assert_eq!(expand("~meg/a", Some(home)), Path::new("~meg/a"));
    }
}
