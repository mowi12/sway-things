// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Reading a settings file, which may be any file the user picked for an import.

use std::fs::File;
use std::io::{self, Read as _};
use std::path::Path;

/// More than any settings file has: a video picked by mistake isn't read into memory.
const MAX_SIZE: u64 = 8 * 1024 * 1024;

/// The text of the settings file at `path`, one of ours or one to import.
///
/// # Errors
///
/// The I/O error; also for a file that isn't text or is larger than 8 MiB.
pub fn read_text(path: &Path) -> io::Result<String> {
    read_at_most(path, MAX_SIZE)
}

fn read_at_most(path: &Path, size: u64) -> io::Result<String> {
    let mut content = Vec::new();
    File::open(path)?.take(size + 1).read_to_end(&mut content)?;
    if u64::try_from(content.len()).is_ok_and(|len| len > size) {
        return Err(io::Error::new(
            io::ErrorKind::FileTooLarge,
            "the file is too large for settings",
        ));
    }
    String::from_utf8(content)
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "the file isn't text"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_is_read_up_to_the_limit_and_only_as_text() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.toml");
        std::fs::write(&path, "größe").unwrap();
        assert_eq!(read_at_most(&path, 7).unwrap(), "größe");
        // The limit is in the middle of a character here: too large, not garbled.
        let error = read_at_most(&path, 3).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::FileTooLarge);
        std::fs::write(&path, [0xff, 0xfe]).unwrap();
        let error = read_text(&path).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::InvalidData);
    }
}
