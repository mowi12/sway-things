// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The Pictures tab: a row for the wallpaper folder, which begins with the _Default_ tile, one for
//! each of its subfolders, and the folder's button to choose another.

use std::cell::RefCell;
use std::io;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use gtk::prelude::*;
use gtk::{gio, glib};
use sway_things_core::registry::wallpaper::{FOLDER, IMAGE};
use sway_things_core::registry::{Registry, Value};
use sway_things_core::wallpaper::{self, Collection, EXTENSIONS};
use sway_things_ui::Message;
use sway_things_ui::badge;
use sway_things_ui::shelf::Shelf;
use sway_things_ui::tile::{pick, picks_one};
use sway_things_ui::{Scene, appear};

use super::colors::solid;
use super::images::frame;
use super::naming::name_form;
use super::open::back_button;
use super::rows::{Row, picture_tile, shape_for_row};
use super::{Listing, Look, MAX_PICTURES, PER_ROW, Ui, grid, index, one_line, shaped};
use crate::i18n::{Msg, msg, msg_plural, ntrf, tr, trf};
use crate::style;
use crate::widgets::message;
use crate::widgets::setting_row::tilde;

/// The rows of the folders, or all pictures of the one that is open.
pub(super) struct Folders {
    scene: Scene,
    overview: gtk::Box,
    list: gtk::Box,
    /// Why the folder can't be read, with the button to choose another.
    problem: Message,
    why: gtk::Label,
    choose: gtk::Button,
    /// The row of each subfolder after that of the folder itself (`None`).
    pub(super) rows: RefCell<Vec<(Option<String>, Rc<Row>)>>,
    page: gtk::Box,
    /// The way back and the name of the open folder.
    head: gtk::Box,
    back: gtk::Button,
    name: gtk::Label,
    tiles: gtk::FlowBox,
    /// The pictures of `tiles`, in order.
    pictures: RefCell<Vec<PathBuf>>,
    /// The row whose folder is open.
    open: RefCell<Option<Rc<Row>>>,
}

impl Folders {
    pub(super) fn new() -> Self {
        let why = crate::widgets::text::wrapped("");
        let problem = message::inline(message::Kind::Warning, &why);
        problem.set_visible(false);
        Self {
            scene: Scene::default(),
            overview: gtk::Box::new(gtk::Orientation::Vertical, 14),
            list: gtk::Box::new(gtk::Orientation::Vertical, 22),
            problem,
            why,
            choose: gtk::Button::with_label(tr(CHOOSE_FOLDER)),
            rows: RefCell::default(),
            page: gtk::Box::new(gtk::Orientation::Vertical, 14),
            head: gtk::Box::new(gtk::Orientation::Horizontal, 8),
            back: back_button(tr(msg!("All Folders"))),
            name: one_line("st-heading"),
            tiles: grid(tr(msg!("Pictures")), PER_ROW),
            pictures: RefCell::default(),
            open: RefCell::default(),
        }
    }
}

impl Ui {
    /// The folder's name, with a menu to choose another folder or go back to the pictures
    /// folder.
    pub(super) fn picture_actions(self: &Rc<Self>) -> gtk::MenuButton {
        let content = gtk::Box::new(gtk::Orientation::Vertical, 0);
        let choose = gtk::Button::with_label(tr(CHOOSE_FOLDER));
        let reset = gtk::Button::new();
        for button in [&choose, &reset] {
            button.add_css_class("flat");
            if let Some(label) = button.child().and_downcast::<gtk::Label>() {
                label.set_xalign(0.0);
            }
            content.append(button);
        }
        let popover = gtk::Popover::new();
        popover.set_child(Some(&content));
        self.folder_button.set_popover(Some(&popover));
        let weak = Rc::downgrade(self);
        let reset_label = reset.clone();
        popover.connect_show(move |_| {
            if let Some(ui) = weak.upgrade() {
                reset_label.set_label(&trf(
                    msg!("Use {folder}"),
                    &[("folder", &tilde(&pictures_folder()))],
                ));
                reset_label.set_sensitive(ui.has_own_folder());
            }
        });
        let weak = Rc::downgrade(self);
        choose.connect_clicked(move |button| {
            if let Some(ui) = weak.upgrade() {
                ui.folder_button.popdown();
                ui.choose_folder(button);
            }
        });
        let weak = Rc::downgrade(self);
        reset.connect_clicked(move |_| {
            if let Some(ui) = weak.upgrade() {
                ui.folder_button.popdown();
                ui.trouble.acts_at(&ui.folders.list);
                ui.model.reset(FOLDER, None);
            }
        });
        self.folder_button.clone()
    }

    /// A row for the folder and for each of its subfolders, or all pictures of one.
    pub(super) fn pictures_tab(self: &Rc<Self>) -> Scene {
        let folders = &self.folders;
        folders.overview.append(&folders.list);
        folders.choose.set_valign(gtk::Align::Center);
        let choose = self.guards.around(&[folders.choose.upcast_ref()]);
        folders.problem.add_button(&choose);
        folders.overview.append(&folders.problem);
        let weak = Rc::downgrade(self);
        folders.choose.connect_clicked(move |button| {
            if let Some(ui) = weak.upgrade() {
                ui.choose_folder(button);
            }
        });
        folders.head.append(&folders.back);
        folders.head.append(&folders.name);
        folders.page.append(&folders.head);
        folders
            .page
            .append(&self.guards.around(&[folders.tiles.upcast_ref()]));
        let weak = Rc::downgrade(self);
        picks_one(&folders.tiles, move |child| {
            let Some(ui) = weak.upgrade() else { return };
            let picture = index(child).and_then(|at| ui.folders.pictures.borrow().get(at).cloned());
            if let Some(picture) = picture {
                ui.trouble.acts_at(&ui.folders.head);
                ui.pick_picture(&picture);
            }
        });
        let weak = Rc::downgrade(self);
        folders.back.connect_clicked(move |_| {
            if let Some(ui) = weak.upgrade() {
                ui.close_folder();
            }
        });
        folders.scene.change_to(&folders.overview);
        folders.scene.clone()
    }

    /// Shows all pictures of `subfolder`, or of the folder itself.
    fn open_folder(self: &Rc<Self>, subfolder: Option<&str>) {
        let folders = &self.folders;
        // At least as high as the rows, so the page doesn't move under the pointer.
        let least = folders.scene.height_request().max(folders.scene.height());
        folders.scene.set_height_request(least);
        let name = subfolder.map_or_else(|| self.folder_name(), str::to_owned);
        folders.name.set_text(&name);
        let pictures = self.pictures_of(subfolder);
        folders.tiles.remove_all();
        for picture in &pictures {
            folders.tiles.append(&self.folder_tile(picture));
        }
        folders.pictures.replace(pictures);
        let rows = folders.rows.borrow();
        let row = rows.iter().find(|(name, _)| name.as_deref() == subfolder);
        folders.open.replace(row.map(|(_, row)| Rc::clone(row)));
        drop(rows);
        self.select_picture(self.target().as_deref());
        folders.scene.change_to(&folders.page);
        folders.back.grab_focus();
    }

    /// Goes back to the rows, to that of the folder that was open.
    fn close_folder(&self) {
        let folders = &self.folders;
        folders.scene.set_height_request(-1);
        folders.scene.change_to(&folders.overview);
        if let Some(row) = folders.open.take() {
            row.all.grab_focus();
        }
    }

    /// The listed pictures of `subfolder`, or those of the folder itself.
    fn pictures_of(&self, subfolder: Option<&str>) -> Vec<PathBuf> {
        let listed = self.listed.borrow();
        listed
            .iter()
            .flat_map(|(_, pictures)| pictures.iter())
            .filter(|(sub, _)| sub.as_deref() == subfolder)
            .map(|(_, picture)| picture.clone())
            .collect()
    }

    /// The tile of `picture`, with the button that adds it to a collection.
    fn folder_tile(self: &Rc<Self>, picture: &Path) -> gtk::FlowBoxChild {
        let add = gtk::MenuButton::builder()
            .icon_name("list-add-symbolic")
            .halign(gtk::Align::End)
            .tooltip_text(tr(msg!("Add to Collection")))
            .build();
        add.add_css_class("osd");
        add.add_css_class("st-wallpaper-mark");
        let weak = Rc::downgrade(self);
        let path = picture.to_path_buf();
        // Made once it is needed: there is one for each picture.
        add.set_create_popup_func(move |button| {
            if let Some(ui) = weak.upgrade() {
                button.set_popover(Some(&ui.add_menu(button, &path)));
            }
        });
        let credit = self.photos.credit(picture);
        picture_tile(picture, credit.as_deref(), &[add.upcast_ref()])
    }

    /// The collections to add `picture` to, and a new one, for the `button` on it.
    fn add_menu(self: &Rc<Self>, button: &gtk::MenuButton, picture: &Path) -> gtk::Popover {
        let row = button.ancestor(Shelf::static_type());
        let place = row.unwrap_or_else(|| self.folders.head.clone().upcast());
        let items = gtk::Box::new(gtk::Orientation::Vertical, 0);
        let title = one_line(style::DIM);
        title.set_text(tr(msg!("Add to Collection")));
        title.add_css_class("st-wallpaper-menu-title");
        items.append(&title);
        let popover = gtk::Popover::builder()
            .child(&items)
            .has_arrow(false)
            .build();
        appear(&popover);
        let collections: Vec<Collection> = self
            .model
            .state()
            .map(|state| {
                let names = Collection::names(&state);
                names
                    .iter()
                    .map(|name| Collection::load(&state, name))
                    .collect()
            })
            .unwrap_or_default();
        let add = |name: &str, is_there: bool| {
            let item = gtk::Button::with_label(name);
            let name = name.to_owned();
            crate::widgets::menu::style_item(&item);
            item.set_sensitive(!is_there);
            let weak = Rc::downgrade(self);
            let path = picture.to_path_buf();
            let (popover, place) = (popover.downgrade(), place.downgrade());
            item.connect_clicked(move |_| {
                if let Some(popover) = popover.upgrade() {
                    popover.popdown();
                }
                if let (Some(ui), Some(place)) = (weak.upgrade(), place.upgrade()) {
                    ui.trouble.acts_at(&place);
                    ui.add_to(&name, std::slice::from_ref(&path));
                }
            });
            items.append(&item);
        };
        for collection in &collections {
            let turns = self.turns_of(collection);
            let is_there = turns.iter().any(|other| other == picture);
            add(&collection.name, is_there);
        }
        let new = gtk::Button::with_label(tr(msg!("New Collection…")));
        crate::widgets::menu::style_item(&new);
        let weak = Rc::downgrade(self);
        let path = picture.to_path_buf();
        let (menu, place) = (popover.downgrade(), place.downgrade());
        // The name is asked for in the menu's place, beside the picture it is about.
        new.connect_clicked(move |_| {
            let (Some(ui), Some(menu)) = (weak.upgrade(), menu.upgrade()) else {
                return;
            };
            let (path, place) = (path.clone(), place.clone());
            let form = name_form(&ui, move |ui, name| {
                if let Some(place) = place.upgrade() {
                    ui.trouble.acts_at(&place);
                    ui.add_to(&name, std::slice::from_ref(&path));
                }
            });
            menu.set_child(Some(&form));
            form.child_focus(gtk::DirectionType::TabForward);
        });
        items.append(&new);
        popover
    }

    /// The folder whose pictures are offered: the preference, else `~/Pictures`.
    pub(super) fn folder(&self) -> PathBuf {
        let preference = Registry::builtin()
            .get(FOLDER)
            .and_then(|setting| self.model.view(setting, None))
            .and_then(|view| match view.value {
                Value::Text(folder) if !folder.trim().is_empty() => {
                    Some(wallpaper::expand(folder.trim(), Some(&glib::home_dir())))
                }
                _ => None,
            });
        preference.unwrap_or_else(pictures_folder)
    }

    /// The name of the folder.
    fn folder_name(&self) -> String {
        let folder = self.folder();
        folder.file_name().map_or_else(
            || folder.display().to_string(),
            |name| name.to_string_lossy().into_owned(),
        )
    }

    /// Whether a wallpaper folder of its own is stored, in place of the pictures folder.
    fn has_own_folder(&self) -> bool {
        self.model
            .state()
            .is_some_and(|state| state.get(FOLDER, None).is_some())
    }

    /// Lists the folder's pictures again if the folder changed.
    pub(super) fn refresh_folder(self: &Rc<Self>) {
        let folder = self.folder();
        self.folder_button.set_label(&self.folder_name());
        self.folder_button.set_tooltip_text(Some(&tilde(&folder)));
        let same = self
            .listed
            .borrow()
            .as_ref()
            .is_some_and(|(listed, _)| *listed == folder);
        if same {
            return;
        }
        self.listed.replace(Some((folder.clone(), Vec::new())));
        self.close_folder();
        self.folders.problem.set_visible(false);
        let weak = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            let listed = {
                let folder = folder.clone();
                gio::spawn_blocking(move || list_folder(&folder)).await
            };
            let Some(ui) = weak.upgrade() else { return };
            if ui.listed.borrow().as_ref().map(|(listed, _)| listed) != Some(&folder) {
                return;
            }
            let Ok(listed) = listed else { return };
            if let Err(error) = &listed {
                ui.folders.why.set_text(&why_unread(&folder, error));
                ui.folders.problem.set_visible(true);
            }
            // The default can be picked without the folder.
            let pictures = listed.unwrap_or_default();
            ui.listed.replace(Some((folder, pictures)));
            ui.fill_folders();
            ui.lock();
        });
    }

    /// Lists the folder again each time the page shows: files may have come or gone, and a disk may
    /// have been mounted.
    pub(super) fn follow_folder(self: &Rc<Self>) {
        let weak = Rc::downgrade(self);
        self.body.connect_map(move |_| {
            let Some(ui) = weak.upgrade() else { return };
            super::images::forget_unreadable();
            let folder = ui.folder();
            let weak = weak.clone();
            glib::spawn_future_local(async move {
                let listed = {
                    let folder = folder.clone();
                    gio::spawn_blocking(move || list_folder(&folder)).await
                };
                let (Some(ui), Ok(listed)) = (weak.upgrade(), listed) else {
                    return;
                };
                let changed = {
                    let shown = ui.listed.borrow();
                    let before = shown.as_ref().filter(|(shown, _)| *shown == folder);
                    let failed = ui.folders.problem.is_visible();
                    before.is_some_and(|(_, before)| match &listed {
                        Ok(now) => failed || before != now,
                        Err(_) => !failed,
                    })
                };
                if changed {
                    ui.listed.replace(None);
                    ui.refresh_folder();
                }
            });
        });
    }

    /// A row for the folder, which begins with the default, and one for each subfolder with
    /// pictures.
    fn fill_folders(self: &Rc<Self>) {
        let folders = &self.folders;
        while let Some(child) = folders.list.first_child() {
            folders.list.remove(&child);
        }
        let subfolders: Vec<Option<String>> = {
            let listed = self.listed.borrow();
            let mut names: Vec<Option<String>> = vec![None];
            for (_, pictures) in listed.iter() {
                names.extend(pictures.iter().map(|(sub, _)| sub.clone()));
            }
            names.dedup();
            names
        };
        let target = self.target();
        let mut rows = Vec::new();
        for subfolder in subfolders {
            let name = subfolder.clone().unwrap_or_else(|| self.folder_name());
            let row = Rc::new(Row::new(&name, &[]));
            let pictures = self.pictures_of(subfolder.as_deref());
            row.about.set_text(&ntrf(
                msg_plural!("{count} picture", "{count} pictures"),
                pictures.len(),
                &[("count", &pictures.len())],
            ));
            let default = subfolder
                .is_none()
                .then(|| self.default_tile(target.as_deref()));
            row.fill(&pictures, default.as_ref(), |picture| {
                self.folder_tile(picture)
            });
            let weak = Rc::downgrade(self);
            let of = subfolder.clone();
            row.all.connect_clicked(move |_| {
                if let Some(ui) = weak.upgrade() {
                    ui.open_folder(of.as_deref());
                }
            });
            let (weak, of) = (Rc::downgrade(self), Rc::downgrade(&row));
            picks_one(&row.tiles, move |child| {
                let (Some(ui), Some(row)) = (weak.upgrade(), of.upgrade()) else {
                    return;
                };
                ui.trouble.acts_at(&row.shelf);
                if is_default(child) {
                    ui.use_default();
                    return;
                }
                let before = usize::from(starts_with_default(&row));
                let picture = index(child)
                    .and_then(|at| at.checked_sub(before))
                    .and_then(|at| row.pictures.borrow().get(at).cloned());
                if let Some(picture) = picture {
                    ui.pick_picture(&picture);
                }
            });
            folders.list.append(&row.whole);
            rows.push((subfolder, row));
        }
        folders.rows.replace(rows);
        self.select_picture(target.as_deref());
    }

    /// Puts the _Default_ tile for `target` first in the row of the folder, in place of the one
    /// there.
    pub(super) fn refresh_default(&self, target: Option<&str>) {
        let (picture, color) = self.fallback_look(target);
        let shown = (picture, color, self.fallback_origin(target));
        // The tile stays if it says the same, with its focus and its ring.
        if self.shown_default.borrow().as_ref() == Some(&shown) {
            return;
        }
        let rows = self.folders.rows.borrow();
        let Some((_, row)) = rows.first() else {
            return;
        };
        if let Some(first) = row.tiles.child_at_index(0).filter(is_default) {
            row.tiles.remove(&first);
        }
        let tile = self.default_tile(target);
        shape_for_row(&tile);
        row.tiles.insert(&tile, 0);
        drop(rows);
        self.shown_default.replace(Some(shown));
    }

    /// The tile of what `target` shows once Sway Things stores no wallpaper for it.
    fn default_tile(&self, target: Option<&str>) -> gtk::FlowBoxChild {
        let (picture, color) = self.fallback_look(target);
        let frame = frame(picture.as_deref());
        if picture.is_none() {
            let solid = gtk::Picture::for_paintable(&solid(color));
            solid.set_content_fit(gtk::ContentFit::Fill);
            frame.set_child(Some(&solid));
        }
        let origin = self.fallback_origin(target);
        // The name on the picture, as a collection's on a display tile.
        let badge = badge::badge(tr(msg!("Default")), None, badge::Look::Picture);
        badge.set_valign(gtk::Align::End);
        frame.add_overlay(&badge);
        let tile = shaped(&frame, &origin);
        tile.set_widget_name(DEFAULT);
        tile.set_tooltip_text(Some(&origin));
        tile
    }

    /// Marks the picture `target` shows, wherever it is: the default while Sway Things stores no
    /// wallpaper for it.
    pub(super) fn select_picture(&self, target: Option<&str>) {
        let is_default = self.own_keys(target).is_empty();
        let current = match self.look(target) {
            Look::Picture(image) if !is_default => {
                Some(wallpaper::expand(&image, Some(&glib::home_dir())))
            }
            _ => None,
        };
        for (_, row) in self.folders.rows.borrow().iter() {
            let before = usize::from(starts_with_default(row));
            let at = current.as_deref().and_then(|current| row.position(current));
            let default = (is_default && before == 1).then_some(0);
            row.mark(at.map(|at| at + before).or(default));
        }
        let at = current.and_then(|current| {
            let pictures = self.folders.pictures.borrow();
            pictures.iter().position(|picture| *picture == current)
        });
        let child = at
            .and_then(|at| i32::try_from(at).ok())
            .and_then(|at| self.folders.tiles.child_at_index(at));
        pick(&self.folders.tiles, child.as_ref());
    }

    /// Shows `picture` on the edited output.
    pub(super) fn pick_picture(&self, picture: &Path) {
        self.set(IMAGE, Value::Text(tilde(picture)));
        self.leave_collection();
    }

    /// Asks for the folder whose pictures are offered and stores it.
    pub(super) fn choose_folder(self: &Rc<Self>, button: &impl IsA<gtk::Widget>) {
        let dialog = gtk::FileDialog::builder()
            .title(tr(msg!("Choose the Wallpaper Folder")))
            .modal(true)
            .initial_folder(&gio::File::for_path(self.folder()))
            .build();
        let window = button.root().and_downcast::<gtk::Window>();
        let weak = Rc::downgrade(self);
        dialog.select_folder(window.as_ref(), gio::Cancellable::NONE, move |result| {
            if let (Some(ui), Some(path)) =
                (weak.upgrade(), result.ok().and_then(|folder| folder.path()))
            {
                ui.trouble.acts_at(&ui.folders.list);
                ui.model.set(FOLDER, None, Value::Text(tilde(&path)));
            }
        });
    }
}

const CHOOSE_FOLDER: Msg = msg!("Choose Folder…");

/// The widget name of the _Default_ tile.
const DEFAULT: &str = "st-wallpaper-default";

/// Whether `child` of the grid is the _Default_ tile.
fn is_default(child: &gtk::FlowBoxChild) -> bool {
    child.widget_name() == DEFAULT
}

/// Whether the pictures of `row` come after the _Default_ tile.
fn starts_with_default(row: &Row) -> bool {
    row.tiles.child_at_index(0).as_ref().is_some_and(is_default)
}

/// The pictures folder of the user (XDG), else `~/Pictures`.
fn pictures_folder() -> PathBuf {
    glib::user_special_dir(glib::UserDirectory::Pictures)
        .unwrap_or_else(|| glib::home_dir().join("Pictures"))
}

/// The filter of the picture dialogs.
pub(super) fn picture_filter() -> gtk::FileFilter {
    let filter = gtk::FileFilter::new();
    filter.set_name(Some(tr(msg!("Images"))));
    for extension in EXTENSIONS {
        filter.add_suffix(extension);
    }
    filter
}

/// Why the pictures of `folder` can't be listed, after `error`.
fn why_unread(folder: &Path, error: &io::Error) -> String {
    let folder = tilde(folder);
    match error.kind() {
        io::ErrorKind::NotFound => trf(msg!("{folder} doesn't exist"), &[("folder", &folder)]),
        io::ErrorKind::PermissionDenied => trf(
            msg!("You don't have permission to read {folder}"),
            &[("folder", &folder)],
        ),
        _ => trf(
            msg!("{folder} can't be read: {error}"),
            &[("folder", &folder), ("error", error)],
        ),
    }
}

/// The pictures of `folder` and of its subfolders, one level down, each with the name of its
/// subfolder; at most [`MAX_PICTURES`] of each.
pub(super) fn list_folder(folder: &Path) -> io::Result<Listing> {
    let mut pictures: Listing = wallpaper::pictures_in(folder)?
        .into_iter()
        .take(MAX_PICTURES)
        .map(|picture| (None, picture))
        .collect();
    let mut subfolders: Vec<PathBuf> = std::fs::read_dir(folder)?
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| {
            path.is_dir()
                && !path
                    .file_name()
                    .is_some_and(|name| name.to_string_lossy().starts_with('.'))
        })
        .collect();
    subfolders.sort();
    for subfolder in subfolders {
        let name = subfolder
            .file_name()
            .map(|name| name.to_string_lossy().into_owned());
        let inside = wallpaper::pictures_in(&subfolder).unwrap_or_default();
        let shown = inside.into_iter().take(MAX_PICTURES);
        pictures.extend(shown.map(|picture| (name.clone(), picture)));
    }
    Ok(pictures)
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::list_folder;

    #[test]
    fn the_pictures_know_their_subfolder() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("b.png"), b"").unwrap();
        std::fs::create_dir(dir.path().join("Holidays")).unwrap();
        std::fs::write(dir.path().join("Holidays/a.jpg"), b"").unwrap();
        std::fs::create_dir(dir.path().join(".cache")).unwrap();
        std::fs::write(dir.path().join(".cache/c.png"), b"").unwrap();
        let listed = list_folder(dir.path()).unwrap();
        let names: Vec<(Option<&str>, &str)> = listed
            .iter()
            .map(|(sub, path)| (sub.as_deref(), path.file_name().unwrap().to_str().unwrap()))
            .collect();
        assert_eq!(names, [(None, "b.png"), (Some("Holidays"), "a.jpg")]);
        assert!(list_folder(Path::new("/nonexistent/folder")).is_err());
    }
}
