// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! A collection or a folder as a row: its name and what it does, its buttons, and its pictures,
//! which go on sideways. Nothing in it changes its height, so the rows below stay where they are.

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use gtk::prelude::*;
use gtk::{gdk, gio, glib};
use sway_things_core::home::tilde;
use sway_things_core::wallpaper;
use sway_things_ui::shelf::{Names, Shelf};
use sway_things_ui::tile::{self, is_picked, pick};

use super::images::frame;
use super::{Ui, one_line};
use crate::i18n::{msg, tr, trf};
use crate::style;

/// The least size of a picture in a row, in pixels.
const TILE: (i32, i32) = (168, 105);

/// At most this many pictures are in a row; “Show All” has the others.
pub(super) const MOST: usize = 60;

pub(super) struct Row {
    pub(super) whole: gtk::Box,
    /// The name, with room for a badge beside it.
    pub(super) name: gtk::Box,
    pub(super) about: gtk::Label,
    pub(super) all: gtk::Button,
    pub(super) tiles: gtk::FlowBox,
    /// What stands in place of the pictures when there are none.
    pub(super) empty: gtk::Label,
    pub(super) shelf: Shelf,
    /// The pictures of `tiles`, in order.
    pub(super) pictures: RefCell<Vec<PathBuf>>,
}

impl Row {
    /// The row of `name`, with `buttons` before “Show All”.
    pub(super) fn new(name: &str, buttons: &[&gtk::Widget]) -> Self {
        let title = one_line("st-heading");
        title.set_accessible_role(gtk::AccessibleRole::Heading);
        title.set_text(name);
        let about = one_line(style::DIM);
        let texts = gtk::Box::new(gtk::Orientation::Vertical, 2);
        texts.set_hexpand(true);
        let name_line = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        name_line.append(&title);
        texts.append(&name_line);
        texts.append(&about);
        let all = gtk::Button::with_label(tr(msg!("Show All")));
        all.update_property(&[gtk::accessible::Property::Label(&trf(
            msg!("Show all pictures of {name}"),
            &[("name", &name)],
        ))]);
        let actions = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        for button in buttons {
            actions.append(*button);
        }
        actions.append(&all);
        actions.set_valign(gtk::Align::Center);
        let head = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        head.append(&texts);
        head.append(&actions);

        let tiles = gtk::FlowBox::new();
        tiles.set_homogeneous(true);
        tiles.add_css_class("st-wallpaper-grid");
        tiles.update_property(&[gtk::accessible::Property::Label(name)]);
        let shelf = Shelf::new(
            &tiles,
            Names {
                back: tr(msg!("Back")),
                onward: tr(msg!("More pictures")),
            },
        );
        let empty = super::label(style::DIM);
        empty.set_visible(false);
        let whole = gtk::Box::new(gtk::Orientation::Vertical, 6);
        whole.add_css_class("st-wallpaper-shelf");
        whole.append(&head);
        whole.append(&shelf);
        whole.append(&empty);
        Self {
            whole,
            name: name_line,
            about,
            all,
            tiles,
            empty,
            shelf,
            pictures: RefCell::default(),
        }
    }

    /// The first of `pictures` in the row, each as `tile` makes it, after `first`. Those that are
    /// there already stay as they are.
    pub(super) fn fill(
        &self,
        pictures: &[PathBuf],
        first: Option<&gtk::FlowBoxChild>,
        tile: impl Fn(&Path) -> gtk::FlowBoxChild,
    ) {
        let pictures = pictures.get(..MOST).unwrap_or(pictures);
        let is_empty = pictures.is_empty() && first.is_none();
        self.shelf.set_visible(!is_empty);
        self.empty.set_visible(is_empty);
        self.all.set_sensitive(!pictures.is_empty());
        if self.pictures.borrow().as_slice() == pictures && self.tiles.first_child().is_some() {
            return;
        }
        self.tiles.remove_all();
        if let Some(first) = first {
            shape_for_row(first);
            self.tiles.append(first);
        }
        for picture in pictures {
            let child = tile(picture);
            shape_for_row(&child);
            self.tiles.append(&child);
        }
        self.pictures.replace(pictures.to_vec());
    }

    /// Marks the tile at `index`, or none, and scrolls to it if it wasn't marked before.
    pub(super) fn mark(&self, index: Option<usize>) {
        let child = index
            .and_then(|index| i32::try_from(index).ok())
            .and_then(|index| self.tiles.child_at_index(index));
        let is_new = child.as_ref().is_some_and(|child| !is_picked(child));
        pick(&self.tiles, child.as_ref());
        if let (true, Some(child)) = (is_new, child) {
            // A row that was just made has its size only later.
            let weak = self.shelf.downgrade();
            glib::idle_add_local_once(move || {
                if let Some(row) = weak.upgrade() {
                    row.bring(&child);
                }
            });
        }
    }

    /// Grays the pictures and says `why`, or lets them be picked again. The others can still be
    /// looked at.
    pub(super) fn lock(&self, why: Option<&str>) {
        self.tiles.set_sensitive(why.is_none());
        // The pointer finds the shelf, not the tiles with tooltips of their own.
        self.tiles.set_can_target(why.is_none());
        self.shelf.set_tooltip_text(why);
    }

    /// The place of `picture` in the row.
    pub(super) fn position(&self, picture: &Path) -> Option<usize> {
        let pictures = self.pictures.borrow();
        pictures.iter().position(|other| other == picture)
    }
}

/// Gives `child` the size of a picture in a row.
pub(super) fn shape_for_row(child: &gtk::FlowBoxChild) {
    tile::keep_shape(child, TILE);
}

/// The tile of `picture`, with its path and `credit` as its tooltip and `corners` on it.
pub(super) fn picture_tile(
    picture: &Path,
    credit: Option<&str>,
    corners: &[&gtk::Widget],
) -> gtk::FlowBoxChild {
    let name = picture
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    let inside = frame(Some(picture));
    for corner in corners {
        corner.add_css_class("st-wallpaper-corner");
        corner.set_valign(gtk::Align::Start);
        inside.add_overlay(*corner);
    }
    let tile = super::shaped(&inside, &name);
    let path = tilde(picture);
    tile.set_tooltip_text(Some(&match credit {
        Some(credit) => format!("{path}\n{credit}"),
        None => path,
    }));
    tile
}

/// Adds pictures and folders that are dropped on `widget` to the collection `of` names.
pub(super) fn takes_files(
    ui: &Rc<Ui>,
    widget: &impl IsA<gtk::Widget>,
    of: impl Fn(&Ui) -> Option<String> + 'static,
) {
    let target = gtk::DropTarget::new(gdk::FileList::static_type(), gdk::DragAction::COPY);
    let weak = Rc::downgrade(ui);
    target.connect_drop(move |_, value, _, _| {
        let (Some(ui), Ok(files)) = (weak.upgrade(), value.get::<gdk::FileList>()) else {
            return false;
        };
        let paths: Vec<PathBuf> = files
            .files()
            .iter()
            .filter_map(gtk::gio::prelude::FileExt::path)
            .collect();
        let takes = !paths.is_empty() && ui.why_locked().is_none();
        let Some(name) = of(&ui).filter(|_| takes) else {
            return false;
        };
        let weak = Rc::downgrade(&ui);
        glib::spawn_future_local(async move {
            let is_ours = |path: &PathBuf| wallpaper::is_picture(path) || path.is_dir();
            let ours = gio::spawn_blocking(move || {
                paths.into_iter().filter(is_ours).collect::<Vec<PathBuf>>()
            });
            if let (Ok(ours), Some(ui)) = (ours.await, weak.upgrade())
                && !ours.is_empty()
            {
                ui.acts_on(&name);
                ui.add_to(&name, &ours);
            }
        });
        true
    });
    widget.add_controller(target);
}
