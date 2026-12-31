// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The output chooser of xdg-desktop-portal-wlr on the Environment page: the drop-down of
//! `environment.screencast_chooser` with the options whose tool isn't installed insensitive and
//! their reason; the display of `environment.screencast_output` picked from the connected ones;
//! and below the chooser, what keeps it from taking effect: a tool to install (the command to
//! copy), the user's own file that decides (read only, _Open in Editor_), a file of the system
//! Sway Things' file replaces, a session that isn't sway's.

use gtk::glib;
use gtk::prelude::*;
use sway_things_core::environment::screencast::{self, Chooser};
use sway_things_core::home::tilde;
use sway_things_core::packages;
use sway_things_core::paths::Dirs;
use sway_things_core::registry::Setting;
use sway_things_core::registry::environment::{SCREENCAST_CHOOSER, SCREENCAST_OUTPUT};

use super::DIRS;
use crate::i18n::{Msg, msg, tr, trf_rich};
use crate::model::Model;
use crate::widgets::SettingRow;
use crate::widgets::message;

// Messages used inside `glib::clone!` blocks, which xgettext can't look into: they are marked
// out here.
/// An option whose tool isn't installed.
const SLURP_MISSING: Msg = msg!("slurp isn't installed");
/// The menu without a launcher.
const MENU_MISSING: Msg = msg!(
    "No launcher is installed, such as fuzzel, wofi, rofi, bemenu or \
                                wmenu"
);
/// The empty choice of the display.
const NO_DISPLAY: Msg = msg!("None chosen");

/// The choices of the display to share: none, then the connected outputs.
pub fn choices(model: &Model, setting: &Setting) -> Option<Vec<(String, String)>> {
    (setting.key() == SCREENCAST_OUTPUT).then(|| output_choices(model))
}

fn output_choices(model: &Model) -> Vec<(String, String)> {
    let mut choices = vec![(String::new(), tr(NO_DISPLAY).to_owned())];
    choices.extend(model.output_choices());
    choices
}

/// Why `chooser` can't be picked here, if it can't: its tool isn't installed.
fn unavailable(chooser: Chooser, dirs: &Dirs) -> Option<&'static str> {
    match chooser {
        Chooser::Slurp if !screencast::has_slurp(dirs) => Some(tr(SLURP_MISSING)),
        Chooser::Menu if screencast::menu(dirs).is_none() => Some(tr(MENU_MISSING)),
        _ => None,
    }
}

/// Makes the rows of the output chooser follow the session: the options whose tool is missing
/// insensitive, the row locked while a file of the user's decides, the displays as they are
/// connected.
pub fn follow(model: &Model, row: &SettingRow) {
    let Some(setting) = row.setting() else {
        return;
    };
    match setting.key() {
        SCREENCAST_CHOOSER => {
            mark_unavailable(row);
            let lock = |row: &SettingRow| {
                let users = DIRS.with(|dirs| dirs.as_ref().and_then(screencast::users_config));
                row.set_sensitive(users.is_none());
            };
            lock(row);
            let row = row.downgrade();
            model.connect_changed(move |_| {
                if let Some(row) = row.upgrade() {
                    lock(&row);
                }
            });
        }
        SCREENCAST_OUTPUT => {
            let row = row.downgrade();
            model.connect_changed(move |model| {
                if let Some(row) = row.upgrade() {
                    row.set_choices(&output_choices(model));
                }
            });
        }
        _ => {}
    }
}

/// Draws the options of the chooser's drop-down, those whose tool is missing insensitive with
/// the reason below their label.
fn mark_unavailable(row: &SettingRow) {
    row.mark_unavailable(|id| {
        DIRS.with(|dirs| {
            dirs.as_ref()
                .and_then(|dirs| unavailable(Chooser::from_id(id), dirs))
                .map(ToOwned::to_owned)
        })
    });
}

/// Below the chooser: what keeps it from taking effect, followed as the settings change.
pub fn below(model: &Model, row: &SettingRow) -> Vec<gtk::Widget> {
    if row.setting().map(Setting::key) != Some(SCREENCAST_CHOOSER) {
        return Vec::new();
    }
    let notes = crate::widgets::message::notes();
    let follow = glib::clone!(
        #[weak]
        notes,
        move |model: &Model| fill(&notes, model)
    );
    follow(model);
    model.connect_changed(follow);
    vec![notes.upcast()]
}

/// Fills `notes` for the settings of `model`, and hides it while there is nothing to say.
fn fill(notes: &gtk::Box, model: &Model) {
    while let Some(child) = notes.first_child() {
        notes.remove(&child);
    }
    let Some(dirs) = DIRS.with(Clone::clone) else {
        notes.set_visible(false);
        return;
    };
    let chooser = model
        .state()
        .map_or(Chooser::Default, |state| Chooser::of(&state));
    if let Some(users) = screencast::users_config(&dirs) {
        notes.append(&line(trf_rich(
            msg!("{file} is your own and decides how to choose. It stays as it is."),
            &[("file", &tilde(&users))],
        )));
        let open = crate::editor::button(model, &users, Some(1));
        open.set_halign(gtk::Align::Start);
        notes.append(&open);
    } else {
        if !screencast::has_slurp(&dirs) {
            notes.append(&line(tr(msg!(
                "To ask by clicking a display, install slurp:"
            ))));
            for part in message::install_parts(&[screencast::SLURP.package]) {
                notes.append(&part);
            }
        }
        if screencast::menu(&dirs).is_none() {
            notes.append(&line(tr(msg!(
                "To pick from a menu, install a launcher such as fuzzel:"
            ))));
            for part in message::install_parts(&[&packages::FUZZEL]) {
                notes.append(&part);
            }
        }
        if chooser != Chooser::Default {
            if let Some(system) = screencast::shadowed(&dirs) {
                notes.append(&line(trf_rich(
                    msg!("Replaces {file} of the system for xdg-desktop-portal-wlr"),
                    &[("file", &system.display())],
                )));
            }
            if !dirs
                .desktops
                .iter()
                .any(|desktop| desktop == screencast::FILE_NAME)
            {
                notes.append(&line(tr(msg!(
                    "XDG_CURRENT_DESKTOP doesn't name sway, so xdg-desktop-portal-wlr doesn't read \
                     Sway Things' file"
                ))));
            }
        }
    }
    notes.set_visible(notes.first_child().is_some());
}

/// A line of text, dim.
fn line(said: impl Into<crate::i18n::Rich>) -> gtk::Widget {
    let label = crate::widgets::text::dim(said);
    label.upcast()
}
