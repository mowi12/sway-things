// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Downloading the photos: the one thing in Sway Things that uses the network, and only when the
//! user asks. Each photo comes with curl from the photo repository at the index's tag, into a
//! temporary file next to its place, and is kept only if its SHA-256 matches the index.

use std::ffi::OsString;
use std::fmt;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use sha2::{Digest, Sha256};

use super::{Index, Photo};
use crate::atomic::remove_leftover;
use crate::delegate::Tool;
use crate::i18n::Text;
use crate::msg;
use crate::paths::xdg_dir;

/// curl, which downloads the photos.
pub const CURL: Tool = Tool { program: "curl" };

/// curl's exit code when the server answers with an HTTP error, under `--fail`.
const HTTP_ERROR: i32 = 22;

/// How many seconds curl waits for the server to answer.
const CONNECT_SECONDS: &str = "30";

/// A download slower than this many bytes per second, for [`SLOW_SECONDS`], is given up.
const SLOWEST_BYTES: &str = "1000";

/// How many seconds a download may be slower than [`SLOWEST_BYTES`].
const SLOW_SECONDS: &str = "30";

/// The folder the photos are downloaded to: `sway-things/wallpapers` in `XDG_DATA_HOME`
/// (`~/.local/share`). `None` if neither it nor `HOME` is an absolute path.
pub fn folder() -> Option<PathBuf> {
    folder_with(std::env::var_os("XDG_DATA_HOME"), std::env::var_os("HOME"))
}

/// [`folder`] with the values of `XDG_DATA_HOME` and `HOME`.
fn folder_with(data_home: Option<OsString>, home: Option<OsString>) -> Option<PathBuf> {
    xdg_dir(data_home, home, ".local/share").map(|dir| dir.join("sway-things").join("wallpapers"))
}

/// Whether `photo` is in `folder` as the index has it: its size and SHA-256 match.
///
/// # Blocking
///
/// Reads the photo's file.
pub fn is_downloaded(photo: &Photo, folder: &Path) -> bool {
    let path = folder.join(photo.file_name());
    fs::metadata(&path).is_ok_and(|meta| meta.is_file() && meta.len() == photo.bytes)
        && sha256(&path).is_ok_and(|hash| hash == photo.sha256)
}

/// The photos of `index` that aren't in `folder` yet, or not as the index has them.
///
/// # Blocking
///
/// Reads the photos' files.
pub fn missing<'a>(index: &'a Index, folder: &Path) -> Vec<&'a Photo> {
    index
        .photos
        .iter()
        .filter(|photo| !is_downloaded(photo, folder))
        .collect()
}

/// The photos of `index` that are in `folder`.
///
/// # Blocking
///
/// Reads the photos' files.
pub fn downloaded<'a>(index: &'a Index, folder: &Path) -> Vec<&'a Photo> {
    index
        .photos
        .iter()
        .filter(|photo| is_downloaded(photo, folder))
        .collect()
}

/// Downloads `photo` of `index` into `folder` with the curl at `curl`, creating the folder. Keeps
/// the file only if its SHA-256 matches, and puts it in place atomically, so a photo in the
/// folder is always whole.
///
/// curl gets only the photo's URL, at the fixed source and the index's tag, and follows no
/// redirect.
///
/// # Blocking
///
/// Waits for the download and reads the file.
///
/// # Errors
///
/// Why the photo isn't there: the network, the server's limit, a file that isn't the photo, or
/// the disk.
pub fn download(index: &Index, photo: &Photo, folder: &Path, curl: &Path) -> Result<(), Failure> {
    fs::create_dir_all(folder).map_err(|error| Failure::Disk(error.to_string()))?;
    let target = folder.join(photo.file_name());
    let temporary = folder.join(format!(".{}.part", photo.file_name()));
    let output = Command::new(curl)
        .args([
            // First: nothing of the user's `~/.curlrc` applies.
            "--disable",
            "--fail",
            "--silent",
            "--show-error",
            "--proto",
            "=https",
            "--tlsv1.2",
            // A connection that hangs ends, however large the photo is.
            "--connect-timeout",
            CONNECT_SECONDS,
            "--speed-limit",
            SLOWEST_BYTES,
            "--speed-time",
            SLOW_SECONDS,
            "--max-filesize",
        ])
        .arg(photo.bytes.to_string())
        .arg("--output")
        .arg(&temporary)
        .arg(index.url(photo))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .output()
        .map_err(|error| {
            if error.kind() == io::ErrorKind::NotFound {
                Failure::NoCurl
            } else {
                Failure::Network(error.to_string())
            }
        })?;
    if !output.status.success() {
        remove_leftover(&temporary);
        let message = String::from_utf8_lossy(&output.stderr)
            .lines()
            .map(str::trim)
            .rfind(|line| !line.is_empty())
            .unwrap_or_default()
            .to_owned();
        let limited = output.status.code() == Some(HTTP_ERROR)
            && (message.contains("429") || message.contains("403"));
        return Err(if limited {
            Failure::Limited
        } else {
            Failure::Network(message)
        });
    }
    match sha256(&temporary) {
        Ok(hash) if hash == photo.sha256 => {}
        Ok(_) => {
            remove_leftover(&temporary);
            return Err(Failure::Mismatch);
        }
        Err(error) => {
            remove_leftover(&temporary);
            return Err(Failure::Disk(error.to_string()));
        }
    }
    fs::rename(&temporary, &target).map_err(|error| {
        remove_leftover(&temporary);
        Failure::Disk(error.to_string())
    })
}

/// Removes the photos of `index` from `folder`, and the folder too once it is empty. Other files
/// in it stay. Returns how many photos it removed.
///
/// # Errors
///
/// The first error of the operating system other than a missing file.
pub fn remove(index: &Index, folder: &Path) -> io::Result<usize> {
    let mut removed = 0;
    for photo in &index.photos {
        let name = photo.file_name();
        remove_leftover(&folder.join(format!(".{name}.part")));
        match fs::remove_file(folder.join(name)) {
            Ok(()) => removed += 1,
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(error),
        }
    }
    #[allow(
        clippy::let_underscore_must_use,
        reason = "the folder stays while it holds other files, which is what it should do"
    )]
    let _ = fs::remove_dir(folder);
    Ok(removed)
}

/// The SHA-256 of the file at `path`, as 64 lowercase hexadecimal digits.
fn sha256(path: &Path) -> io::Result<String> {
    let mut file = fs::File::open(path)?;
    let mut hash = Sha256::new();
    let mut buffer = vec![0; 64 * 1024];
    loop {
        match io::Read::read(&mut file, &mut buffer)? {
            0 => break,
            read => hash.update(buffer.get(..read).unwrap_or_default()),
        }
    }
    Ok(hex(&hash.finalize()))
}

/// `bytes` as lowercase hexadecimal digits.
fn hex(bytes: &[u8]) -> String {
    let mut text = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        crate::push!(text, "{byte:02x}");
    }
    text
}

/// Why a photo wasn't downloaded.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Failure {
    /// curl isn't installed.
    NoCurl,
    /// The network or the server failed: curl's message.
    Network(String),
    /// The server refused for now: too many downloads.
    Limited,
    /// The file that came isn't the photo of the index.
    Mismatch,
    /// The photo can't be written: the operating system's message.
    Disk(String),
}

impl Failure {
    /// What went wrong, to show.
    pub fn text(&self) -> Text {
        match self {
            Self::NoCurl => msg!("curl isn't installed").into(),
            Self::Network(message) if message.is_empty() => msg!("the download failed").into(),
            // TRANSLATORS: {message} is curl's message, in English.
            Self::Network(message) => Text::new(msg!("the download failed: {message}"))
                .text("message", Text::data(message.clone())),
            Self::Limited => msg!("the server refuses more downloads for now").into(),
            Self::Mismatch => msg!("the downloaded file isn't the photo").into(),
            // TRANSLATORS: {message} is the operating system's message.
            Self::Disk(message) => Text::new(msg!("the photo can't be saved: {message}"))
                .text("message", Text::data(message.clone())),
        }
    }
}

impl fmt::Display for Failure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.text().english())
    }
}

impl std::error::Error for Failure {}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::PermissionsExt;

    use super::*;

    /// The content of the photo in [`index`].
    const PHOTO: &[u8] = b"a photo";

    fn index() -> Index {
        let hash = hex(&Sha256::digest(PHOTO));
        Index::parse(&format!(
            "tag = \"2026.1\"\nversion = 1\n[[wallpaper]]\npath = \"photos/jane-doe/lake.jpg\"\n\
             title = \"Lake\"\nphotographer = \"Jane Doe\"\ncopyright = \"© 2026 Jane Doe\"\n\
             license = \"LicenseRef-Sway-Things-Wallpapers\"\nwidth = 3840\nheight = 2560\n\
             bytes = {}\nsha256 = \"{hash}\"\n",
            PHOTO.len()
        ))
        .unwrap()
    }

    /// A stand-in for curl at `dir/curl` that runs `body` (a shell script that may use `$out`,
    /// the file after `--output`, and `$url`) and writes its arguments to `dir/args`.
    fn fake_curl(dir: &Path, body: &str) -> PathBuf {
        let curl = dir.join("curl");
        let script = format!(
            "#!/bin/sh\nprintf '%s\\n' \"$@\" > '{}'\n\
             while [ $# -gt 1 ]; do [ \"$1\" = --output ] && out=$2; shift; done\nurl=$1\n{body}\n",
            dir.join("args").display()
        );
        fs::write(&curl, script).unwrap();
        fs::set_permissions(&curl, fs::Permissions::from_mode(0o755)).unwrap();
        curl
    }

    #[test]
    fn a_photo_is_downloaded_and_checked() {
        let dir = tempfile::tempdir().unwrap();
        let curl = fake_curl(dir.path(), "printf 'a photo' > \"$out\"");
        let folder = dir.path().join("data/sway-things/wallpapers");
        let index = index();
        let photo = &index.photos[0];
        assert_eq!(missing(&index, &folder).len(), 1);
        download(&index, photo, &folder, &curl).unwrap();
        assert_eq!(fs::read(folder.join("lake.jpg")).unwrap(), PHOTO);
        assert_eq!(missing(&index, &folder).len(), 0);
        assert_eq!(downloaded(&index, &folder).len(), 1);
        let args = fs::read_to_string(dir.path().join("args")).unwrap();
        let args: Vec<&str> = args.lines().collect();
        assert_eq!(
            args.last(),
            Some(
                &"https://raw.githubusercontent.com/mowi12/sway-things-wallpapers/2026.1/photos/jane-doe/lake.jpg"
            )
        );
        assert!(args.contains(&"=https"));
        assert!(!args.contains(&"--location"));
        for limit in [
            ["--connect-timeout", "30"],
            ["--speed-limit", "1000"],
            ["--speed-time", "30"],
        ] {
            assert!(args.windows(2).any(|pair| pair == limit), "{limit:?}");
        }
    }

    #[test]
    fn a_wrong_file_is_not_kept() {
        let dir = tempfile::tempdir().unwrap();
        let curl = fake_curl(dir.path(), "printf 'not it!' > \"$out\"");
        let folder = dir.path().join("wallpapers");
        let index = index();
        assert_eq!(
            download(&index, &index.photos[0], &folder, &curl),
            Err(Failure::Mismatch)
        );
        assert_eq!(fs::read_dir(&folder).unwrap().count(), 0);
    }

    #[test]
    fn failures_of_curl_are_told_apart() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("wallpapers");
        let index = index();
        let photo = &index.photos[0];
        let curl = fake_curl(
            dir.path(),
            "printf x > \"$out\"; echo 'curl: (22) The requested URL returned error: 429' >&2; exit 22",
        );
        assert_eq!(
            download(&index, photo, &folder, &curl),
            Err(Failure::Limited)
        );
        assert_eq!(fs::read_dir(&folder).unwrap().count(), 0);
        let curl = fake_curl(
            dir.path(),
            "echo 'curl: (6) Could not resolve host: raw.githubusercontent.com' >&2; exit 6",
        );
        assert_eq!(
            download(&index, photo, &folder, &curl),
            Err(Failure::Network(
                "curl: (6) Could not resolve host: raw.githubusercontent.com".to_owned()
            ))
        );
        assert_eq!(
            download(&index, photo, &folder, &dir.path().join("missing")),
            Err(Failure::NoCurl)
        );
    }

    #[test]
    fn a_missing_file_on_the_server_isn_t_the_limit() {
        let dir = tempfile::tempdir().unwrap();
        let index = index();
        let curl = fake_curl(
            dir.path(),
            "echo 'curl: (22) The requested URL returned error: 404' >&2; exit 22",
        );
        assert_eq!(
            download(
                &index,
                &index.photos[0],
                &dir.path().join("wallpapers"),
                &curl
            ),
            Err(Failure::Network(
                "curl: (22) The requested URL returned error: 404".to_owned()
            ))
        );
    }

    #[test]
    fn a_photo_counts_as_downloaded_only_with_its_content() {
        let dir = tempfile::tempdir().unwrap();
        let index = index();
        let photo = &index.photos[0];
        let path = dir.path().join(photo.file_name());
        fs::write(&path, b"a phot0").unwrap();
        assert!(!is_downloaded(photo, dir.path()));
        fs::write(&path, PHOTO).unwrap();
        assert!(is_downloaded(photo, dir.path()));
    }

    #[test]
    fn a_failed_download_says_curl_s_message_where_there_is_one() {
        assert_eq!(
            Failure::Network(String::new()).text().english(),
            "the download failed"
        );
        assert_eq!(
            Failure::Network("curl: (7) Failed to connect".to_owned())
                .text()
                .english(),
            "the download failed: curl: (7) Failed to connect"
        );
    }

    #[test]
    fn removing_keeps_other_files() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("wallpapers");
        fs::create_dir(&folder).unwrap();
        fs::write(folder.join("lake.jpg"), PHOTO).unwrap();
        fs::write(folder.join(".lake.jpg.part"), "x").unwrap();
        fs::write(folder.join("mine.jpg"), "x").unwrap();
        let index = index();
        assert_eq!(remove(&index, &folder).unwrap(), 1);
        let left: Vec<_> = fs::read_dir(&folder)
            .unwrap()
            .map(|entry| entry.unwrap().file_name())
            .collect();
        assert_eq!(left, ["mine.jpg"]);
        fs::remove_file(folder.join("mine.jpg")).unwrap();
        fs::write(folder.join("lake.jpg"), PHOTO).unwrap();
        assert_eq!(remove(&index, &folder).unwrap(), 1);
        assert!(!folder.exists());
    }

    #[test]
    fn the_folder_is_in_the_data_home() {
        assert_eq!(
            folder_with(Some("/data".into()), Some("/home/me".into())),
            Some(PathBuf::from("/data/sway-things/wallpapers"))
        );
        assert_eq!(
            folder_with(Some("relative".into()), Some("/home/me".into())),
            Some(PathBuf::from(
                "/home/me/.local/share/sway-things/wallpapers"
            ))
        );
        assert_eq!(folder_with(None, None), None);
    }
}
