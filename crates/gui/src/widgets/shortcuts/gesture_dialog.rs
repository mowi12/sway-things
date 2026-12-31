// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The dialog of a touchpad gesture, opened by a click on its line or by _Add Gesture…_: the
//! type (swipe, pinch or hold), the number of fingers (from the range of the type, or any), the
//! direction (one that fits the type, or any) and what it does, picked like a shortcut's action.
//! A line says when the gesture takes the place of another. _Remove_ and _Back to Your Config's
//! Gesture_ sit at the start of the buttons.
//!
//! A gesture that can't be changed here opens the same dialog without the parts that change it:
//! why it can't, and where it is.

use std::cell::RefCell;
use std::rc::Rc;

use gtk::prelude::*;
use sway_things_core::bindings::gestures::{self, GestureListing, GestureRow, GestureRowKind};
use sway_things_core::sway_config::bindings::gesture::{Direction, Kind};
use sway_things_core::sway_config::bindings::{Action, BindCommand, Gesture, GestureLine};

use super::action::ActionPicker;
use super::editor::caption;
use super::gestures::{change_row, store, title_of};
use super::parts;
use crate::i18n::{Msg, msg, tr, trf};
use crate::model::Model;
use crate::widgets::message;
use sway_things_ui::Message;

/// The fingers a new gesture starts with.
const FINGERS: u8 = 3;

thread_local! {
    /// The dialog opened last, for [`GestureDialog::last_opened`].
    static LAST: RefCell<Option<GestureDialog>> = const { RefCell::new(None) };
}

/// The dialog of a gesture.
#[derive(Debug, Clone)]
pub struct GestureDialog {
    window: gtk::Window,
    heading: gtk::Label,
    locked: Message,
    locked_text: gtk::Label,
    status: Message,
    status_text: gtk::Label,
    edit_part: gtk::Box,
    kind: gtk::DropDown,
    fingers: gtk::DropDown,
    direction_caption: gtk::Label,
    direction: gtk::DropDown,
    action: ActionPicker,
    place: gtk::Label,
    remove: gtk::Button,
    restore: gtk::Button,
    cancel: gtk::Button,
    save: gtk::Button,
    state: Rc<RefCell<Editing>>,
}

/// What the dialog edits.
#[derive(Debug, Default)]
struct Editing {
    /// The index of the row being changed, and the row.
    row: Option<(usize, GestureRow)>,
    /// The fingers the drop-down offers, 0 for any number.
    fingers: Vec<u8>,
    /// The directions the drop-down offers after "Any direction".
    directions: Vec<Direction>,
    model: Option<Model>,
}

impl GestureDialog {
    /// Opens the dialog for a new gesture (`row` is `None`) or for the gesture of the row at
    /// `row` of the model's listing, over the window of `from`.
    pub fn open(from: &impl IsA<gtk::Widget>, model: &Model, row: Option<usize>) {
        let dialog = Self::build(model);
        dialog.load(model, row);
        if let Some(parent) = from
            .root()
            .and_then(|root| root.downcast::<gtk::Window>().ok())
        {
            dialog.window.set_transient_for(Some(&parent));
        }
        dialog.window.present();
        LAST.with(|last| last.replace(Some(dialog)));
    }

    /// The dialog opened last, for the tests.
    pub fn last_opened() -> Option<Self> {
        LAST.with(|last| last.borrow().clone())
    }

    /// Its window.
    pub fn window(&self) -> &gtk::Window {
        &self.window
    }

    /// The drop-down of the type.
    pub fn kind_dropdown(&self) -> &gtk::DropDown {
        &self.kind
    }

    /// The drop-down of the fingers.
    pub fn fingers_dropdown(&self) -> &gtk::DropDown {
        &self.fingers
    }

    /// The drop-down of the direction.
    pub fn direction_dropdown(&self) -> &gtk::DropDown {
        &self.direction
    }

    /// Sets the action to the sway command `command`.
    pub fn set_sway(&self, command: &str) {
        self.action.set_sway(command);
        self.refresh();
    }

    /// The button _Save_.
    pub fn save_button(&self) -> &gtk::Button {
        &self.save
    }

    /// The button _Remove_.
    pub fn remove_button(&self) -> &gtk::Button {
        &self.remove
    }

    /// The button _Back to Your Config's Gesture_.
    pub fn restore_button(&self) -> &gtk::Button {
        &self.restore
    }

    /// What the line below the drop-downs says, if it shows.
    pub fn status(&self) -> Option<String> {
        self.status
            .is_visible()
            .then(|| self.status_text.text().to_string())
    }

    fn build(model: &Model) -> Self {
        let window = gtk::Window::builder()
            .modal(true)
            .default_width(crate::widgets::dialog::Width::Medium.pixels())
            .resizable(true)
            .destroy_with_parent(true)
            .title(tr(msg!("Gesture")))
            .build();
        window.add_css_class("st-dialog");
        window.add_css_class("st-gesture-dialog");
        let kinds: Vec<String> = Kind::ALL
            .iter()
            .map(|kind| kind.text().translated())
            .collect();
        let kinds: Vec<&str> = kinds.iter().map(String::as_str).collect();
        let (status, status_text) = parts::status_line(message::Kind::Info);
        let (locked, locked_text) = parts::status_line(message::Kind::Info);
        let dialog = Self {
            window,
            heading: gtk::Label::new(None),
            locked,
            locked_text,
            status,
            status_text,
            edit_part: gtk::Box::new(gtk::Orientation::Vertical, 8),
            kind: crate::widgets::fields::drop_down(&kinds),
            fingers: crate::widgets::fields::drop_down(&[]),
            direction_caption: caption(msg!("Direction")),
            direction: crate::widgets::fields::drop_down(&[]),
            action: ActionPicker::new(),
            place: crate::widgets::text::wrapped(""),
            remove: gtk::Button::with_label(tr(msg!("Remove"))),
            restore: gtk::Button::with_label(tr(msg!("Back to Your Config's Gesture"))),
            cancel: gtk::Button::with_label(tr(msg!("Cancel"))),
            save: gtk::Button::with_label(tr(msg!("Save"))),
            state: Rc::new(RefCell::new(Editing {
                model: Some(model.clone()),
                ..Editing::default()
            })),
        };
        dialog.lay_out();
        dialog.connect();
        dialog
    }

    /// Puts the widgets in the window.
    fn lay_out(&self) {
        self.heading.add_css_class("title-2");
        crate::widgets::text::wrap_centered(&self.heading);
        self.heading
            .set_accessible_role(gtk::AccessibleRole::Heading);
        let kind_caption = caption(msg!("Type"));
        kind_caption.set_mnemonic_widget(Some(&self.kind));
        let fingers_caption = caption(msg!("Fingers"));
        fingers_caption.set_mnemonic_widget(Some(&self.fingers));
        self.direction_caption
            .set_mnemonic_widget(Some(&self.direction));
        self.edit_part.append(&kind_caption);
        self.edit_part.append(&self.kind);
        self.edit_part.append(&fingers_caption);
        self.edit_part.append(&self.fingers);
        self.edit_part.append(&self.direction_caption);
        self.edit_part.append(&self.direction);
        self.edit_part.append(&caption(msg!("Action")));
        self.edit_part.append(self.action.kind());
        self.edit_part.append(self.action.part());
        self.place.add_css_class(crate::style::DIM);
        self.remove.add_css_class("destructive-action");
        self.save.add_css_class("suggested-action");
        let start = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        start.set_hexpand(true);
        start.append(&self.remove);
        start.append(&self.restore);
        let end = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        end.append(&self.cancel);
        end.append(&self.save);
        let buttons = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        buttons.add_css_class("st-shortcut-buttons");
        buttons.append(&start);
        buttons.append(&end);
        let content = gtk::Box::new(gtk::Orientation::Vertical, 12);
        content.set_margin_top(24);
        content.set_margin_bottom(16);
        content.set_margin_start(20);
        content.set_margin_end(20);
        content.append(&self.heading);
        content.append(&self.locked);
        content.append(&self.edit_part);
        content.append(&self.status);
        content.append(&self.place);
        content.append(&buttons);
        let scroller = gtk::ScrolledWindow::new();
        scroller.set_hscrollbar_policy(gtk::PolicyType::Never);
        scroller.set_propagate_natural_height(true);
        scroller.set_max_content_height(720);
        scroller.set_child(Some(&content));
        self.window.set_child(Some(&scroller));
        self.window.set_default_widget(Some(&self.save));
    }

    /// Follows the widgets.
    fn connect(&self) {
        let dialog = self.clone();
        self.kind.connect_selected_notify(move |_| {
            dialog.offer(dialog.chosen_kind(), FINGERS, None);
            dialog.refresh();
        });
        for dropdown in [&self.fingers, &self.direction] {
            let dialog = self.clone();
            dropdown.connect_selected_notify(move |_| dialog.refresh());
        }
        let dialog = self.clone();
        self.action.connect_changed(move || dialog.refresh());
        let dialog = self.clone();
        self.save.connect_clicked(move |_| dialog.store());
        let dialog = self.clone();
        self.remove.connect_clicked(move |_| {
            dialog.change_row(gestures::remove);
        });
        let dialog = self.clone();
        self.restore.connect_clicked(move |_| {
            dialog.change_row(gestures::restore);
        });
        let window = self.window.clone();
        self.cancel.connect_clicked(move |_| window.close());
        crate::widgets::dialog::on_escape(&self.window, GtkWindowExt::close);
        crate::widgets::dialog::let_go_once_closed(&self.window, || {});
    }

    /// Shows the gesture of the row at `index`, or a new one.
    fn load(&self, model: &Model, index: Option<usize>) {
        let row =
            index.and_then(|index| Some((index, model.gestures()?.rows().get(index)?.clone())));
        let Some((index, row)) = row else {
            self.set_heading(msg!("Add Gesture"));
            self.offer(Kind::Swipe, FINGERS, None);
            self.action.set_run("");
            self.remove.set_visible(false);
            self.restore.set_visible(false);
            self.place.set_visible(false);
            self.refresh();
            return;
        };
        let gesture = row.line.gesture;
        let kind = Kind::ALL
            .iter()
            .position(|kind| *kind == gesture.kind)
            .and_then(|at| u32::try_from(at).ok())
            .unwrap_or(0);
        self.kind.set_selected(kind);
        self.offer(
            gesture.kind,
            gesture.fingers,
            gesture.directions().first().copied(),
        );
        self.action
            .show(row.line.command.as_deref().unwrap_or_default());
        let lock = row.lock();
        let removed = matches!(row.kind, GestureRowKind::Removed { .. });
        if let Some(lock) = lock {
            self.window.set_title(Some(&title_of(&row)));
            self.heading.set_text(&title_of(&row));
            self.locked_text.set_text(&lock.text().translated());
            self.locked.set_visible(true);
            self.edit_part.set_visible(false);
            self.save.set_visible(false);
            self.remove.set_visible(false);
            self.cancel.set_label(tr(msg!("Close")));
        } else {
            self.set_heading(msg!("Change Gesture"));
            self.remove.set_visible(!removed);
        }
        self.restore.set_visible(matches!(
            row.kind,
            GestureRowKind::Changed { .. } | GestureRowKind::Removed { .. }
        ));
        self.place.set_text(&trf(
            msg!("{line} at {place}"),
            &[
                ("line", &row.line.config(false).unwrap_or_default()),
                ("place", &super::place(&row.source)),
            ],
        ));
        self.state.borrow_mut().row = Some((index, row));
        self.refresh();
    }

    fn set_heading(&self, title: Msg) {
        self.window.set_title(Some(tr(title)));
        self.heading.set_text(tr(title));
    }

    /// Fills the drop-downs of fingers and directions for `kind`, with `fingers` (0 for any)
    /// and `direction` (`None` for any) picked if the type has them.
    fn offer(&self, kind: Kind, fingers: u8, direction: Option<Direction>) {
        let mut counts = vec![0];
        counts.extend(kind.fingers());
        let labels: Vec<String> = counts
            .iter()
            .map(|count| match count {
                0 => tr(msg!("Any number")).to_owned(),
                count => count.to_string(),
            })
            .collect();
        let labels: Vec<&str> = labels.iter().map(String::as_str).collect();
        self.fingers.set_model(Some(&gtk::StringList::new(&labels)));
        let at = counts
            .iter()
            .position(|count| *count == fingers)
            .unwrap_or(0);
        self.fingers.set_selected(u32::try_from(at).unwrap_or(0));
        // A pinch is in, out or turning; sway also takes the way its fingers move, which is
        // offered only when the gesture already has it.
        let mut directions: Vec<Direction> = Direction::ALL
            .into_iter()
            .filter(|direction| direction.fits(kind))
            .filter(|direction| kind != Kind::Pinch || !direction.fits(Kind::Swipe))
            .collect();
        if let Some(direction) = direction.filter(|direction| !directions.contains(direction)) {
            directions.push(direction);
        }
        let mut labels = vec![tr(msg!("Any direction")).to_owned()];
        labels.extend(
            directions
                .iter()
                .map(|direction| tr(direction_name(*direction)).to_owned()),
        );
        let labels: Vec<&str> = labels.iter().map(String::as_str).collect();
        self.direction
            .set_model(Some(&gtk::StringList::new(&labels)));
        let at = direction
            .and_then(|direction| directions.iter().position(|known| *known == direction))
            .map_or(0, |at| at + 1);
        self.direction.set_selected(u32::try_from(at).unwrap_or(0));
        self.direction_caption.set_visible(!directions.is_empty());
        self.direction.set_visible(!directions.is_empty());
        let mut editing = self.state.borrow_mut();
        editing.fingers = counts;
        editing.directions = directions;
    }

    fn chosen_kind(&self) -> Kind {
        Kind::ALL
            .get(usize::try_from(self.kind.selected()).unwrap_or(0))
            .copied()
            .unwrap_or(Kind::Swipe)
    }

    /// The gesture the drop-downs say.
    fn gesture(&self) -> Gesture {
        let editing = self.state.borrow();
        let fingers = editing
            .fingers
            .get(usize::try_from(self.fingers.selected()).unwrap_or(0))
            .copied()
            .unwrap_or(0);
        let direction = usize::try_from(self.direction.selected())
            .ok()
            .and_then(|at| at.checked_sub(1))
            .and_then(|at| editing.directions.get(at).copied());
        Gesture::new(self.chosen_kind(), fingers, direction.as_slice())
    }

    /// The binding the dialog makes, or why it can't make one.
    fn line(&self) -> Result<GestureLine, String> {
        let action = self
            .action
            .action()
            .ok_or_else(|| tr(msg!("Pick an app")).to_owned())?;
        // The command of the gesture being changed stays as written while what it does stays.
        let kept = self
            .state
            .borrow()
            .row
            .as_ref()
            .and_then(|(_, row)| row.line.command.clone())
            .and_then(|command| BindCommand::new(&command).ok())
            .filter(|command| Action::of(command) == action);
        let command = match kept {
            Some(command) => command,
            None => action
                .command()
                .map_err(|error| error.text().translated())?,
        };
        let line = GestureLine::bind(self.gesture(), command.as_str());
        line.config(false)
            .map_err(|error| error.text().translated())?;
        Ok(line)
    }

    /// Shows what saving does, and whether it can.
    fn refresh(&self) {
        let line = self.line();
        let editing = self.state.borrow();
        let model = editing.model.clone();
        let edited = editing.row.as_ref().map(|(_, row)| row.clone());
        drop(editing);
        let status = match &line {
            // Nothing entered yet is no mistake: Save stays off, and its tooltip says why.
            Err(_) if self.action.is_empty() => None,
            Err(error) => Some(error.clone()),
            Ok(line) => model
                .and_then(|model| model.gestures())
                .and_then(|listing| {
                    let edited = edited.and_then(|row| listing.index_of(&row));
                    replaced(&listing, line, edited)
                }),
        };
        self.status_text
            .set_text(status.as_deref().unwrap_or_default());
        self.status.set_visible(status.is_some());
        self.save.set_sensitive(line.is_ok());
        self.save
            .set_tooltip_text(line.as_ref().err().map(String::as_str));
    }

    /// Saves the gesture and closes the dialog.
    fn store(&self) {
        let Ok(line) = self.line() else {
            return;
        };
        let (model, edited) = {
            let editing = self.state.borrow();
            (
                editing.model.clone(),
                editing.row.as_ref().map(|(_, row)| row.clone()),
            )
        };
        if let Some(model) = model {
            store(&model, |listing, items| {
                let index = edited.as_ref().map(|row| listing.index_of(row));
                match index {
                    // The gesture changed since: the new one isn't lost.
                    Some(None) | None => gestures::save(listing, items, None, &line),
                    Some(index) => gestures::save(listing, items, index, &line),
                }
            });
        }
        self.window.close();
    }

    /// Removes or puts back the gesture of the row and closes the dialog.
    fn change_row(&self, change: fn(&[String], &GestureRow) -> Vec<String>) {
        let (model, row) = {
            let editing = self.state.borrow();
            (
                editing.model.clone(),
                editing.row.as_ref().map(|(_, row)| row.clone()),
            )
        };
        if let (Some(model), Some(row)) = (model, row) {
            change_row(&model, &row, change);
        }
        self.window.close();
    }
}

/// What saving `line` replaces: the gesture in effect with the same gesture, other than the row
/// at `edited`.
fn replaced(listing: &GestureListing, line: &GestureLine, edited: Option<usize>) -> Option<String> {
    let identity = line.identity();
    let (_, other) = listing.rows().iter().enumerate().find(|(index, row)| {
        row.in_effect && Some(*index) != edited && row.line.identity() == identity
    })?;
    Some(if other.lock().is_some() && other.source.after_ours {
        trf(
            msg!("Taken by \u{201c}{what}\u{201d}, which sway reads later, so it stays in effect"),
            &[("what", &title_of(other))],
        )
    } else {
        trf(
            msg!("Saving takes the place of \u{201c}{what}\u{201d}"),
            &[("what", &title_of(other))],
        )
    })
}

/// The name of `direction` in the drop-down.
fn direction_name(direction: Direction) -> Msg {
    match direction {
        Direction::Up => msg!("Up"),
        Direction::Down => msg!("Down"),
        Direction::Left => msg!("Left"),
        Direction::Right => msg!("Right"),
        Direction::Inward => msg!("In"),
        Direction::Outward => msg!("Out"),
        Direction::Clockwise => msg!("Clockwise"),
        Direction::Counterclockwise => msg!("Counterclockwise"),
    }
}
