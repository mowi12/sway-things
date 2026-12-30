// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The question whether to keep a new bar, in the window's banner like that of the safety net:
//! it shows on every page, says that the bar starts, then counts down once it runs
//! ([`crate::model::BarTrial`]). Closing the window goes back to the bar before first.

use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use gtk::glib;
use gtk::prelude::*;
use sway_things_ui::Message;

use crate::i18n::{msg, tr, trf};
use crate::model::{BarTrial, Model};

/// What the banner says about `trial`.
fn text(trial: BarTrial) -> String {
    match trial.left() {
        None => tr(msg!("Starting the new bar…")).to_owned(),
        Some(left) => trf(
            msg!("Keep this bar? Reverting in {seconds} s"),
            &[(
                "seconds",
                &(left.as_secs() + u64::from(left.subsec_nanos() > 0)),
            )],
        ),
    }
}

/// Has `banner` of `window` ask whether to keep a new bar while one of `model` waits.
pub fn follow(window: &gtk::Window, banner: &Message, model: &Model) {
    let keep = gtk::Button::with_label(tr(msg!("Keep")));
    let revert = gtk::Button::with_label(tr(msg!("Revert")));
    keep.connect_clicked(glib::clone!(
        #[weak]
        model,
        move |_| model.bar().keep()
    ));
    revert.connect_clicked(glib::clone!(
        #[weak]
        model,
        move |_| model.bar().revert()
    ));
    banner.add_button(&keep);
    banner.add_button(&revert);
    // The trial the banner shows, so the countdown and the focus start once.
    let shown: Rc<Cell<Option<BarTrial>>> = Rc::default();
    let closing: Rc<Cell<bool>> = Rc::default();
    model.connect_changed(glib::clone!(
        #[weak]
        window,
        #[weak]
        banner,
        #[strong]
        closing,
        move |model| {
            let Some(trial) = model.bar().trial() else {
                shown.set(None);
                banner.set_open(false);
                // Once the bar before is stored and sway reloaded.
                if closing.get() && !model.is_busy() {
                    closing.set(false);
                    glib::idle_add_local_once(glib::clone!(
                        #[weak]
                        window,
                        move || window.close()
                    ));
                }
                return;
            };
            let before = shown.replace(Some(trial));
            if before == Some(trial) {
                return;
            }
            let text = text(trial);
            banner.set_text(&text);
            banner.count_down(trial.left());
            // Kept once it shows.
            keep.set_sensitive(trial.left().is_some());
            banner.set_open(true);
            if before.is_none() {
                // Revert has the focus, so a stray key press goes back instead of keeping it.
                GtkWindowExt::set_focus(&window, Some(&revert));
                tick(&banner, model);
            }
            sway_things_ui::announce(&banner, &text, gtk::AccessibleAnnouncementPriority::High);
        }
    ));
    window.connect_close_request(glib::clone!(
        #[weak]
        model,
        #[upgrade_or]
        glib::Propagation::Proceed,
        move |_| {
            if model.bar().trial().is_none() {
                return glib::Propagation::Proceed;
            }
            closing.set(true);
            model.bar().revert();
            glib::Propagation::Stop
        }
    ));
}

/// Keeps the seconds in the text of `banner` right while a bar of `model` waits.
fn tick(banner: &Message, model: &Model) {
    glib::timeout_add_local(
        Duration::from_millis(250),
        glib::clone!(
            #[weak]
            banner,
            #[weak]
            model,
            #[upgrade_or]
            glib::ControlFlow::Break,
            move || match model.bar().trial() {
                Some(trial) => {
                    banner.set_text(&text(trial));
                    glib::ControlFlow::Continue
                }
                None => glib::ControlFlow::Break,
            }
        ),
    );
}
