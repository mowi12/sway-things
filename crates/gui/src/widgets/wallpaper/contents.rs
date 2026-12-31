// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! What the collections hold on the disk: read off the main loop whenever the page is brought to
//! the model, and kept, so the page answers from there and a slow disk never holds it up.

use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;

use gtk::{gio, glib};
use sway_things_core::home;
use sway_things_core::wallpaper::{Collection, Contents};

use super::Ui;

/// What was read last.
#[derive(Default)]
pub(super) struct Kept {
    contents: RefCell<Contents>,
    /// Whether the disk is read now.
    reading: Cell<bool>,
    /// Whether it has to be read again after that.
    again: Cell<bool>,
}

impl Ui {
    /// All pictures of `collection`, as far as they were read.
    pub(super) fn pictures_in(&self, collection: &Collection) -> Vec<PathBuf> {
        let contents = self.kept.contents.borrow();
        contents.pictures_of(&collection.entries, Some(&glib::home_dir()))
    }

    /// The pictures of `collection` that take turns, as far as they were read.
    pub(super) fn turns_of(&self, collection: &Collection) -> Vec<PathBuf> {
        let pictures = self.pictures_in(collection);
        collection.taking_turns(&pictures, Some(&glib::home_dir()))
    }

    /// The folders of `collection`, as stored.
    pub(super) fn folders_in(&self, collection: &Collection) -> Vec<String> {
        let contents = self.kept.contents.borrow();
        contents.folders_of(&collection.entries)
    }

    /// Whether all of `collection` was read.
    pub(super) fn is_read(&self, collection: &Collection) -> bool {
        self.kept.contents.borrow().covers(&collection.entries)
    }

    /// Reads what the collections hold, and shows it if it changed. While the disk is read, further
    /// calls only have it read once more.
    pub(super) fn read_contents(self: &Rc<Self>) {
        if self.kept.reading.replace(true) {
            self.kept.again.set(true);
            return;
        }
        let weak = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            loop {
                let Some(entries) = weak.upgrade().map(|ui| ui.entries()) else {
                    return;
                };
                let home = glib::home_dir();
                let read = gio::spawn_blocking(move || Contents::read(&entries, Some(&home))).await;
                let Some(ui) = weak.upgrade() else { return };
                let read = read.ok();
                if let Some(read) = read.filter(|read| *read != *ui.kept.contents.borrow()) {
                    ui.kept.contents.replace(read);
                    let syncing = ui.syncing.replace(true);
                    ui.refresh_collections(ui.target().as_deref());
                    ui.syncing.set(syncing);
                }
                if !ui.kept.again.take() {
                    ui.kept.reading.set(false);
                    return;
                }
            }
        });
    }

    /// The pictures and folders of all collections, as stored.
    fn entries(&self) -> Vec<String> {
        let Some(state) = self.model.state() else {
            return Vec::new();
        };
        let names = Collection::names(&state);
        let collections = names.iter().map(|name| Collection::load(&state, name));
        collections
            .flat_map(|collection| collection.entries)
            .collect()
    }
}

/// The paths of `folders`, as stored.
pub(super) fn paths(folders: &[String]) -> Vec<PathBuf> {
    let home = glib::home_dir();
    folders
        .iter()
        .map(|folder| home::expand(folder, Some(&home)))
        .collect()
}
