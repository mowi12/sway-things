// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! “Show All” of a collection: its name to change, all of its pictures to sort and to leave out,
//! and its folders.

use std::cell::{Cell, RefCell};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use gtk::prelude::*;
use gtk::{gdk, glib};
use sway_things_core::home::tilde;
use sway_things_core::wallpaper::photos::COLLECTION_NAME;
use sway_things_core::wallpaper::{Collection, Order};
use sway_things_ui::name::{Names, name};
use sway_things_ui::reorder::drag_picture;
use sway_things_ui::tile::{pick, picks_one};
use sway_things_ui::{Check, Field};

use super::contents::paths;
use super::options::Options;
use super::rows::{picture_tile, takes_files};
use super::{PER_ROW, Ui, grid, index, one_line};
use crate::i18n::{Msg, msg, tr, trf};
use crate::style;
use crate::widgets::menu::Menu;
use crate::widgets::note::why_greyed_out;

const REMOVE: Msg = msg!("Remove from Collection");

/// The page of the open collection.
pub(super) struct Open {
    pub(super) page: gtk::Box,
    pub(super) back: gtk::Button,
    /// The name, to change it.
    name: gtk::EditableLabel,
    name_field: Field,
    /// The name of the photos' collection, which stays.
    fixed_name: gtk::Label,
    options: Rc<Options>,
    /// What can be done with the pictures, or why the last change of the name didn't count.
    pub(super) hint: gtk::Label,
    folders: gtk::Box,
    tiles: gtk::FlowBox,
    /// The box on each picture, in order.
    checks: RefCell<Vec<Check>>,
    /// The buttons that take a picture or a folder out.
    removes: RefCell<Vec<glib::WeakRef<gtk::Button>>>,
    /// The collection that is shown, and all of its pictures as `tiles` has them.
    shown: RefCell<Option<Collection>>,
    pictures: RefCell<Vec<PathBuf>>,
    /// Its folders, as `folders` has them.
    listed: RefCell<Vec<String>>,
    /// Whether all of it was read when it was shown last.
    was_read: Cell<bool>,
    /// Where the picture that is dragged was, and where it is now.
    dragged: Cell<Option<(usize, usize)>>,
}

impl Open {
    pub(super) fn new(ui: &std::rc::Weak<Ui>) -> Self {
        let name_text = gtk::EditableLabel::new("");
        let name_field = name(
            &name_text,
            Names {
                change: tr(msg!("Rename")).to_owned(),
                done: tr(msg!("Done")).to_owned(),
            },
        );
        name_field.add_css_class("st-wallpaper-name");
        let fixed_name = one_line("st-heading");
        fixed_name.set_text(COLLECTION_NAME);
        let tiles = grid(tr(msg!("Pictures of the collection")), PER_ROW);
        Self {
            page: gtk::Box::new(gtk::Orientation::Vertical, 14),
            back: back_button(tr(msg!("All Collections"))),
            name: name_text,
            name_field,
            fixed_name,
            options: Options::new(ui),
            hint: one_line(style::DIM),
            folders: gtk::Box::new(gtk::Orientation::Horizontal, 8),
            tiles,
            checks: RefCell::default(),
            removes: RefCell::default(),
            shown: RefCell::default(),
            pictures: RefCell::default(),
            listed: RefCell::default(),
            was_read: Cell::default(),
            dragged: Cell::default(),
        }
    }

    /// Marks the picture the edited output shows, if it is one of them.
    pub(super) fn mark(&self, current: Option<&Path>) {
        let at = current.and_then(|current| {
            let pictures = self.pictures.borrow();
            pictures.iter().position(|picture| picture == current)
        });
        let child = at
            .and_then(|at| i32::try_from(at).ok())
            .and_then(|at| self.tiles.child_at_index(at));
        pick(&self.tiles, child.as_ref());
    }

    /// The pictures in the order they stand in.
    pub(super) fn pictures(&self) -> Vec<PathBuf> {
        self.pictures.borrow().clone()
    }

    /// The picture `child` shows.
    fn picture(&self, child: &gtk::FlowBoxChild) -> Option<PathBuf> {
        let pictures = self.pictures.borrow();
        index(child).and_then(|index| pictures.get(index).cloned())
    }

    /// Whether the pictures can be sorted: they come in order.
    fn is_sorted(&self) -> bool {
        let shown = self.shown.borrow();
        shown
            .as_ref()
            .is_some_and(|one| one.order == Order::InOrder)
    }

    /// Puts the tile at `from` at `to`, with its picture and its box.
    fn shift(&self, from: usize, to: usize) {
        let at = |index: usize| i32::try_from(index).unwrap_or(-1);
        let Some(child) = self.tiles.child_at_index(at(from)) else {
            return;
        };
        let had_focus = self.tiles.focus_child().as_ref() == Some(child.upcast_ref());
        // The grid forgets which child has the focus when that one is taken out, and the window
        // doesn't tell it again if it is still the one with the focus.
        if let Some(root) = child.root().filter(|_| had_focus) {
            root.set_focus(None::<&gtk::Widget>);
        }
        self.tiles.remove(&child);
        self.tiles.insert(&child, at(to));
        let mut pictures = self.pictures.borrow_mut();
        let mut checks = self.checks.borrow_mut();
        if from < pictures.len() && to < pictures.len() && pictures.len() == checks.len() {
            let picture = pictures.remove(from);
            pictures.insert(to, picture);
            let check = checks.remove(from);
            checks.insert(to, check);
        }
        if had_focus {
            child.grab_focus();
        }
    }

    /// What can be done with the pictures.
    fn say_hint(&self, collection: &Collection) {
        let text = if !self.was_read.get() {
            tr(msg!("Reading the pictures…"))
        } else if self.pictures.borrow().is_empty() {
            tr(msg!("Add pictures, or drop them here"))
        } else if collection.order == Order::InOrder {
            tr(msg!(
                "Drag the pictures to sort them. Take the tick of one away to leave it out."
            ))
        } else {
            tr(msg!("Take the tick of a picture away to leave it out"))
        };
        self.say(text);
    }

    fn say(&self, text: &str) {
        self.hint.set_text(text);
        self.hint.set_tooltip_text(Some(text));
    }
}

/// Whether `picture` is in one of `folders`.
fn is_inside(picture: &Path, folders: &[PathBuf]) -> bool {
    folders
        .iter()
        .any(|folder| picture.parent() == Some(folder.as_path()))
}

/// The button from an open collection or folder back to all of them.
pub(super) fn back_button(name: &str) -> gtk::Button {
    let back = gtk::Button::from_icon_name("go-previous-symbolic");
    back.add_css_class("flat");
    back.set_valign(gtk::Align::Center);
    back.set_tooltip_text(Some(name));
    back
}

impl Ui {
    /// Builds the page of the open collection.
    pub(super) fn open_page(self: &Rc<Self>) {
        let open = &self.editor;
        open.name_field.set_halign(gtk::Align::Start);
        open.name_field.set_valign(gtk::Align::Center);
        let names = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        names.set_hexpand(true);
        names.append(&self.guards.around(&[open.name_field.upcast_ref()]));
        names.append(&open.fixed_name);
        let add = gtk::Button::with_label(tr(msg!("Add Pictures…")));
        let more = Menu::new(tr(msg!("More actions")));
        let head = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        head.append(&open.back);
        head.append(&names);
        let buttons = [
            self.photos.update.upcast_ref::<gtk::Widget>(),
            open.options.button.upcast_ref(),
            add.upcast_ref(),
            more.button.upcast_ref(),
        ];
        for button in buttons {
            button.set_valign(gtk::Align::Center);
        }
        head.append(&self.guards.around(&buttons));
        open.page.append(&head);
        open.page.append(&open.hint);
        for content in [open.folders.upcast_ref(), open.tiles.upcast_ref()] {
            open.page.append(&self.guards.around(&[content]));
        }

        let weak = Rc::downgrade(self);
        add.connect_clicked(move |button| {
            if let Some(ui) = weak.upgrade() {
                ui.add_pictures(button);
            }
        });
        let weak = Rc::downgrade(self);
        more.item(tr(msg!("Add Folder…")), move |button| {
            if let Some(ui) = weak.upgrade() {
                ui.add_folder(button);
            }
        });
        let weak = Rc::downgrade(self);
        more.item(tr(msg!("Delete Collection…")), move |_| {
            if let Some(ui) = weak.upgrade() {
                ui.delete_open();
            }
        });
        let weak = Rc::downgrade(self);
        open.name.connect_editing_notify(move |text| {
            if let (Some(ui), false) = (weak.upgrade(), text.is_editing()) {
                ui.rename_open(text.text().trim());
            }
        });
        takes_files(self, &open.page, |ui| ui.open.borrow().clone());
        let weak = Rc::downgrade(self);
        picks_one(&open.tiles, move |child| {
            let Some(ui) = weak.upgrade() else { return };
            let name = ui.open.borrow().clone();
            if let (Some(name), Some(picture)) = (name, ui.editor.picture(child)) {
                ui.acts_on(&name);
                ui.show_picture_of(&name, &picture);
            }
        });
        self.sorts_by_drag();
        self.sorts_by_key();
    }

    /// Alt and an arrow key move the picture with the focus, and Delete takes one out that was
    /// added on its own.
    fn sorts_by_key(self: &Rc<Self>) {
        let keys = gtk::EventControllerKey::new();
        // Before the grid, which goes to the next picture.
        keys.set_propagation_phase(gtk::PropagationPhase::Capture);
        let weak = Rc::downgrade(self);
        keys.connect_key_pressed(move |_, key, _, held| {
            let Some(ui) = weak.upgrade() else {
                return glib::Propagation::Proceed;
            };
            let open = &ui.editor;
            let child = open.tiles.focus_child().and_downcast::<gtk::FlowBoxChild>();
            let Some(child) = child else {
                return glib::Propagation::Proceed;
            };
            if matches!(key, gdk::Key::Delete | gdk::Key::KP_Delete) {
                let own = open.picture(&child).filter(|one| ui.is_own(one));
                return own.map_or(glib::Propagation::Proceed, |picture| {
                    ui.remove_from_open(&tilde(&picture));
                    glib::Propagation::Stop
                });
            }
            let mirrored = open.tiles.direction() == gtk::TextDirection::Rtl;
            let onward = match key {
                gdk::Key::Left | gdk::Key::KP_Left => mirrored,
                gdk::Key::Right | gdk::Key::KP_Right => !mirrored,
                _ => return glib::Propagation::Proceed,
            };
            if !held.contains(gdk::ModifierType::ALT_MASK) || !open.is_sorted() {
                return glib::Propagation::Proceed;
            }
            let count = open.pictures.borrow().len();
            let to = index(&child).and_then(|from| {
                let to = if onward {
                    from + 1
                } else {
                    from.checked_sub(1)?
                };
                (to < count).then_some((from, to))
            });
            if let Some((from, to)) = to {
                open.shift(from, to);
                ui.store_order();
            }
            glib::Propagation::Stop
        });
        self.editor.tiles.add_controller(keys);
    }

    /// The others make room for the picture that is dragged over them.
    fn sorts_by_drag(self: &Rc<Self>) {
        let target = gtk::DropTarget::new(glib::Type::U64, gdk::DragAction::MOVE);
        let weak = Rc::downgrade(self);
        target.connect_motion(move |_, x, y| {
            #[expect(
                clippy::cast_possible_truncation,
                reason = "a place on the screen in whole pixels"
            )]
            let (x, y) = (x as i32, y as i32);
            if let Some(ui) = weak.upgrade() {
                let open = &ui.editor;
                let over = open.tiles.child_at_pos(x, y).as_ref().and_then(index);
                if let (Some((origin, now)), Some(over)) = (open.dragged.get(), over)
                    && now != over
                {
                    open.shift(now, over);
                    open.dragged.set(Some((origin, over)));
                }
            }
            gdk::DragAction::MOVE
        });
        let weak = Rc::downgrade(self);
        target.connect_drop(move |_, _, _, _| {
            let Some(ui) = weak.upgrade() else {
                return false;
            };
            if let Some((origin, now)) = ui.editor.dragged.take()
                && origin != now
            {
                ui.store_order();
            }
            true
        });
        self.editor.tiles.add_controller(target);
    }

    /// Lets `child` be dragged to another place while the pictures come in order.
    fn can_be_dragged(self: &Rc<Self>, child: &gtk::FlowBoxChild) {
        let source = gtk::DragSource::builder()
            .actions(gdk::DragAction::MOVE)
            .build();
        let weak = Rc::downgrade(self);
        source.connect_prepare(glib::clone!(
            #[weak]
            child,
            #[upgrade_or]
            None,
            move |_, _, _| {
                let ui = weak.upgrade()?;
                let at = index(&child).filter(|_| ui.editor.is_sorted())?;
                ui.editor.dragged.set(Some((at, at)));
                let value = u64::try_from(at).unwrap_or(0);
                Some(gdk::ContentProvider::for_value(&value.to_value()))
            }
        ));
        // Not dropped among the pictures: it goes back.
        let weak = Rc::downgrade(self);
        source.connect_drag_end(move |_, _, _| {
            let Some(ui) = weak.upgrade() else { return };
            if let Some((origin, now)) = ui.editor.dragged.take() {
                ui.editor.shift(now, origin);
            }
        });
        drag_picture(&source, child);
        child.add_controller(source);
    }

    /// Shows `collection`. The tiles stay while it has the same pictures.
    pub(super) fn show_open(self: &Rc<Self>, collection: &Collection) {
        let open = &self.editor;
        // Not under the pointer of the user.
        if open.dragged.get().is_some() {
            return;
        }
        let pictures = self.pictures_in(collection);
        let before = open.shown.replace(Some(collection.clone()));
        let is_photos = collection.name == COLLECTION_NAME;
        open.name_field.set_visible(!is_photos);
        open.fixed_name.set_visible(is_photos);
        if !open.name.is_editing() {
            open.name.set_text(&collection.name);
        }
        open.options.show(collection);
        let folders = self.folders_in(collection);
        let same = before
            .as_ref()
            .is_some_and(|before| before.name == collection.name)
            && *open.listed.borrow() == folders;
        if !same {
            self.show_folders(collection, &folders);
            open.listed.replace(folders);
        }
        if !same || *open.pictures.borrow() != pictures {
            self.fill_open(&pictures);
        }
        self.allow_removing();
        let turns = collection.taking_turns(&pictures, Some(&glib::home_dir()));
        let turns: HashSet<PathBuf> = turns.into_iter().collect();
        for (check, picture) in open.checks.borrow().iter().zip(&pictures) {
            let is_out = !turns.contains(picture);
            check.set_active(!is_out);
            if let Some(child) = check.ancestor(gtk::FlowBoxChild::static_type()) {
                if is_out {
                    child.add_css_class("st-left-out");
                } else {
                    child.remove_css_class("st-left-out");
                }
            }
        }
        let is_read = self.is_read(collection);
        let was_read = open.was_read.replace(is_read);
        if before.as_ref() != Some(collection) || pictures.is_empty() || is_read != was_read {
            open.say_hint(collection);
        }
    }

    /// The tiles of `pictures`, each with a box to leave it out, and one that was added on its own
    /// with a button that takes it out of the collection.
    fn fill_open(self: &Rc<Self>, pictures: &[PathBuf]) {
        let open = &self.editor;
        open.tiles.remove_all();
        open.pictures.replace(pictures.to_vec());
        let folders = paths(&open.listed.borrow());
        let mut checks = Vec::new();
        for picture in pictures {
            let name = picture
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_default();
            let check = Check::alone(&trf(msg!("{name} takes turns"), &[("name", &name)]));
            check.set_halign(gtk::Align::End);
            check.set_active(true);
            check.set_tooltip_text(Some(tr(msg!("Takes turns"))));
            let weak = Rc::downgrade(self);
            let path = picture.clone();
            check.connect_toggled(move |check| {
                if let Some(ui) = weak.upgrade().filter(|ui| !ui.syncing.get()) {
                    ui.leave_out(&path, !check.is_active());
                }
            });
            let mut corners: Vec<gtk::Widget> = vec![check.clone().upcast()];
            if !is_inside(picture, &folders) {
                corners.push(self.remove_button(picture, &name).upcast());
            }
            let corners: Vec<&gtk::Widget> = corners.iter().collect();
            let credit = self.photos.credit(picture);
            let tile = picture_tile(picture, credit.as_deref(), &corners);
            self.can_be_dragged(&tile);
            open.tiles.append(&tile);
            checks.push(check);
        }
        open.checks.replace(checks);
    }

    /// Greys the buttons that take something out while a risky change waits, as that offers to undo
    /// something already.
    fn allow_removing(&self) {
        let waits = self.model.pending_change().is_some();
        let tooltip = why_greyed_out(waits).unwrap_or_else(|| tr(REMOVE));
        let mut removes = self.editor.removes.borrow_mut();
        removes.retain(|button| button.upgrade().is_some());
        for button in removes.iter().filter_map(glib::WeakRef::upgrade) {
            button.set_sensitive(!waits);
            button.set_tooltip_text(Some(tooltip));
        }
    }

    /// The button that takes `picture`, called `name`, out of the open collection.
    fn remove_button(self: &Rc<Self>, picture: &Path, name: &str) -> gtk::Button {
        let remove = gtk::Button::from_icon_name("window-close-symbolic");
        remove.add_css_class("osd");
        remove.add_css_class("st-wallpaper-mark");
        remove.set_halign(gtk::Align::Start);
        remove.set_tooltip_text(Some(tr(REMOVE)));
        remove.update_property(&[gtk::accessible::Property::Label(&trf(
            msg!("Remove {name} from the collection"),
            &[("name", &name)],
        ))]);
        let weak = Rc::downgrade(self);
        let entry = tilde(picture);
        remove.connect_clicked(move |_| {
            if let Some(ui) = weak.upgrade() {
                ui.remove_from_open(&entry);
            }
        });
        self.editor.removes.borrow_mut().push(remove.downgrade());
        remove
    }

    /// The folders of `collection`, each with a button that takes it out. That of the photos stays.
    fn show_folders(self: &Rc<Self>, collection: &Collection, folders: &[String]) {
        let line = &self.editor.folders;
        while let Some(child) = line.first_child() {
            line.remove(&child);
        }
        line.set_visible(!folders.is_empty());
        for (folder, path) in folders.iter().zip(paths(folders)) {
            let name = path.file_name().map_or_else(
                || folder.clone(),
                |name| name.to_string_lossy().into_owned(),
            );
            let inside = gtk::Box::new(gtk::Orientation::Horizontal, 6);
            let label = one_line(style::DIM);
            label.set_text(&name);
            label.set_tooltip_text(Some(folder));
            inside.append(&gtk::Image::from_icon_name("folder-symbolic"));
            inside.append(&label);
            if !self.photos.is_fixed(&collection.name, folder) {
                let remove = gtk::Button::from_icon_name("window-close-symbolic");
                remove.add_css_class("flat");
                remove.add_css_class("image-button");
                remove.set_tooltip_text(Some(tr(REMOVE)));
                remove.update_property(&[gtk::accessible::Property::Label(&trf(
                    msg!("Remove {name} from the collection"),
                    &[("name", &name)],
                ))]);
                let weak = Rc::downgrade(self);
                let folder = folder.clone();
                remove.connect_clicked(move |_| {
                    if let Some(ui) = weak.upgrade() {
                        ui.remove_from_open(&folder);
                    }
                });
                self.editor.removes.borrow_mut().push(remove.downgrade());
                inside.append(&remove);
            }
            line.append(&inside);
        }
    }

    /// Whether `picture` was added to the open collection on its own, and isn't there with a
    /// folder of it.
    fn is_own(&self, picture: &Path) -> bool {
        let open = &self.editor;
        open.shown.borrow().is_some() && !is_inside(picture, &paths(&open.listed.borrow()))
    }

    /// Gives the open collection the name `new`, or says why it can't have it.
    fn rename_open(self: &Rc<Self>, new: &str) {
        let open = &self.editor;
        let old = open.shown.borrow().as_ref().map(|one| one.name.clone());
        let Some(old) = old.filter(|old| old != new) else {
            return;
        };
        if let Err(problem) = self.is_free_name(new) {
            open.name.set_text(&old);
            if !new.is_empty() {
                open.say(problem);
            }
            return;
        }
        self.acts_on(&old);
        self.rename(&old, new);
    }
}
