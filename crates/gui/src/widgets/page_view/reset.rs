// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! _Reset Page_ in the header of a page: it removes every stored value of the page at once, and a
//! note offers _Undo_. Settings that can lock the user out keep their values, and the note names
//! them.

use gtk::glib;
use gtk::prelude::*;
use gtk::subclass::prelude::*;
use sway_things_core::apply::PageReset;
use sway_things_core::registry::{Page, Setting};

use super::super::note::{Note, why_greyed_out};
use super::PageView;
use crate::i18n::{msg, msg_plural, ntrf, tr};
use crate::model::Model;

impl PageView {
    /// Adds "Reset Page" to the header. It can only be pressed while the page has a stored value
    /// that can't lock the user out, and while no risky change waits. Pages with a body of their
    /// own add it themselves.
    pub fn add_page_reset(&self, model: &Model, page: Page) {
        let button = gtk::Button::with_label(tr(msg!("Reset Page")));
        let note = Note::new(
            &button,
            glib::clone!(
                #[weak]
                model,
                move || model.undo_page_reset(page)
            ),
        );
        button.connect_clicked(glib::clone!(
            #[weak]
            model,
            move |_| {
                let plan = model.page_reset(page);
                model.reset_page(page);
                note.show(&what_was_reset(&plan));
            }
        ));
        let follow = glib::clone!(
            #[weak]
            button,
            move |model: &Model| {
                let waits = model.pending_change().is_some();
                let writable = model.status().is_some_and(|status| status.is_active());
                let changed = !model.page_reset(page).removed.is_empty();
                button.set_sensitive(writable && changed && !waits);
                button.set_tooltip_text(why_greyed_out(waits));
            }
        );
        follow(model);
        model.connect_changed(follow);
        if let Some(header) = self.header() {
            header.set_end(&button);
        }
        if let Some(notes) = self.imp().notes.get() {
            notes.follow(model);
        }
        crate::cell::init(&self.imp().reset, button);
    }
}

/// What the note says after the reset of `plan`: how many settings were reset, and which keep
/// their values.
fn what_was_reset(plan: &PageReset) -> String {
    let settings: std::collections::BTreeSet<&str> =
        plan.removed.iter().map(|was| was.key).collect();
    let count = settings.len();
    let reset = ntrf(
        msg_plural!(
            "{count} setting of this page was reset",
            "{count} settings of this page were reset"
        ),
        count,
        &[("count", &count)],
    );
    if plan.kept.is_empty() {
        return reset;
    }
    let names: Vec<String> = plan.kept.iter().map(|setting| name(setting)).collect();
    let kept = ntrf(
        msg_plural!(
            "{settings} can lock you out and keeps its value. Reset it from its row.",
            "{settings} can lock you out and keep their values. Reset them from their rows."
        ),
        names.len(),
        &[("settings", &names.join(", "))],
    );
    format!("{reset}\n{kept}")
}

/// "Section › Title", or the title alone where they are the same.
fn name(setting: &Setting) -> String {
    let (section, title) = (tr(setting.section()), tr(setting.title()));
    if section == title {
        title.to_owned()
    } else {
        format!("{section} › {title}")
    }
}
