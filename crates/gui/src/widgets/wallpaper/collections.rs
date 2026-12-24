// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The Collections tab: the collections as cards, or the one that is open with its pictures and
//! folders, when it changes and in which order.

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use gtk::prelude::*;
use gtk::{gdk, gio, glib};
use sway_things_core::registry::Value;
use sway_things_core::wallpaper::photos::COLLECTION_NAME;
use sway_things_core::wallpaper::{
    self, CHANGE, COLLECTION, Change, Collection, INTERVAL, ORDER, Order, PICTURES,
};

use super::images::frame;
use super::pictures::picture_filter;
use super::{
    Editor, Filled, Look, PER_ROW, TILE, Ui, grid, index, index_of, label, line, row, segments,
    shaped,
};
use crate::i18n::{msg, msg_plural, ntrf, tr, trf};
use crate::style;
use crate::widgets::dialog::{confirm, window_of};
use crate::widgets::menu::Menu;
use crate::widgets::setting_row::tilde;
use sway_things_ui::ask::Weight;
use sway_things_ui::glyph::Shape;
use sway_things_ui::tile::{self, pick, picks_one};
use sway_things_ui::{Glyph, Scene, Unfold};

impl Ui {
    /// _New Collection…_: a name, then _Create_.
    pub(super) fn collection_actions(self: &Rc<Self>) -> gtk::MenuButton {
        let button = gtk::MenuButton::new();
        button.set_label(tr(msg!("New Collection…")));
        let popover = gtk::Popover::new();
        let content = gtk::Box::new(gtk::Orientation::Vertical, 8);
        content.set_margin_top(6);
        content.set_margin_bottom(6);
        content.set_margin_start(6);
        content.set_margin_end(6);
        let entry = gtk::Entry::new();
        entry.set_placeholder_text(Some(tr(msg!("Name, e.g. Nature"))));
        entry.update_property(&[gtk::accessible::Property::Label(tr(msg!(
            "Name of the collection"
        )))]);
        let hint = label(style::DIM);
        let create = gtk::Button::with_label(tr(msg!("Create")));
        create.add_css_class("suggested-action");
        create.set_sensitive(false);
        content.append(&crate::widgets::fields::framed(&entry));
        content.append(&hint);
        content.append(&create);
        popover.set_child(Some(&content));
        button.set_popover(Some(&popover));

        let weak = Rc::downgrade(self);
        let check = move |entry: &gtk::Entry| -> Option<String> {
            let ui = weak.upgrade()?;
            let name = entry.text().trim().to_owned();
            let taken = ui
                .model
                .state()
                .is_some_and(|state| Collection::names(&state).contains(&name));
            match (name.is_empty(), wallpaper::is_collection_name(&name), taken) {
                (true, ..) => None,
                (false, false, _) => {
                    hint.set_text(tr(msg!("At most 64 characters, on one line")));
                    None
                }
                (false, true, true) => {
                    hint.set_text(tr(msg!("A collection with this name exists")));
                    None
                }
                (false, true, false) => {
                    hint.set_text("");
                    Some(name)
                }
            }
        };
        let check = Rc::new(check);
        entry.connect_changed({
            let check = Rc::clone(&check);
            let create = create.clone();
            move |entry| create.set_sensitive(check(entry).is_some())
        });
        let weak = Rc::downgrade(self);
        let make = {
            let entry = entry.clone();
            let popover = popover.clone();
            move || {
                let (Some(ui), Some(name)) = (weak.upgrade(), check(&entry)) else {
                    return;
                };
                popover.popdown();
                entry.set_text("");
                ui.model.set(PICTURES, Some(&name), Value::List(Vec::new()));
                ui.open.replace(Some(name));
            }
        };
        let make = Rc::new(make);
        entry.connect_activate({
            let make = Rc::clone(&make);
            move |_| make()
        });
        create.connect_clicked(move |_| make());
        button
    }

    /// All collections, or the one that is open: a click on one shows it on the edited display,
    /// and its pen opens it.
    pub(super) fn collections_tab(self: &Rc<Self>) -> Scene {
        self.overview.append(&self.collections);
        self.overview.append(&self.collections_empty);
        let weak = Rc::downgrade(self);
        picks_one(&self.collections, move |child| {
            let (Some(ui), Some(index)) = (weak.upgrade(), index(child)) else {
                return;
            };
            let picked = ui
                .shown_collections
                .borrow()
                .get(index)
                .map(|(collection, pictures)| (collection.name.clone(), pictures.is_empty()));
            match picked {
                // There is nothing to show yet, but something to add.
                Some((name, true)) => ui.open_collection(&name),
                Some((name, false)) => ui.pick_collection(&name),
                // The tile after the collections: the photos to download.
                None => ui.open_collection(COLLECTION_NAME),
            }
        });
        for back in [&self.editor.back, &self.photos.back] {
            let weak = Rc::downgrade(self);
            back.connect_clicked(move |_| {
                if let Some(ui) = weak.upgrade() {
                    ui.close_collection();
                }
            });
        }
        self.connect_editor();
        self.views.clone()
    }

    /// Opens the collection `name` on the tab, or the photos to download.
    pub(super) fn open_collection(self: &Rc<Self>, name: &str) {
        self.open.replace(Some(name.to_owned()));
        self.refresh();
        let back = if self.views.page().as_ref() == Some(self.photos.panel.upcast_ref()) {
            &self.photos.back
        } else {
            &self.editor.back
        };
        back.grab_focus();
    }

    /// Goes back to all collections, to the one that was open.
    fn close_collection(self: &Rc<Self>) {
        let left = self.open.take();
        self.photos.clear_failures();
        self.refresh();
        let index = left.and_then(|left| {
            let shown = self.shown_collections.borrow();
            let index = shown.iter().position(|(other, _)| other.name == left);
            // The photos to download come last.
            i32::try_from(index.unwrap_or(shown.len())).ok()
        });
        if let Some(child) = index.and_then(|index| self.collections.child_at_index(index)) {
            child.grab_focus();
        }
    }

    /// Connects the controls of the collection editor.
    pub(super) fn connect_editor(self: &Rc<Self>) {
        let editor = &self.editor;
        for (segments, key, ids) in [
            (&editor.changes, CHANGE, &["login", "daily", "interval"][..]),
            (&editor.orders, ORDER, &["shuffle", "in_order"]),
        ] {
            let weak = Rc::downgrade(self);
            segments.connect_picked(move |_, picked| {
                if let (Some(ui), Some(id)) = (weak.upgrade(), ids.get(index_of(picked))) {
                    ui.set_open(key, Value::Choice((*id).to_owned()));
                }
            });
        }
        let weak = Rc::downgrade(self);
        let interval = move || {
            if let Some(ui) = weak.upgrade() {
                let minutes = ui.editor.minutes();
                ui.set_open(INTERVAL, Value::Integer(minutes));
            }
        };
        let interval = Rc::new(interval);
        editor.interval.connect_value_changed({
            let interval = Rc::clone(&interval);
            move |_| interval()
        });
        editor.unit.connect_selected_notify(move |_| interval());
        let weak = Rc::downgrade(self);
        picks_one(&editor.members, move |child| {
            let Some(ui) = weak.upgrade() else { return };
            if let Some((entry, _)) = ui.member(child) {
                ui.show_entry(&entry);
            }
        });
        // Delete removes the focused picture or folder, as its mark does.
        let keys = gtk::EventControllerKey::new();
        let weak = Rc::downgrade(self);
        keys.connect_key_pressed(move |_, key, _, _| {
            let Some(ui) = weak.upgrade() else {
                return glib::Propagation::Proceed;
            };
            if !matches!(key, gdk::Key::Delete | gdk::Key::KP_Delete) {
                return glib::Propagation::Proceed;
            }
            let member = ui
                .editor
                .members
                .focus_child()
                .and_downcast::<gtk::FlowBoxChild>()
                .and_then(|child| ui.member(&child));
            match member {
                Some((entry, false)) => {
                    ui.remove_entry(&entry);
                    glib::Propagation::Stop
                }
                Some((_, true)) | None => glib::Propagation::Proceed,
            }
        });
        editor.members.add_controller(keys);
    }

    /// The entry of the open collection that `child` of the editor shows, and whether it is
    /// fixed in it.
    fn member(&self, child: &gtk::FlowBoxChild) -> Option<(String, bool)> {
        let shown = self.editor.shown.borrow();
        let entry = index(child).and_then(|index| shown.1.get(index))?;
        Some((entry.clone(), self.photos.is_fixed(&shown.0, entry)))
    }

    /// Shows `entry` of the open collection on the edited output now: a picture, or the first
    /// picture of a folder. An output that doesn't show the collection gets it first.
    fn show_entry(&self, entry: &str) {
        let Some(name) = self.open.borrow().clone() else {
            return;
        };
        let Some(state) = self.model.state() else {
            return;
        };
        let target = self.target();
        let shows = matches!(
            self.look(target.as_deref()),
            Look::Collection(shown, _) if shown == name
        );
        // An output without a collection of its own shows the one of every output.
        let output = if shows {
            target.filter(|output| wallpaper::shown_on(&state, Some(output)).is_some())
        } else {
            self.set(COLLECTION, Value::Text(name));
            target
        };
        self.error.set_visible(false);
        let path = wallpaper::expand(entry, Some(&glib::home_dir()));
        self.model.show_picture(output.as_deref(), &path);
    }

    /// The collections, picked the one `target` shows, or the one that is open.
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
        // The photos stay open while their tile is there.
        let is_there = |open: &String| {
            names.contains(open) || (open.as_str() == COLLECTION_NAME && !has_photos)
        };
        let open = self.open.take().filter(is_there);
        self.open.replace(open.clone());

        let home = glib::home_dir();
        let collections: Vec<Filled> = names
            .iter()
            .map(|name| {
                let collection = Collection::load(&state, name);
                let pictures = collection.pictures(Some(&home));
                (collection, pictures)
            })
            .collect();
        self.show_cards(&collections, has_photos);
        self.collections_empty
            .set_visible(self.collections.first_child().is_none());
        let child = in_use
            .as_ref()
            .and_then(|name| names.iter().position(|other| other == name))
            .and_then(|index| i32::try_from(index).ok())
            .and_then(|index| self.collections.child_at_index(index));
        pick(&self.collections, child.as_ref());

        self.show_photos(has_photos);
        match open {
            None => self.views.change_to(&self.overview),
            Some(_) if self.shows_photos_panel(has_photos) => {
                self.views.change_to(&self.photos.panel);
            }
            Some(name) => {
                self.editor.show(self, &Collection::load(&state, &name));
                // The tile of the picture the edited output shows, or of its folder.
                let current = current.filter(|_| in_use.as_ref() == Some(&name));
                self.editor.select(current.as_deref());
                self.views.change_to(&self.editor.page);
            }
        }
    }

    /// Brings the cards to `collections`, and touches only those that changed.
    fn show_cards(self: &Rc<Self>, collections: &[Filled], has_photos: bool) {
        let shown = self.shown_collections.replace(collections.to_vec());
        let names = |all: &[Filled]| -> Vec<String> {
            all.iter().map(|(one, _)| one.name.clone()).collect()
        };
        if names(&shown) == names(collections) && self.collections.first_child().is_some() {
            for (index, (new, old)) in (0..).zip(collections.iter().zip(&shown)) {
                if new == old {
                    continue;
                }
                if let Some(child) = self.collections.child_at_index(index) {
                    self.collections.remove(&child);
                }
                self.collections
                    .insert(&self.collection_card(&new.0, &new.1), index);
            }
            return;
        }
        self.collections.remove_all();
        for (collection, pictures) in collections {
            self.collections
                .append(&self.collection_card(collection, pictures));
        }
        if !has_photos {
            if let Some(tile) = self.photos_tile() {
                self.collections.append(&tile);
            }
        }
    }

    /// The card of a collection in the grid: its first pictures, the pen that opens it, its name
    /// and details.
    fn collection_card(
        self: &Rc<Self>,
        collection: &Collection,
        pictures: &[PathBuf],
    ) -> gtk::FlowBoxChild {
        let cover = gtk::Overlay::new();
        cover.set_child(Some(&mosaic(pictures)));
        let pen = gtk::Button::new();
        pen.set_child(Some(&Glyph::new(Shape::Pen, 0.0)));
        pen.add_css_class("osd");
        pen.add_css_class("st-wallpaper-mark");
        pen.set_halign(gtk::Align::End);
        pen.set_valign(gtk::Align::Start);
        pen.set_tooltip_text(Some(tr(msg!("Edit Collection"))));
        pen.update_property(&[gtk::accessible::Property::Label(&trf(
            msg!("Edit {name}"),
            &[("name", &collection.name)],
        ))]);
        let weak = Rc::downgrade(self);
        let name = collection.name.clone();
        pen.connect_clicked(move |_| {
            if let Some(ui) = weak.upgrade() {
                ui.open_collection(&name);
            }
        });
        cover.add_overlay(&pen);
        let count = pictures.len();
        let details = format!(
            "{} · {}",
            ntrf(
                msg_plural!("{count} picture", "{count} pictures"),
                count,
                &[("count", &count)]
            ),
            when(collection.change)
        );
        let card = tile::titled(&cover, &collection.name, &details);
        tile::keep_shape(&card, TILE);
        card
    }

    /// Shows the collection `name` on the edited output.
    pub(super) fn pick_collection(&self, name: &str) {
        self.set(COLLECTION, Value::Text(name.to_owned()));
    }

    /// Stops showing a collection on the edited output, if it does.
    pub(super) fn leave_collection(&self) {
        let target = self.target();
        if matches!(self.look(target.as_deref()), Look::Collection(..)) {
            self.set(COLLECTION, Value::Text(String::new()));
        }
    }

    /// Adds `paths` to the open collection.
    pub(super) fn add_entries(&self, paths: Vec<PathBuf>) {
        let Some(name) = self.open.borrow().clone() else {
            return;
        };
        let Some(state) = self.model.state() else {
            return;
        };
        let mut entries = Collection::load(&state, &name).entries;
        for path in paths {
            let entry = tilde(&path);
            if !entries.contains(&entry) {
                entries.push(entry);
            }
        }
        self.model.set(PICTURES, Some(&name), Value::List(entries));
    }

    /// Removes `entry` from the open collection.
    pub(super) fn remove_entry(&self, entry: &str) {
        let Some(name) = self.open.borrow().clone() else {
            return;
        };
        let Some(state) = self.model.state() else {
            return;
        };
        let mut entries = Collection::load(&state, &name).entries;
        entries.retain(|other| other != entry);
        self.model.set(PICTURES, Some(&name), Value::List(entries));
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
            let paths = (0..files.n_items())
                .filter_map(|index| files.item(index).and_downcast::<gio::File>())
                .filter_map(|file| file.path())
                .collect();
            ui.add_entries(paths);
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
                ui.add_entries(vec![path]);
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
                if let Some(state) = ui.model.state() {
                    for shown in wallpaper::shown(&state) {
                        if shown.collection.name == collection {
                            ui.model.reset(COLLECTION, shown.output.as_deref());
                        }
                    }
                    for key in [PICTURES, CHANGE, INTERVAL, ORDER] {
                        if state.get(key, Some(&collection)).is_some() {
                            ui.model.reset(key, Some(&collection));
                        }
                    }
                }
                ui.open.replace(None);
            },
        );
    }

    /// Builds the page of the open collection; its buttons need the page of the wallpaper.
    pub(super) fn editor_page(self: &Rc<Self>) {
        let editor = &self.editor;
        let page = &editor.page;
        let head = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        editor.name.set_hexpand(true);
        editor.name.set_valign(gtk::Align::Center);
        let more = Menu::new(tr(msg!("More actions")));
        head.append(&editor.back);
        head.append(&editor.name);
        head.append(&self.photos.update);
        head.append(&more.button);
        page.append(&row(&head));

        let settings = gtk::Box::new(gtk::Orientation::Vertical, 0);
        settings.append(&line(
            tr(msg!("Change picture")),
            tr(msg!("Also when sway starts")),
            &editor.changes,
        ));
        settings.append(&editor.every);
        page.append(&row(&settings));
        page.append(&row(&line(tr(msg!("Order")), "", &editor.orders)));

        let members = gtk::Box::new(gtk::Orientation::Vertical, 14);
        let add = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        let add_pictures = gtk::Button::with_label(tr(msg!("Add Pictures…")));
        let add_folder = gtk::Button::with_label(tr(msg!("Add Folder…")));
        add.append(&add_pictures);
        add.append(&add_folder);
        let head = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        head.set_layout_manager(Some(crate::widgets::RowLayout::default()));
        head.append(&editor.count);
        head.append(&add);
        members.append(&head);
        members.append(&editor.members);
        page.append(&row(&members));

        let weak = Rc::downgrade(self);
        more.item(tr(msg!("Delete Collection…")), move |_| {
            if let Some(ui) = weak.upgrade() {
                ui.delete_open();
            }
        });
        let weak = Rc::downgrade(self);
        add_pictures.connect_clicked(move |button| {
            if let Some(ui) = weak.upgrade() {
                ui.add_pictures(button);
            }
        });
        let weak = Rc::downgrade(self);
        add_folder.connect_clicked(move |button| {
            if let Some(ui) = weak.upgrade() {
                ui.add_folder(button);
            }
        });
    }
}

impl Editor {
    pub(super) fn new() -> Self {
        let name = label("st-wallpaper-title");
        name.add_css_class("heading");
        let changes = segments(
            tr(msg!("Change picture")),
            &[tr(msg!("At login")), tr(msg!("Daily")), tr(msg!("Every…"))],
        );
        let interval = gtk::SpinButton::with_range(1.0, 999.0, 1.0);
        interval.update_property(&[gtk::accessible::Property::Label(tr(msg!("Interval")))]);
        let unit = crate::widgets::fields::drop_down(&[
            tr(msg!("minutes")),
            tr(msg!("hours")),
            tr(msg!("days")),
        ]);
        unit.update_property(&[gtk::accessible::Property::Label(tr(msg!("Unit")))]);
        let orders = segments(
            tr(msg!("Order")),
            &[tr(msg!("Shuffle")), tr(msg!("In order"))],
        );
        let amount = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        amount.append(&crate::widgets::fields::boxed(&interval));
        amount.append(&unit);
        let every = line(tr(msg!("Interval")), "", &amount);
        every.add_css_class("st-wallpaper-every");
        let count = label("heading");
        let members = grid(tr(msg!("Pictures of the collection")), PER_ROW);
        Self {
            page: gtk::Box::new(gtk::Orientation::Vertical, 0),
            back: back_button(),
            name,
            changes,
            every: Unfold::new(&every),
            interval,
            unit,
            orders,
            count,
            members,
            shown: RefCell::new((String::new(), Vec::new())),
        }
    }

    /// The interval of the controls, in minutes.
    pub(super) fn minutes(&self) -> i64 {
        let factor = match self.unit.selected() {
            1 => 60,
            2 => 24 * 60,
            _ => 1,
        };
        i64::from(self.interval.value_as_int()) * factor
    }

    /// Shows `collection` of the page `ui`; the folder of the photos stays in theirs.
    pub(super) fn show(&self, ui: &Rc<Ui>, collection: &Collection) {
        self.name.set_text(&collection.name);
        let timers = wallpaper::has_timers();
        let active = match collection.change {
            Change::Login => 0,
            Change::Daily => 1,
            Change::Every(_) => 2,
        };
        self.changes.show(Some(active));
        for index in 0..=2 {
            let Some(button) = self.changes.option(index) else {
                continue;
            };
            button.set_sensitive(index == 0 || timers);
            let tooltip = match index {
                1.. if !timers => Some(msg!(
                    "Needs systemd. Without it, pictures change only at \
                                             login."
                )),
                1 => Some(msg!(
                    "Once per calendar day, after midnight or at the first login of a day"
                )),
                _ => None,
            };
            button.set_tooltip_text(tooltip.map(tr));
        }
        let minutes = match collection.change {
            Change::Every(period) => period.as_secs() / 60,
            Change::Login | Change::Daily => 30,
        };
        let (value, unit) = if minutes % (24 * 60) == 0 {
            (minutes / (24 * 60), 2)
        } else if minutes % 60 == 0 {
            (minutes / 60, 1)
        } else {
            (minutes, 0)
        };
        self.interval
            .set_value(f64::from(u32::try_from(value).unwrap_or(999)));
        self.unit.set_selected(unit);
        let every = matches!(collection.change, Change::Every(_));
        self.every.set_open(every);
        self.interval.set_sensitive(every && timers);
        self.unit.set_sensitive(every && timers);
        self.orders
            .show(Some(usize::from(collection.order != Order::Shuffle)));
        let pictures = collection.pictures(Some(&glib::home_dir())).len();
        self.count.set_text(&ntrf(
            msg_plural!("{count} picture", "{count} pictures"),
            pictures,
            &[("count", &pictures)],
        ));
        let shown = (collection.name.clone(), collection.entries.clone());
        if *self.shown.borrow() != shown {
            self.members.remove_all();
            for entry in &collection.entries {
                let fixed = ui.photos.is_fixed(&collection.name, entry);
                let (tile, remove) = member_tile(entry, fixed);
                if let Some(remove) = remove {
                    let weak = Rc::downgrade(ui);
                    let entry = entry.clone();
                    remove.connect_clicked(move |_| {
                        if let Some(ui) = weak.upgrade() {
                            ui.remove_entry(&entry);
                        }
                    });
                }
                self.members.append(&tile);
            }
            self.shown.replace(shown);
        }
    }

    /// Selects the tile of `current`: the picture, else the folder it is in.
    fn select(&self, current: Option<&Path>) {
        let home = glib::home_dir();
        let position = current.and_then(|current| {
            let entries = self.shown.borrow();
            let paths: Vec<PathBuf> = entries
                .1
                .iter()
                .map(|entry| wallpaper::expand(entry, Some(&home)))
                .collect();
            paths.iter().position(|path| path == current).or_else(|| {
                paths
                    .iter()
                    .position(|path| current.parent() == Some(path.as_path()))
            })
        });
        let child = position
            .and_then(|index| i32::try_from(index).ok())
            .and_then(|index| self.members.child_at_index(index));
        pick(&self.members, child.as_ref());
    }
}

/// "12 pictures · every 30 minutes · shuffled", for a collection.
pub(super) fn describe(collection: &Collection) -> String {
    let count = collection.pictures(Some(&glib::home_dir())).len();
    let pictures = ntrf(
        msg_plural!("{count} picture", "{count} pictures"),
        count,
        &[("count", &count)],
    );
    let order = match collection.order {
        Order::Shuffle => tr(msg!("shuffled")),
        Order::InOrder => tr(msg!("in order")),
    };
    format!("{pictures} · {} · {order}", when(collection.change))
}

/// When a collection changes, short.
pub(super) fn when(change: Change) -> String {
    match change {
        Change::Login => tr(msg!("at login")).to_owned(),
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

/// The button from an open collection back to all of them.
pub(super) fn back_button() -> gtk::Button {
    let back = gtk::Button::from_icon_name("go-previous-symbolic");
    back.add_css_class("flat");
    back.set_valign(gtk::Align::Center);
    back.set_tooltip_text(Some(tr(msg!("All Collections"))));
    back
}

/// The first pictures of a collection as one: the first one large, the next two beside it.
fn mosaic(pictures: &[PathBuf]) -> gtk::Widget {
    let cell = |index: usize| frame(pictures.get(index).map(PathBuf::as_path));
    if pictures.len() < 2 {
        return cell(0).upcast();
    }
    let grid = gtk::Grid::builder()
        .column_homogeneous(true)
        .row_homogeneous(true)
        .column_spacing(2)
        .row_spacing(2)
        .build();
    for index in 0..pictures.len().min(3) {
        let cell = cell(index);
        cell.set_hexpand(true);
        cell.set_vexpand(true);
        let (column, row, width, height) = match index {
            0 => (0, 0, 2, 2),
            1 if pictures.len() == 2 => (2, 0, 1, 2),
            1 => (2, 0, 1, 1),
            _ => (2, 1, 1, 1),
        };
        grid.attach(&cell, column, row, width, height);
    }
    grid.upcast()
}

/// A picture or folder of a collection in the editor, as a picture of the Pictures tab, and the
/// button on its corner that removes it, unless it is `fixed` in the collection; its path shows
/// on hover.
pub(super) fn member_tile(entry: &str, fixed: bool) -> (gtk::FlowBoxChild, Option<gtk::Button>) {
    let path = wallpaper::expand(entry, Some(&glib::home_dir()));
    let name = path.file_name().map_or_else(
        || entry.to_owned(),
        |name| name.to_string_lossy().into_owned(),
    );
    let label = if fixed {
        tr(msg!("Show Sway Things Photos")).to_owned()
    } else {
        trf(msg!("Show {name}"), &[("name", &name)])
    };
    let inside = frame(Some(&path));
    let tile = shaped(&inside, &label);
    tile.set_tooltip_text(Some(entry));
    if fixed {
        return (tile, None);
    }
    // The button on the corner of the picture.
    let remove = gtk::Button::from_icon_name("window-close-symbolic");
    remove.add_css_class("osd");
    remove.add_css_class("st-wallpaper-mark");
    remove.set_halign(gtk::Align::End);
    remove.set_valign(gtk::Align::Start);
    remove.set_tooltip_text(Some(tr(msg!("Remove from Collection"))));
    remove.update_property(&[gtk::accessible::Property::Label(&trf(
        msg!("Remove {name} from the collection"),
        &[("name", &name)],
    ))]);
    inside.add_overlay(&remove);
    (tile, Some(remove))
}
