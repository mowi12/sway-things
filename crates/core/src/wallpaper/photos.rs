// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The Sway Things wallpaper photos: photos by the people behind Sway Things and photographer
//! friends, kept in their own repository. Their license allows only their use as a wallpaper with
//! Sway Things, so no package carries them. The app and the CLI download them when the user asks.
//!
//! The index of one tag of that repository is built in (`photos/wallpapers.toml`, written by
//! `scripts/update-wallpapers.sh`): each photo's path, credit, size and SHA-256.
//!
//! ```
//! use sway_things_core::wallpaper::photos::Index;
//!
//! let index = Index::builtin()?;
//! assert_ne!(index.photos.len(), 0);
//! let photo = &index.photos[0];
//! assert!(index.url(photo).starts_with("https://raw.githubusercontent.com/mowi12/sway-things-wallpapers/"));
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```

mod download;

use std::collections::HashSet;
use std::fmt;
use std::path::Path;

use toml_edit::{DocumentMut, Item, Table};

use super::collection::is_picture;
use crate::home::expand;

pub use download::{CURL, Failure, download, downloaded, folder, is_downloaded, missing, remove};

/// The only place the photos are downloaded from: the photo repository's files at a tag.
pub const SOURCE: &str = "https://raw.githubusercontent.com/mowi12/sway-things-wallpapers/";

/// The built-in index.
const BUILTIN: &str = include_str!("photos/wallpapers.toml");

/// The version of the index this code reads.
const VERSION: i64 = 1;

/// The name of the collection the downloaded photos make up.
pub const COLLECTION_NAME: &str = "Sway Things";

/// A photo of the index.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Photo {
    /// Its path in the photo repository, such as `photos/jane-doe/lake.jpg`.
    pub path: String,
    /// Its title.
    pub title: String,
    /// Who took it.
    pub photographer: String,
    /// Its copyright line, such as `© 2026 Jane Doe`.
    pub copyright: String,
    /// Its license, as an SPDX identifier.
    pub license: String,
    /// Its width in pixels.
    pub width: u32,
    /// Its height in pixels.
    pub height: u32,
    /// The size of its file in bytes.
    pub bytes: u64,
    /// The SHA-256 of its file, as 64 lowercase hexadecimal digits.
    pub sha256: String,
}

impl Photo {
    /// The name of its file on disk: the last part of its path.
    pub fn file_name(&self) -> &str {
        self.path.rsplit('/').next().unwrap_or(&self.path)
    }
}

/// The index of the photos at one tag of the photo repository.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Index {
    /// The tag, such as `2026.1`.
    pub tag: String,
    /// The photos, in the order of the index.
    pub photos: Vec<Photo>,
}

impl Index {
    /// The index built into Sway Things.
    ///
    /// # Errors
    ///
    /// As [`parse`](Self::parse); the tests make sure the built-in index has none.
    pub fn builtin() -> Result<Self, IndexError> {
        Self::parse(BUILTIN)
    }

    /// Reads an index from `text`, and checks every entry: a known version, a tag, and per photo
    /// a safe path to a picture with a file name no other photo has, a title, a photographer, a
    /// copyright, a license, a size and a SHA-256.
    ///
    /// # Errors
    ///
    /// The first problem found.
    pub fn parse(text: &str) -> Result<Self, IndexError> {
        let document: DocumentMut = text.parse().map_err(|error: toml_edit::TomlError| {
            IndexError::Syntax(error.message().to_owned())
        })?;
        if document.get("version").and_then(Item::as_integer) != Some(VERSION) {
            return Err(IndexError::Version);
        }
        let tag = document
            .get("tag")
            .and_then(Item::as_str)
            .filter(|tag| is_tag(tag))
            .ok_or(IndexError::Tag)?
            .to_owned();
        let tables = document
            .get("wallpaper")
            .and_then(Item::as_array_of_tables)
            .ok_or(IndexError::NoPhotos)?;
        let mut photos = Vec::new();
        let mut names = HashSet::new();
        for (number, table) in tables.iter().enumerate() {
            let photo = photo(table).map_err(|field| IndexError::Field {
                photo: number + 1,
                field,
            })?;
            if !names.insert(photo.file_name().to_owned()) {
                return Err(IndexError::SameName(photo.file_name().to_owned()));
            }
            photos.push(photo);
        }
        if photos.is_empty() {
            return Err(IndexError::NoPhotos);
        }
        Ok(Self { tag, photos })
    }

    /// Where `photo` is downloaded from.
    pub fn url(&self, photo: &Photo) -> String {
        format!("{SOURCE}{}/{}", self.tag, photo.path)
    }

    /// The size of all photos in bytes.
    pub fn bytes(&self) -> u64 {
        self.photos.iter().map(|photo| photo.bytes).sum()
    }

    /// The photo that `path` is, if it is one of the index downloaded into `folder`: to credit
    /// its photographer where it is shown.
    pub fn photo_at(&self, folder: &Path, path: &Path) -> Option<&Photo> {
        if path.parent() != Some(folder) {
            return None;
        }
        let name = path.file_name()?.to_str()?;
        self.photos.iter().find(|photo| photo.file_name() == name)
    }
}

/// Whether `entry` of the collection `collection` is the folder of the downloaded photos in
/// their collection: it stays there for as long as the collection does. `folder` is where the
/// photos are downloaded to; `entry` is as stored, with `~/` for `home`.
pub fn is_fixed(collection: &str, entry: &str, folder: &Path, home: Option<&Path>) -> bool {
    collection == COLLECTION_NAME && expand(entry, home) == folder
}

/// `bytes` in megabytes, rounded up, as the size of photos is shown.
pub fn megabytes(bytes: u64) -> u64 {
    bytes.div_ceil(1_000_000)
}

/// The size of `photos` in bytes.
pub fn bytes_of(photos: &[&Photo]) -> u64 {
    photos.iter().map(|photo| photo.bytes).sum()
}

/// Reads one photo of the index; the name of the first field that is missing or wrong.
fn photo(table: &Table) -> Result<Photo, &'static str> {
    let text = |field: &'static str| {
        table
            .get(field)
            .and_then(Item::as_str)
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(ToOwned::to_owned)
            .ok_or(field)
    };
    let number = |field: &'static str| {
        table
            .get(field)
            .and_then(Item::as_integer)
            .filter(|value| *value > 0)
            .ok_or(field)
    };
    let path = text("path").and_then(|path| {
        if is_safe_path(&path) {
            Ok(path)
        } else {
            Err("path")
        }
    })?;
    let sha256 = text("sha256").and_then(|hash| {
        if hash.len() == 64 && hash.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')) {
            Ok(hash)
        } else {
            Err("sha256")
        }
    })?;
    Ok(Photo {
        path,
        title: text("title")?,
        photographer: text("photographer")?,
        copyright: text("copyright")?,
        license: text("license")?,
        width: number("width").and_then(|value| u32::try_from(value).map_err(|_| "width"))?,
        height: number("height").and_then(|value| u32::try_from(value).map_err(|_| "height"))?,
        bytes: number("bytes").and_then(|value| u64::try_from(value).map_err(|_| "bytes"))?,
        sha256,
    })
}

/// Whether `tag` is a tag of the photo repository: a year, a dot and a number, such as `2026.1`.
fn is_tag(tag: &str) -> bool {
    tag.split_once('.').is_some_and(|(year, number)| {
        year.len() == 4
            && year.bytes().all(|b| b.is_ascii_digit())
            && !number.is_empty()
            && number.bytes().all(|b| b.is_ascii_digit())
    })
}

/// Whether `path` is a relative path of lowercase letters, digits, dashes and dots, with no part
/// that is empty or starts with a dot, ending in a picture. Such a path can't leave the URL's
/// directory, and its file name can't leave the download folder.
fn is_safe_path(path: &str) -> bool {
    path.split('/').all(|part| {
        !part.is_empty()
            && !part.starts_with('.')
            && part
                .bytes()
                .all(|b| matches!(b, b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.'))
    }) && is_picture(std::path::Path::new(path))
}

/// What is wrong with an index.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IndexError {
    /// It isn't TOML: the parser's message.
    Syntax(String),
    /// Its `version` is missing or not one this code reads.
    Version,
    /// Its `tag` is missing or not a tag of the photo repository.
    Tag,
    /// It has no photos.
    NoPhotos,
    /// A field of a photo is missing or wrong: the photo's number, from 1, and the field.
    Field {
        /// The photo's number in the index, from 1.
        photo: usize,
        /// The field's name.
        field: &'static str,
    },
    /// Two photos have the same file name.
    SameName(String),
}

impl fmt::Display for IndexError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Syntax(message) => write!(f, "the index isn't valid TOML: {message}"),
            Self::Version => write!(f, "the index's version isn't {VERSION}"),
            Self::Tag => write!(f, "the index has no valid tag"),
            Self::NoPhotos => write!(f, "the index has no photos"),
            Self::Field { photo, field } => {
                write!(f, "photo {photo} of the index has no valid {field}")
            }
            Self::SameName(name) => write!(f, "two photos of the index are named {name}"),
        }
    }
}

impl std::error::Error for IndexError {}

#[cfg(test)]
mod tests {
    use super::*;

    const ONE: &str = r#"
tag = "2026.1"
version = 1

[[wallpaper]]
path = "photos/jane-doe/lake.jpg"
title = "Lake"
photographer = "Jane Doe"
copyright = "© 2026 Jane Doe"
license = "LicenseRef-Sway-Things-Wallpapers"
width = 3840
height = 2560
bytes = 1000
sha256 = "04517492908b384b59b68d9f652bd71a7d8ce9832c07164816e42b8a83a5b1ff"
"#;

    #[test]
    fn the_builtin_index_is_complete() {
        let index = Index::builtin().unwrap();
        assert!(is_tag(&index.tag));
        assert_ne!(index.photos.len(), 0);
        assert!(index.photos.iter().all(|photo| photo.width >= 1920));
    }

    #[test]
    fn an_index_is_read() {
        let index = Index::parse(ONE).unwrap();
        assert_eq!(index.tag, "2026.1");
        assert_eq!(index.photos.len(), 1);
        let photo = &index.photos[0];
        assert_eq!(photo.title, "Lake");
        assert_eq!(photo.file_name(), "lake.jpg");
        assert_eq!(
            index.url(photo),
            "https://raw.githubusercontent.com/mowi12/sway-things-wallpapers/2026.1/photos/jane-doe/lake.jpg"
        );
        assert_eq!(index.bytes(), 1000);
    }

    #[test]
    fn unsafe_paths_are_refused() {
        for path in [
            "../lake.jpg",
            "photos/../../lake.jpg",
            "/etc/lake.jpg",
            "photos//lake.jpg",
            "photos/.lake.jpg",
            "photos/Lake.jpg",
            "photos/lake jpg.jpg",
            "photos/lake.txt",
            "https://example.org/lake.jpg",
        ] {
            let text = ONE.replace("photos/jane-doe/lake.jpg", path);
            assert_eq!(
                Index::parse(&text),
                Err(IndexError::Field {
                    photo: 1,
                    field: "path"
                }),
                "{path}"
            );
        }
    }

    #[test]
    fn missing_and_wrong_fields_are_named() {
        let cases = [
            ("title = \"Lake\"", "title = \"  \"", "title"),
            ("width = 3840", "width = 0", "width"),
            ("bytes = 1000", "bytes = -1", "bytes"),
            ("sha256 = \"0451", "sha256 = \"X451", "sha256"),
            ("photographer = \"Jane Doe\"\n", "", "photographer"),
        ];
        for (from, to, field) in cases {
            assert_eq!(
                Index::parse(&ONE.replace(from, to)),
                Err(IndexError::Field { photo: 1, field }),
                "{field}"
            );
        }
    }

    #[test]
    fn the_index_itself_is_checked() {
        assert_eq!(
            Index::parse(&ONE.replace("version = 1", "version = 2")),
            Err(IndexError::Version)
        );
        assert_eq!(
            Index::parse(&ONE.replace("2026.1", "main")),
            Err(IndexError::Tag)
        );
        assert_eq!(
            Index::parse("tag = \"2026.1\"\nversion = 1\n"),
            Err(IndexError::NoPhotos)
        );
        assert!(matches!(Index::parse("tag ="), Err(IndexError::Syntax(_))));
        let twice = format!("{ONE}\n{}", &ONE[ONE.find("[[wallpaper]]").unwrap()..]);
        assert_eq!(
            Index::parse(&twice),
            Err(IndexError::SameName("lake.jpg".to_owned()))
        );
    }

    #[test]
    fn a_downloaded_photo_is_found_by_its_path() {
        let index = Index::parse(ONE).unwrap();
        let folder = Path::new("/home/jane/.local/share/sway-things/wallpapers");
        let found = index.photo_at(folder, &folder.join("lake.jpg"));
        assert_eq!(found.map(|photo| photo.title.as_str()), Some("Lake"));
        assert!(index.photo_at(folder, &folder.join("other.jpg")).is_none());
        assert!(index.photo_at(folder, Path::new("/tmp/lake.jpg")).is_none());
    }

    #[test]
    fn the_photos_folder_is_fixed_only_in_their_collection() {
        let home = Some(Path::new("/home/jane"));
        let folder = Path::new("/home/jane/.local/share/sway-things/wallpapers");
        for entry in [
            "~/.local/share/sway-things/wallpapers",
            "~/.local/share/sway-things/wallpapers/",
            "/home/jane/.local/share/sway-things/wallpapers",
        ] {
            assert!(is_fixed(COLLECTION_NAME, entry, folder, home), "{entry}");
            assert!(!is_fixed("Nature", entry, folder, home), "{entry}");
        }
        assert!(!is_fixed(COLLECTION_NAME, "~/Pictures", folder, home));
        assert!(!is_fixed(
            COLLECTION_NAME,
            "~/.local/share/sway-things/wallpapers/lake.jpg",
            folder,
            home
        ));
    }
}
