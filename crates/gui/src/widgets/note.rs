// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! A short note with _Undo_ over the bottom of the page: an item of the bar was removed, a preset
//! was applied, the page was reset.
//!
//! A page has one place for it ([`NotePlace`]). While a risky change waits there is no note, and
//! what would show one is greyed out ([`not_while_risky`]): only one thing at a time offers to undo
//! something.

use std::rc::Rc;

use gtk::glib;
use gtk::prelude::*;
use sway_things_ui::NotePlace;

use crate::i18n::{msg, tr};
use crate::model::Model;

/// What takes a change back.
type Undo = Rc<dyn Fn()>;

/// `page` with the place for its note.
pub fn place(page: &impl IsA<gtk::Widget>) -> NotePlace {
    NotePlace::new(page, tr(msg!("Undo")), tr(msg!("Dismiss")))
}

/// Takes the note at `place` away when a risky change or a new bar of `model` begins to wait.
pub fn follow(place: &NotePlace, model: &Model) {
    model.connect_changed(glib::clone!(
        #[weak]
        place,
        move |model| {
            if model.asks_to_keep() {
                place.close();
            }
        }
    ));
}

/// A note about what happened in one part of a page.
#[derive(Clone)]
pub struct Note {
    part: glib::WeakRef<gtk::Widget>,
    undo: Undo,
}

impl std::fmt::Debug for Note {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Note")
            .field("part", &self.part)
            .finish_non_exhaustive()
    }
}

impl Note {
    /// A note about `part` of a page, whose _Undo_ calls `undo`.
    pub fn new(part: &impl IsA<gtk::Widget>, undo: impl Fn() + 'static) -> Self {
        Self {
            part: part.as_ref().downgrade(),
            undo: Rc::new(undo),
        }
    }

    /// Says `text` over the bottom of the page the part is on.
    pub fn show(&self, text: &str) {
        let part = self.part.upgrade();
        if let Some(place) = part.as_ref().and_then(NotePlace::around) {
            place.show(text, Rc::clone(&self.undo));
        }
    }
}

/// Takes the note of the page `part` is on away, as something else changed since.
pub fn close(part: &gtk::Widget) {
    if let Some(place) = NotePlace::around(part) {
        place.close();
    }
}

/// Greys `part` out while a risky change or a new bar of `model` waits, as what it does offers to undo it.
pub fn not_while_risky(model: &Model, part: &impl IsA<gtk::Widget>) {
    let part = part.as_ref();
    let follow = glib::clone!(
        #[weak]
        part,
        move |model: &Model| {
            let waits = model.asks_to_keep();
            part.set_sensitive(!waits);
            part.set_tooltip_text(why_greyed_out(waits));
        }
    );
    follow(model);
    model.connect_changed(follow);
}

/// Why something that offers to undo itself is greyed out while a risky change `waits`.
pub fn why_greyed_out(waits: bool) -> Option<&'static str> {
    waits.then(|| tr(msg!("Keep or revert the change first")))
}
