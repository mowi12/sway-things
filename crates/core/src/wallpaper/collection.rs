// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Wallpaper collections: named sets of pictures and folders whose pictures take turns on an
//! output. Their settings are stored per collection, by its name (`[collection."Nature"]`).

use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::home::{expand, tilde_in};
use crate::registry::{Registry, Scope, Value};
use crate::state::{State, StateError};

pub use crate::registry::wallpaper::{
    CHANGE, COLLECTION, INTERVAL, LEFT_OUT, ORDER, PICTURES, is_collection_name,
};

/// The settings of a collection.
pub const KEYS: [&str; 5] = [PICTURES, LEFT_OUT, CHANGE, INTERVAL, ORDER];

/// The file name extensions of pictures, which swaybg reads through gdk-pixbuf.
pub const EXTENSIONS: &[&str] = &[
    "png", "jpg", "jpeg", "webp", "avif", "jxl", "bmp", "tif", "tiff",
];

/// Whether `path` has the extension of a picture.
pub fn is_picture(path: &Path) -> bool {
    path.extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| EXTENSIONS.contains(&extension.to_ascii_lowercase().as_str()))
}

/// The pictures in `folder` (not in its subfolders), by name.
///
/// # Blocking
///
/// Reads the folder of the pictures.
///
/// # Errors
///
/// The error of the operating system if the folder can't be read.
pub fn pictures_in(folder: &Path) -> io::Result<Vec<PathBuf>> {
    let mut pictures: Vec<PathBuf> = std::fs::read_dir(folder)?
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| is_picture(path) && path.is_file())
        .collect();
    pictures.sort();
    Ok(pictures)
}

/// When the next picture of a collection is shown. A collection changes at login, too, when its
/// time has come.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Change {
    /// At every login.
    Login,
    /// Once per calendar day: at the first login or hour of a new local date.
    Daily,
    /// After this time.
    Every(Duration),
    /// Only when the user asks for another one.
    Never,
}

impl Change {
    /// Whether a timer changes the picture during the session.
    pub fn has_timer(self) -> bool {
        matches!(self, Self::Daily | Self::Every(_))
    }
}

/// Which picture comes next.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Order {
    /// Any other picture.
    Shuffle,
    /// The one after the current one, by the order of the pictures and folders.
    InOrder,
}

/// A collection with its settings.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Collection {
    /// The name.
    pub name: String,
    /// The pictures and folders, as stored (`~/` for the home folder).
    pub entries: Vec<String>,
    /// The pictures that don't take turns, as stored.
    pub left_out: Vec<String>,
    /// When the picture changes.
    pub change: Change,
    /// Which picture comes next.
    pub order: Order,
}

/// What an entry of a collection is on the disk.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Kind {
    Picture,
    /// A folder, with the pictures in it.
    Folder(Vec<PathBuf>),
    /// Neither, like one of a drive that isn't there.
    Gone,
}

/// What entries of collections are on the disk, as [`Contents::read`] found them. The answers for
/// a collection come from there, without the disk, so they are at hand while a slow one is read.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Contents {
    kinds: BTreeMap<String, Kind>,
}

impl Contents {
    /// Looks at what `entries` are.
    ///
    /// # Blocking
    ///
    /// Reads the folders of the pictures.
    pub fn read(entries: &[String], home: Option<&Path>) -> Self {
        let kind = |entry: &String| {
            let path = expand(entry, home);
            if path.is_dir() {
                // One that can't be read stays a folder, to take out.
                Kind::Folder(pictures_in(&path).unwrap_or_default())
            } else if path.is_file() && is_picture(&path) {
                Kind::Picture
            } else {
                Kind::Gone
            }
        };
        let kinds = entries.iter().map(|entry| (entry.clone(), kind(entry)));
        Self {
            kinds: kinds.collect(),
        }
    }

    /// Whether all of `entries` were looked at.
    pub fn covers(&self, entries: &[String]) -> bool {
        entries.iter().all(|entry| self.kinds.contains_key(entry))
    }

    /// The pictures of `entries`: each picture, and the pictures in each folder, in order and
    /// without repeats.
    pub fn pictures_of(&self, entries: &[String], home: Option<&Path>) -> Vec<PathBuf> {
        let mut pictures = Vec::new();
        for entry in entries {
            match self.kinds.get(entry) {
                Some(Kind::Picture) => pictures.push(expand(entry, home)),
                Some(Kind::Folder(inside)) => pictures.extend(inside.iter().cloned()),
                Some(Kind::Gone) | None => {}
            }
        }
        let mut seen = BTreeSet::new();
        pictures.retain(|picture| seen.insert(picture.clone()));
        pictures
    }

    /// Those of `entries` that are folders.
    pub fn folders_of(&self, entries: &[String]) -> Vec<String> {
        let is_folder = |entry: &&String| matches!(self.kinds.get(*entry), Some(Kind::Folder(_)));
        entries.iter().filter(is_folder).cloned().collect()
    }
}

impl Collection {
    /// The names of the collections in `state`, sorted.
    pub fn names(state: &State) -> Vec<String> {
        let mut names: Vec<String> = state
            .entries()
            .into_iter()
            .filter(|entry| entry.setting.scope() == Scope::PerCollection)
            .filter_map(|entry| entry.device.map(ToOwned::to_owned))
            .collect();
        names.sort();
        names.dedup();
        names
    }

    /// The collection `name` of `state`; settings that aren't stored have their default.
    pub fn load(state: &State, name: &str) -> Self {
        let value = |key: &str| {
            state.get(key, Some(name)).cloned().or_else(|| {
                Registry::builtin()
                    .get(key)
                    .map(crate::registry::Setting::default_value)
            })
        };
        let list = |key: &str| match value(key) {
            Some(Value::List(entries)) => entries,
            _ => Vec::new(),
        };
        let minutes = match value(INTERVAL) {
            Some(Value::Integer(minutes)) => u64::try_from(minutes).unwrap_or(1).max(1),
            _ => 30,
        };
        let change = match value(CHANGE) {
            Some(Value::Choice(change)) if change == "login" => Change::Login,
            Some(Value::Choice(change)) if change == "never" => Change::Never,
            Some(Value::Choice(change)) if change == "interval" => {
                Change::Every(Duration::from_secs(minutes * 60))
            }
            _ => Change::Daily,
        };
        let order = match value(ORDER) {
            Some(Value::Choice(order)) if order == "in_order" => Order::InOrder,
            _ => Order::Shuffle,
        };
        Self {
            name: name.to_owned(),
            entries: list(PICTURES),
            left_out: list(LEFT_OUT),
            change,
            order,
        }
    }

    /// The pictures of the collection that take turns, in order: [`Collection::all_pictures`]
    /// without those it leaves out.
    ///
    /// # Blocking
    ///
    /// Reads the folders of the pictures.
    pub fn pictures(&self, home: Option<&Path>) -> Vec<PathBuf> {
        self.taking_turns(&self.all_pictures(home), home)
    }

    /// Those of `pictures`, all of the collection's, that take turns.
    pub fn taking_turns(&self, pictures: &[PathBuf], home: Option<&Path>) -> Vec<PathBuf> {
        let left_out: BTreeSet<PathBuf> = self
            .left_out
            .iter()
            .map(|entry| expand(entry, home))
            .collect();
        let takes_turns = |picture: &&PathBuf| !left_out.contains(*picture);
        pictures.iter().filter(takes_turns).cloned().collect()
    }

    /// The entries once the pictures stand in the order of `shown`: every picture on its own, then
    /// the folders, whose later pictures come last. A picture of `shown` that isn't among
    /// `pictures`, all of the collection's, is left out. Entries that can't be found now, like
    /// those of a drive that isn't there, stay as well.
    pub fn sorted_as(
        &self,
        shown: &[PathBuf],
        pictures: &[PathBuf],
        home: Option<&Path>,
    ) -> Vec<String> {
        let there: BTreeSet<&PathBuf> = pictures.iter().collect();
        let shown: Vec<&PathBuf> = shown.iter().filter(|one| there.contains(one)).collect();
        let sorted: BTreeSet<&PathBuf> = shown.iter().copied().collect();
        let others = self.entries.iter();
        let others = others.filter(|entry| !sorted.contains(&expand(entry, home)));
        let first = shown.iter().map(|one| tilde_in(one, home));
        first.chain(others.cloned()).collect()
    }

    /// The entries and the pictures left out once `entry` is no longer in the collection: a
    /// picture, or a folder with the pictures in it. A folder in that folder, which has no name of
    /// a picture, is an entry of its own and stays.
    pub fn without(&self, entry: &str, home: Option<&Path>) -> (Vec<String>, Vec<String>) {
        let gone = expand(entry, home);
        let stays = |other: &&String| {
            let other = expand(other, home);
            other != gone && (other.parent() != Some(&gone) || !is_picture(&other))
        };
        (
            self.entries.iter().filter(stays).cloned().collect(),
            self.left_out.iter().filter(stays).cloned().collect(),
        )
    }

    /// Gives the collection `old` of `state` the name `new`, also where an output shows it. Each
    /// value stays in the file it is in.
    ///
    /// # Errors
    ///
    /// Those of [`State::set`]; `state` may have a part of the change then.
    pub fn rename(state: &mut State, old: &str, new: &str) -> Result<(), StateError> {
        let mut moves = Vec::new();
        for entry in state.entries() {
            let layer = Some(entry.layer);
            if entry.setting.scope() == Scope::PerCollection && entry.device == Some(old) {
                moves.push((entry.setting.key(), None, entry.value.clone(), layer));
            } else if entry.setting.key() == COLLECTION
                && matches!(entry.value, Value::Text(name) if name == old)
            {
                let output = entry.device.map(ToOwned::to_owned);
                moves.push((COLLECTION, Some(output), Value::Text(new.to_owned()), layer));
            }
        }
        for (key, shown_on, value, layer) in moves {
            if let Some(output) = shown_on {
                state.set(key, output.as_deref(), value, layer)?;
            } else {
                state.set(key, Some(new), value, layer)?;
                state.reset(key, Some(old))?;
            }
        }
        Ok(())
    }

    /// The pictures of the collection ([`Contents::pictures_of`]).
    ///
    /// # Blocking
    ///
    /// Reads the folders of the pictures.
    pub fn all_pictures(&self, home: Option<&Path>) -> Vec<PathBuf> {
        Contents::read(&self.entries, home).pictures_of(&self.entries, home)
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::{Collection, Contents, Order, is_collection_name, pictures_in};
    use crate::home::{expand, tilde_in as tilde};

    #[test]
    fn a_collection_changes_by_the_interval_it_was_given() {
        use crate::registry::wallpaper::{CHANGE, INTERVAL};
        use crate::registry::{Registry, Value};
        let dir = tempfile::tempdir().unwrap();
        let paths = crate::paths::Paths::new(dir.path(), dir.path(), "host").unwrap();
        let mut state = crate::state::State::load(Registry::builtin(), paths);
        let set = |state: &mut crate::state::State, key: &str, value: Value| {
            state.set(key, Some("Work"), value, None).unwrap();
        };
        set(&mut state, CHANGE, Value::Choice("interval".to_owned()));
        set(&mut state, INTERVAL, Value::Integer(15));
        assert_eq!(
            Collection::load(&state, "Work").change,
            super::Change::Every(std::time::Duration::from_secs(15 * 60))
        );
        set(&mut state, CHANGE, Value::Choice("login".to_owned()));
        assert_eq!(
            Collection::load(&state, "Work").change,
            super::Change::Login
        );
    }

    #[test]
    fn collection_names_are_short_lines() {
        for name in ["Nature", "Holidays 2025", "Ä", &"x".repeat(64)] {
            assert!(is_collection_name(name), "{name}");
        }
        for name in ["", " Nature", "Nature ", "a\nb", "tab\t", &"x".repeat(65)] {
            assert!(!is_collection_name(name), "{name:?}");
        }
    }

    #[test]
    fn paths_keep_the_home_folder_as_tilde() {
        let home = Path::new("/home/me");
        assert_eq!(
            expand("~/Pictures/a.png", Some(home)),
            home.join("Pictures/a.png")
        );
        assert_eq!(expand("/srv/a.png", Some(home)), Path::new("/srv/a.png"));
        assert_eq!(tilde(&home.join("Pictures"), Some(home)), "~/Pictures");
        assert_eq!(tilde(home, Some(home)), "~");
        assert_eq!(tilde(Path::new("/srv/a.png"), Some(home)), "/srv/a.png");
    }

    #[test]
    fn pictures_and_folders_make_one_list_without_repeats() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("Nature");
        std::fs::create_dir(&folder).unwrap();
        for name in ["b.JPG", "a.png", "notes.txt", "c.webp"] {
            std::fs::write(folder.join(name), b"").unwrap();
        }
        std::fs::create_dir(folder.join("d.png")).unwrap();
        let single = dir.path().join("single.png");
        std::fs::write(&single, b"").unwrap();
        let names: Vec<_> = pictures_in(&folder)
            .unwrap()
            .iter()
            .map(|path| path.file_name().unwrap().to_str().unwrap().to_owned())
            .collect();
        assert_eq!(names, ["a.png", "b.JPG", "c.webp"]);
        let collection = Collection {
            name: "Nature".to_owned(),
            entries: vec![
                single.display().to_string(),
                folder.display().to_string(),
                folder.join("a.png").display().to_string(),
                dir.path().join("gone.png").display().to_string(),
            ],
            left_out: Vec::new(),
            change: super::Change::Login,
            order: Order::InOrder,
        };
        let pictures = collection.pictures(None);
        assert_eq!(
            pictures,
            [
                single,
                folder.join("a.png"),
                folder.join("b.JPG"),
                folder.join("c.webp")
            ]
        );
        assert!(pictures_in(Path::new("/nonexistent/folder")).is_err());
    }

    /// A collection of `single.png` and the folder _Nature_ with two pictures, and one entry whose
    /// drive isn't there.
    fn with_a_folder(home: &Path) -> Collection {
        let folder = home.join("Nature");
        std::fs::create_dir(&folder).unwrap();
        for path in [
            folder.join("a.png"),
            folder.join("b.png"),
            home.join("single.png"),
        ] {
            std::fs::write(path, b"").unwrap();
        }
        let entries = ["~/single.png", "/mnt/away/c.png", "~/Nature"];
        Collection {
            name: "Nature".to_owned(),
            entries: entries.map(str::to_owned).to_vec(),
            left_out: Vec::new(),
            change: super::Change::Never,
            order: Order::InOrder,
        }
    }

    #[test]
    fn pictures_that_are_left_out_stay_in_the_collection() {
        let home = tempfile::tempdir().unwrap();
        let mut collection = with_a_folder(home.path());
        let home = Some(home.path());
        collection.left_out = vec!["~/Nature/a.png".to_owned()];
        assert_eq!(collection.all_pictures(home).len(), 3);
        let names: Vec<String> = collection
            .pictures(home)
            .iter()
            .map(|picture| tilde(picture, home))
            .collect();
        assert_eq!(names, ["~/single.png", "~/Nature/b.png"]);
        assert_eq!(
            Contents::read(&collection.entries, home).folders_of(&collection.entries),
            ["~/Nature"]
        );
    }

    #[test]
    fn a_picture_of_a_folder_moves_before_one_of_its_own() {
        let home = tempfile::tempdir().unwrap();
        let mut collection = with_a_folder(home.path());
        let folder = home.path().join("Nature");
        let home = Some(home.path());
        let mut shown = collection.all_pictures(home);
        shown.rotate_right(1);
        collection.entries = collection.sorted_as(&shown, &collection.all_pictures(home), home);
        assert_eq!(
            collection.entries,
            [
                "~/Nature/b.png",
                "~/single.png",
                "~/Nature/a.png",
                "/mnt/away/c.png",
                "~/Nature"
            ]
        );
        // A picture that comes later is the last one.
        std::fs::write(folder.join("0.png"), b"").unwrap();
        let last = collection.all_pictures(home).pop().unwrap();
        assert_eq!(tilde(&last, home), "~/Nature/0.png");
        // It isn't on the screen yet, and one that is there no more is still on it.
        std::fs::remove_file(folder.join("a.png")).unwrap();
        assert_eq!(
            collection.sorted_as(&shown, &collection.all_pictures(home), home),
            [
                "~/Nature/b.png",
                "~/single.png",
                "~/Nature/a.png",
                "/mnt/away/c.png",
                "~/Nature"
            ]
        );
    }

    #[test]
    fn a_folder_in_the_folder_that_leaves_stays() {
        let home = tempfile::tempdir().unwrap();
        let mut collection = with_a_folder(home.path());
        std::fs::create_dir(home.path().join("Nature/Lakes")).unwrap();
        collection.entries.push("~/Nature/Lakes".to_owned());
        let (entries, _) = collection.without("~/Nature", Some(home.path()));
        assert_eq!(
            entries,
            ["~/single.png", "/mnt/away/c.png", "~/Nature/Lakes"]
        );
    }

    #[test]
    fn a_new_name_reaches_every_value_in_its_file() {
        use crate::paths::Layer;
        use crate::registry::wallpaper::{COLLECTION, ORDER, PICTURES};
        use crate::registry::{Registry, Value};
        let dir = tempfile::tempdir().unwrap();
        let paths = crate::paths::Paths::new(dir.path(), dir.path(), "host").unwrap();
        let mut state = crate::state::State::load(Registry::builtin(), paths);
        let text = |text: &str| Value::Text(text.to_owned());
        let pictures = Value::List(vec!["~/a.png".to_owned()]);
        for (key, of, value, layer) in [
            (PICTURES, Some("Work"), pictures.clone(), Layer::Shared),
            (
                ORDER,
                Some("Work"),
                Value::Choice("in_order".to_owned()),
                Layer::Host,
            ),
            (PICTURES, Some("Other"), pictures.clone(), Layer::Shared),
            (COLLECTION, None, text("Work"), Layer::Shared),
            (COLLECTION, Some("Dell 1 2"), text("Other"), Layer::Host),
            (COLLECTION, Some("Dell 1 3"), text("Work"), Layer::Host),
        ] {
            state.set(key, of, value, Some(layer)).unwrap();
        }
        Collection::rename(&mut state, "Work", "Office").unwrap();
        assert_eq!(Collection::names(&state), ["Office", "Other"]);
        assert_eq!(state.get(PICTURES, Some("Office")), Some(&pictures));
        assert_eq!(state.layer(PICTURES, Some("Office")), Some(Layer::Shared));
        assert_eq!(state.layer(ORDER, Some("Office")), Some(Layer::Host));
        assert_eq!(state.get(COLLECTION, None), Some(&text("Office")));
        assert_eq!(
            state.get(COLLECTION, Some("Dell 1 2")),
            Some(&text("Other"))
        );
        assert_eq!(
            state.get(COLLECTION, Some("Dell 1 3")),
            Some(&text("Office"))
        );
    }

    #[test]
    fn what_was_read_answers_for_changed_entries() {
        let home = tempfile::tempdir().unwrap();
        let collection = with_a_folder(home.path());
        let home = Some(home.path());
        let contents = Contents::read(&collection.entries, home);
        assert_eq!(
            contents.pictures_of(&collection.entries, home),
            collection.all_pictures(home)
        );
        // Sorted anew and one taken out, before the disk is read again.
        let entries = ["~/Nature", "~/single.png"].map(str::to_owned);
        assert!(contents.covers(&entries));
        let names: Vec<String> = contents
            .pictures_of(&entries, home)
            .iter()
            .map(|picture| tilde(picture, home))
            .collect();
        assert_eq!(names, ["~/Nature/a.png", "~/Nature/b.png", "~/single.png"]);
        // One that was just added has to be looked at.
        let added = ["~/single.png", "~/Lakes"].map(str::to_owned);
        assert!(!contents.covers(&added));
        assert_eq!(contents.pictures_of(&added, home).len(), 1);
    }

    #[test]
    fn a_folder_leaves_with_its_pictures() {
        let home = tempfile::tempdir().unwrap();
        let mut collection = with_a_folder(home.path());
        let home = Some(home.path());
        let mut shown = collection.all_pictures(home);
        shown.rotate_right(1);
        collection.entries = collection.sorted_as(&shown, &collection.all_pictures(home), home);
        collection.left_out = vec!["~/Nature/a.png".to_owned(), "~/single.png".to_owned()];
        let (entries, left_out) = collection.without("~/Nature", home);
        assert_eq!(entries, ["~/single.png", "/mnt/away/c.png"]);
        assert_eq!(left_out, ["~/single.png"]);
    }
}
