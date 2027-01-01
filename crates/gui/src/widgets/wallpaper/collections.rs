// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The Collections tab: a row per collection, or the one that is open (`open`). A click on a
//! picture shows it, and its collection goes on from there when its time comes.

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use gtk::prelude::*;
use gtk::{gio, glib};
use sway_things_core::registry::Value;
use sway_things_core::wallpaper::photos::COLLECTION_NAME;
use sway_things_core::wallpaper::{
    self, COLLECTION, Change, Collection, KEYS, LEFT_OUT, Order, PICTURES,
};

use super::naming::name_form;
use super::options::Options;
use super::pictures::picture_filter;
use super::rows::{Row, picture_tile, takes_files};
use super::{Look, Ui, index, label};
use crate::i18n::{msg, msg_plural, ntrf, tr, trf};
use crate::style;
use crate::widgets::dialog::{confirm, window_of};
use crate::widgets::note::{self, Note};
use crate::widgets::setting_row::tilde;
use sway_things_ui::Scene;
use sway_things_ui::ask::Weight;
use sway_things_ui::badge::{self, badge};
use sway_things_ui::shelf::Shelf;
use sway_things_ui::tile::picks_one;

/// The rows of the collections.
pub(super) struct Rows {
    /// All of the tab but the open collection.
    pub(super) overview: gtk::Box,
    list: gtk::Box,
    empty: gtk::Label,
    /// The row that offers the photos to download, while their collection isn't there.
    offer: Option<gtk::Box>,
    /// Makes a new one.
    pub(super) new: gtk::MenuButton,
    /// The row of each collection, in order.
    pub(super) shown: RefCell<Vec<Listed>>,
}

/// A collection with its row.
pub(super) struct Listed {
    pub(super) name: String,
    row: Rc<Row>,
    options: Rc<Options>,
    /// Shows it on the edited output, which it doesn't yet.
    use_it: gtk::Button,
    /// Says that the edited output shows it.
    in_use: gtk::Box,
}

impl Listed {
    /// What stands for the setting `key` in the row.
    pub(super) fn part_for(&self, key: &str) -> gtk::Widget {
        match key {
            PICTURES | LEFT_OUT => self.row.all.clone().upcast(),
            COLLECTION if self.use_it.get_visible() => self.use_it.clone().upcast(),
            COLLECTION => self.row.tiles.clone().upcast(),
            _ => self.options.button.clone().upcast(),
        }
    }
}

impl Rows {
    pub(super) fn new(photos: &super::photos::Photos) -> Self {
        let empty = label(style::DIM);
        empty.set_text(tr(msg!(
            "No collections yet. A collection is a set of pictures and folders whose pictures \
             take turns."
        )));
        let overview = gtk::Box::new(gtk::Orientation::Vertical, 22);
        let list = gtk::Box::new(gtk::Orientation::Vertical, 22);
        overview.append(&empty);
        overview.append(&list);
        let offer = photos.offer();
        if let Some(offer) = &offer {
            overview.append(offer);
        }
        Self {
            overview,
            list,
            new: gtk::MenuButton::new(),
            empty,
            offer,
            shown: RefCell::default(),
        }
    }
}

impl Ui {
    /// _New Collection…_: a name, then _Create_.
    pub(super) fn collection_actions(self: &Rc<Self>) -> gtk::MenuButton {
        let button = self.rows.new.clone();
        button.set_label(tr(msg!("New Collection…")));
        let form = name_form(self, |ui, name| {
            ui.trouble.acts_at(&ui.rows.empty);
            ui.model.set(PICTURES, Some(&name), Value::List(Vec::new()));
            ui.keep_height(true);
            ui.open.replace(Some(name));
        });
        let popover = gtk::Popover::builder().child(&form).build();
        button.set_popover(Some(&popover));
        button
    }

    /// The rows of the collections, or the one that is open.
    pub(super) fn collections_tab(self: &Rc<Self>) -> Scene {
        for back in [&self.editor.back, &self.photos.back] {
            let weak = Rc::downgrade(self);
            back.connect_clicked(move |_| {
                if let Some(ui) = weak.upgrade() {
                    ui.close_collection();
                }
            });
        }
        self.views.clone()
    }

    /// While a collection is open, the tab is at least as high as its rows were, so the page
    /// doesn't move under the pointer.
    fn keep_height(&self, keep: bool) {
        let least = if keep {
            self.views.height_request().max(self.views.height())
        } else {
            -1
        };
        self.views.set_height_request(least);
    }

    /// Opens the collection `name` on the tab, or the photos to download.
    pub(super) fn open_collection(self: &Rc<Self>, name: &str) {
        self.keep_height(true);
        self.open.replace(Some(name.to_owned()));
        self.refresh();
        let back = if self.views.page().as_ref() == Some(self.photos.panel.upcast_ref()) {
            &self.photos.back
        } else {
            &self.editor.back
        };
        back.grab_focus();
    }

    /// Goes back to the rows, to that of the collection that was open.
    pub(super) fn close_collection(self: &Rc<Self>) {
        let left = self.open.take();
        self.photos.clear_failures();
        self.keep_height(false);
        self.refresh();
        let all = left.and_then(|left| {
            let rows = self.rows.shown.borrow();
            let listed = rows.iter().find(|listed| listed.name == left);
            listed.map(|listed| listed.row.all.clone())
        });
        if let Some(all) = all {
            all.grab_focus();
        }
    }

    /// The row of the collection `name`.
    fn collection_row(self: &Rc<Self>, name: &str) -> Listed {
        let options = Options::new(&Rc::downgrade(self));
        let use_it = gtk::Button::with_label(tr(msg!("Use")));
        use_it.set_valign(gtk::Align::Center);
        use_it.update_property(&[gtk::accessible::Property::Label(&trf(
            msg!("Use the collection {name}"),
            &[("name", &name)],
        ))]);
        let using = self.guards.around(&[use_it.upcast_ref()]);
        let button = self.guards.around(&[options.button.upcast_ref()]);
        let row = Rc::new(Row::new(name, &[using.upcast_ref(), button.upcast_ref()]));
        let in_use = badge(tr(msg!("In use")), None, badge::Look::Outline);
        in_use.add_css_class("st-wallpaper-in-use");
        in_use.set_valign(gtk::Align::Center);
        row.name.append(&in_use);
        let weak = Rc::downgrade(self);
        let of = name.to_owned();
        let next = options.button.downgrade();
        use_it.connect_clicked(move |_| {
            let Some(ui) = weak.upgrade() else { return };
            // The button goes once the collection is used.
            if let Some(next) = next.upgrade() {
                next.grab_focus();
            }
            ui.acts_on(&of);
            ui.set(COLLECTION, Value::Text(of.clone()));
        });
        row.empty.set_text(tr(msg!(
            "No pictures yet. Drop some here, or open “Show All”."
        )));
        let weak = Rc::downgrade(self);
        let open = name.to_owned();
        row.all.connect_clicked(move |_| {
            if let Some(ui) = weak.upgrade() {
                ui.open_collection(&open);
            }
        });
        let weak = Rc::downgrade(self);
        let of = name.to_owned();
        let pictures = Rc::downgrade(&row);
        picks_one(&row.tiles, move |child| {
            let (Some(ui), Some(row)) = (weak.upgrade(), pictures.upgrade()) else {
                return;
            };
            let picture = index(child).and_then(|at| row.pictures.borrow().get(at).cloned());
            if let Some(picture) = picture {
                ui.acts_on(&of);
                ui.show_picture_of(&of, &picture);
            }
        });
        let of = name.to_owned();
        takes_files(self, &row.whole, move |_| Some(of.clone()));
        Listed {
            name: name.to_owned(),
            row,
            options,
            use_it,
            in_use,
        }
    }

    /// Shows `picture` of the collection `name` on the edited output now. An output that doesn't
    /// show the collection gets it first.
    pub(super) fn show_picture_of(&self, name: &str, picture: &Path) {
        let target = self.target();
        let shows = matches!(
            self.look(target.as_deref()),
            Look::Collection(shown, _) if shown == name
        );
        let output = if shows {
            self.collection_output()
        } else {
            self.set(COLLECTION, Value::Text(name.to_owned()));
            target
        };
        self.model.show_picture(output.as_deref(), picture);
    }

    /// The pictures of the collection `name` in its row.
    pub(super) fn shelf_of(&self, name: &str) -> Option<Shelf> {
        let rows = self.rows.shown.borrow();
        let listed = rows.iter().find(|listed| listed.name == name)?;
        Some(listed.row.shelf.clone())
    }

    /// Calls `each` with the row of every folder and collection.
    pub(super) fn each_row(&self, each: impl Fn(&Row)) {
        for listed in self.rows.shown.borrow().iter() {
            each(&listed.row);
        }
        for (_, row) in self.folders.rows.borrow().iter() {
            each(row);
        }
    }

    /// The output whose collection the edited one shows: itself, or every output (`None`).
    pub(super) fn collection_output(&self) -> Option<String> {
        let state = self.model.state()?;
        self.target()
            .filter(|output| wallpaper::shown_on(&state, Some(output)).is_some())
    }

    /// Brings the rows and the open collection to the model, with the picture `target` shows
    /// marked.
    pub(super) fn refresh_collections(self: &Rc<Self>, target: Option<&str>) {
        let Some(state) = self.model.state() else {
            return;
        };
        let names = Collection::names(&state);
        let (in_use, current) = match self.look(target) {
            Look::Collection(name, current) => (Some(name), current),
            Look::Picture(_) | Look::Color => (None, None),
        };
        let has_photos = names.iter().any(|name| name == COLLECTION_NAME);
        // The photos stay open while their panel is offered.
        // A new one may still wait to be stored.
        let is_there = |open: &String| {
            names.contains(open)
                || self.model.is_pending(PICTURES, Some(open))
                || (open.as_str() == COLLECTION_NAME && !has_photos)
        };
        let mut open = self.open.take();
        let renamed = self
            .renaming
            .borrow_mut()
            .take_if(|(_, new)| names.contains(new));
        if let Some((_, new)) = renamed.filter(|(old, _)| open.as_ref() == Some(old)) {
            open = Some(new);
        }
        let open = open.filter(is_there);
        self.open.replace(open.clone());

        self.place_rows(&names);
        for listed in self.rows.shown.borrow().iter() {
            let Listed {
                name, row, options, ..
            } = listed;
            let collection = Collection::load(&state, name);
            let pictures = self.turns_of(&collection);
            let is_read = self.is_read(&collection);
            let about = describe(&collection, is_read.then_some(pictures.len()));
            row.about.set_text(&about);
            row.about.set_tooltip_text(Some(&about));
            options.show(&collection);
            row.fill(&pictures, None, |picture| {
                picture_tile(picture, self.photos.credit(picture).as_deref(), &[])
            });
            row.empty.set_visible(is_read && pictures.is_empty());
            // An empty one has nothing to show, but “Show All” is where pictures are added.
            row.all.set_sensitive(true);
            let is_in_use = in_use.as_ref() == Some(name);
            listed.in_use.set_visible(is_in_use);
            listed.use_it.set_visible(!is_in_use);
            let has_none = is_read && pictures.is_empty();
            listed.use_it.set_sensitive(!has_none);
            let why = has_none.then(|| tr(msg!("Add pictures to the collection first")));
            listed.use_it.set_tooltip_text(why);
            let shown = current.as_deref().filter(|_| is_in_use);
            row.mark(shown.and_then(|shown| row.position(shown)));
        }
        if let Some(offer) = &self.rows.offer {
            offer.set_visible(!has_photos);
        }
        self.rows.empty.set_visible(names.is_empty());

        self.show_photos(has_photos);
        match open {
            None => self.views.change_to(&self.rows.overview),
            Some(_) if self.shows_photos_panel(has_photos) => {
                self.views.change_to(&self.photos.panel);
            }
            Some(name) => {
                self.show_open(&Collection::load(&state, &name));
                let current = current.filter(|_| in_use.as_ref() == Some(&name));
                self.editor.mark(current.as_deref());
                self.views.change_to(&self.editor.page);
            }
        }
    }

    /// Has a row for each of `names`, in their order. A row that is there stays.
    fn place_rows(self: &Rc<Self>, names: &[String]) {
        let same = {
            let shown = self.rows.shown.borrow();
            shown.iter().map(|listed| &listed.name).eq(names)
        };
        if same {
            return;
        }
        let mut before = self.rows.shown.take();
        let list = &self.rows.list;
        let mut above: Option<gtk::Box> = None;
        let mut rows = Vec::new();
        for name in names {
            let known = before.iter().position(|listed| listed.name == *name);
            let listed = if let Some(at) = known {
                let listed = before.swap_remove(at);
                list.reorder_child_after(&listed.row.whole, above.as_ref());
                listed
            } else {
                let listed = self.collection_row(name);
                list.insert_child_after(&listed.row.whole, above.as_ref());
                listed
            };
            above = Some(listed.row.whole.clone());
            rows.push(listed);
        }
        for listed in before {
            list.remove(&listed.row.whole);
        }
        self.rows.shown.replace(rows);
    }

    /// Stops showing a collection on the edited output, if it does.
    pub(super) fn leave_collection(&self) {
        let target = self.target();
        // One chosen just before may still be on its way.
        let chosen = self.model.is_changing(COLLECTION, target.as_deref());
        if chosen || matches!(self.look(target.as_deref()), Look::Collection(..)) {
            self.set(COLLECTION, Value::Text(String::new()));
        }
    }

    /// `Err` with the reason if no collection can be called `name`.
    pub(super) fn is_free_name(&self, name: &str) -> Result<(), &'static str> {
        if !wallpaper::is_collection_name(name) {
            return Err(tr(msg!("At most 64 characters, on one line")));
        }
        let taken = self
            .model
            .state()
            .is_some_and(|state| Collection::names(&state).iter().any(|other| other == name));
        // The photos to download get theirs.
        if taken || name == COLLECTION_NAME {
            return Err(tr(msg!("A collection with this name exists")));
        }
        Ok(())
    }

    /// Gives the collection `old` the name `new`, also where a display shows it. If it is open, it
    /// stays open.
    pub(super) fn rename(&self, old: &str, new: &str) {
        note::close(self.body.upcast_ref());
        self.renaming
            .replace(Some((old.to_owned(), new.to_owned())));
        self.model.rename_collection(old, new);
    }

    /// The collection `name` as it is once every change made so far is stored.
    fn latest(&self, name: &str) -> Option<Collection> {
        let mut collection = Collection::load(&self.model.state()?, name);
        collection.entries = self.model.list_of(PICTURES, Some(name));
        collection.left_out = self.model.list_of(LEFT_OUT, Some(name));
        Some(collection)
    }

    /// Adds `paths` to the collection `name`. A picture it left out takes turns again.
    pub(super) fn add_to(&self, name: &str, paths: &[PathBuf]) {
        let Some(collection) = self.latest(name) else {
            return;
        };
        let home = glib::home_dir();
        let there = self.pictures_in(&collection);
        let mut entries = collection.entries.clone();
        for path in paths {
            let entry = tilde(path);
            if !there.contains(path) && !entries.contains(&entry) {
                entries.push(entry);
            }
        }
        if entries != collection.entries || entries.is_empty() {
            self.model.set(PICTURES, Some(name), Value::List(entries));
        }
        let mut left_out = collection.left_out.clone();
        left_out.retain(|entry| !paths.contains(&wallpaper::expand(entry, Some(&home))));
        self.set_left_out(&collection, left_out);
    }

    /// Adds `paths` to the open collection.
    fn add_to_open(&self, paths: &[PathBuf]) {
        let open = self.open.borrow().clone();
        if let Some(name) = open {
            self.acts_on(&name);
            self.add_to(&name, paths);
        }
    }

    /// Stores the pictures `collection` leaves out, if they change.
    fn set_left_out(&self, collection: &Collection, left_out: Vec<String>) {
        if left_out == collection.left_out {
            return;
        }
        if left_out.is_empty() {
            self.model.reset(LEFT_OUT, Some(&collection.name));
        } else {
            let value = Value::List(left_out);
            self.model.set(LEFT_OUT, Some(&collection.name), value);
        }
    }

    /// The open collection, like [`latest`](Self::latest).
    fn latest_open(&self) -> Option<Collection> {
        let name = self.open.borrow().clone()?;
        self.latest(&name)
    }

    /// Leaves `picture` out of the open collection, or takes it back in. One that shows now makes
    /// place for the next one.
    pub(super) fn leave_out(self: &Rc<Self>, picture: &Path, out: bool) {
        let Some(collection) = self.latest_open() else {
            return;
        };
        self.acts_on(&collection.name);
        let home = glib::home_dir();
        let mut left_out = collection.left_out.clone();
        left_out.retain(|entry| wallpaper::expand(entry, Some(&home)) != picture);
        if out {
            left_out.push(tilde(picture));
        }
        self.set_left_out(&collection, left_out);
        let shows = matches!(
            self.look(self.target().as_deref()),
            Look::Collection(name, Some(current)) if name == collection.name && current == picture
        );
        let others = self.turns_of(&collection).len() > 1;
        if out && shows && others {
            self.next_picture();
        }
    }

    /// Takes `entry`, a picture or a folder with its pictures, out of the open collection, and
    /// offers to undo it: what was left out of a folder and the order go with it.
    pub(super) fn remove_from_open(self: &Rc<Self>, entry: &str) {
        let waits = self.model.pending_change().is_some();
        let Some(before) = self.latest_open().filter(|_| !waits) else {
            return;
        };
        let home = glib::home_dir();
        self.acts_on(&before.name);
        let (entries, left_out) = before.without(entry, Some(&home));
        self.model
            .set(PICTURES, Some(&before.name), Value::List(entries));
        self.set_left_out(&before, left_out);
        let path = wallpaper::expand(entry, Some(&home));
        let name = path.file_name().map_or_else(
            || entry.to_owned(),
            |name| name.to_string_lossy().into_owned(),
        );
        let weak = Rc::downgrade(self);
        let note = Note::new(&self.body, move || {
            if let Some(ui) = weak.upgrade() {
                ui.put_back(&before);
            }
        });
        note.show(&trf(
            msg!("Removed {name} from the collection"),
            &[("name", &name)],
        ));
    }

    /// Stores the pictures of a collection as they were `before`.
    fn put_back(&self, before: &Collection) {
        let Some(now) = self.latest(&before.name) else {
            return;
        };
        let entries = Value::List(before.entries.clone());
        self.model.set(PICTURES, Some(&before.name), entries);
        self.set_left_out(&now, before.left_out.clone());
    }

    /// Stores the order in which the pictures of the open collection stand on the screen.
    pub(super) fn store_order(&self) {
        if let Some(collection) = self.latest_open() {
            self.acts_on(&collection.name);
            let shown = self.editor.pictures();
            let there = self.pictures_in(&collection);
            let entries = collection.sorted_as(&shown, &there, Some(&glib::home_dir()));
            let name = Some(collection.name.as_str());
            self.model.set(PICTURES, name, Value::List(entries));
        }
    }

    /// Asks for pictures to add to the open collection.
    pub(super) fn add_pictures(self: &Rc<Self>, button: &gtk::Button) {
        let filter = picture_filter();
        let filters = gio::ListStore::new::<gtk::FileFilter>();
        filters.append(&filter);
        let dialog = gtk::FileDialog::builder()
            .title(tr(msg!("Add Pictures")))
            .modal(true)
            .filters(&filters)
            .default_filter(&filter)
            .initial_folder(&gio::File::for_path(self.folder()))
            .build();
        let window = button.root().and_downcast::<gtk::Window>();
        let weak = Rc::downgrade(self);
        dialog.open_multiple(window.as_ref(), gio::Cancellable::NONE, move |result| {
            let (Some(ui), Ok(files)) = (weak.upgrade(), result) else {
                return;
            };
            let paths: Vec<PathBuf> = (0..files.n_items())
                .filter_map(|index| files.item(index).and_downcast::<gio::File>())
                .filter_map(|file| file.path())
                .collect();
            ui.add_to_open(&paths);
        });
    }

    /// Asks for a folder to add to the open collection.
    pub(super) fn add_folder(self: &Rc<Self>, button: &gtk::Button) {
        let dialog = gtk::FileDialog::builder()
            .title(tr(msg!("Add a Folder")))
            .modal(true)
            .initial_folder(&gio::File::for_path(self.folder()))
            .build();
        let window = button.root().and_downcast::<gtk::Window>();
        let weak = Rc::downgrade(self);
        dialog.select_folder(window.as_ref(), gio::Cancellable::NONE, move |result| {
            if let (Some(ui), Some(path)) =
                (weak.upgrade(), result.ok().and_then(|folder| folder.path()))
            {
                ui.add_to_open(&[path]);
            }
        });
    }

    /// Deletes the open collection after asking: its settings, and its use on every output.
    pub(super) fn delete_open(self: &Rc<Self>) {
        let Some(name) = self.open.borrow().clone() else {
            return;
        };
        let weak = Rc::downgrade(self);
        let collection = name.clone();
        confirm(
            window_of(&self.body).as_ref(),
            (
                &trf(msg!("Delete the collection {name}?"), &[("name", &name)]),
                tr(msg!(
                    "The pictures stay where they are. Displays that show the collection show their \
                     color instead."
                )),
            ),
            tr(msg!("Delete")),
            Weight::Removes,
            move || {
                let Some(ui) = weak.upgrade() else { return };
                ui.trouble.acts_at(&ui.rows.empty);
                if let Some(state) = ui.model.state() {
                    for shown in wallpaper::shown(&state) {
                        if shown.collection.name == collection {
                            ui.model.reset(COLLECTION, shown.output.as_deref());
                        }
                    }
                    for key in KEYS {
                        if state.get(key, Some(&collection)).is_some() {
                            ui.model.reset(key, Some(&collection));
                        }
                    }
                }
                note::close(ui.body.upcast_ref());
                ui.keep_height(false);
                ui.open.replace(None);
            },
        );
    }
}

/// "12 pictures · every 30 minutes · shuffled", for a collection; without the `count` until it is
/// known.
fn describe(collection: &Collection, count: Option<usize>) -> String {
    let pictures = count.map(|count| {
        ntrf(
            msg_plural!("{count} picture", "{count} pictures"),
            count,
            &[("count", &count)],
        )
    });
    let order = match collection.order {
        Order::Shuffle => tr(msg!("shuffled")),
        Order::InOrder => tr(msg!("in order")),
    };
    let parts = [
        pictures,
        Some(when(collection.change)),
        Some(order.to_owned()),
    ];
    let parts: Vec<String> = parts.into_iter().flatten().collect();
    parts.join(" · ")
}

/// When a collection changes, short.
fn when(change: Change) -> String {
    match change {
        Change::Login => tr(msg!("at login")).to_owned(),
        Change::Never => tr(msg!("never changes")).to_owned(),
        Change::Daily => tr(msg!("daily")).to_owned(),
        Change::Every(period) => {
            let minutes = usize::try_from(period.as_secs() / 60).unwrap_or(1);
            if minutes % (24 * 60) == 0 {
                let days = minutes / (24 * 60);
                ntrf(
                    msg_plural!("every {count} day", "every {count} days"),
                    days,
                    &[("count", &days)],
                )
            } else if minutes % 60 == 0 {
                let hours = minutes / 60;
                ntrf(
                    msg_plural!("every {count} hour", "every {count} hours"),
                    hours,
                    &[("count", &hours)],
                )
            } else {
                ntrf(
                    msg_plural!("every {count} minute", "every {count} minutes"),
                    minutes,
                    &[("count", &minutes)],
                )
            }
        }
    }
}
