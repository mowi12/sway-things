// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The note below a switch of the on-screen display of SwayOSD: while the switch is on and
//! `swayosd-server` doesn't run, the keys do nothing, so it says so and how to start the server
//! with sway. Sway Things never starts it itself.

use std::path::PathBuf;

use gtk::glib;
use gtk::prelude::*;
use sway_things_core::bindings::ours::Group;
use sway_things_core::home::tilde;
use sway_things_core::include::IncludeStatus;
use sway_things_core::registry::Value;
use sway_things_core::swayosd::{self, Server};

use crate::i18n::{Rich, msg, tr, trf_rich};
use crate::model::Model;
use crate::widgets::{CopyBlock, message, text};

/// The line that starts the server with sway.
const START_LINE: &str = "exec swayosd-server";

/// The command that starts the server now: as a child of sway, so it outlives the terminal.
const START_NOW: &str = "swaymsg exec swayosd-server";

/// The note below the switch of the on-screen display of `group`, following `model` and checked
/// again whenever it is shown and the window comes back to the front.
pub(super) fn note(model: &Model, group: Group) -> gtk::Widget {
    let note = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    note.add_css_class("st-shortcut-osd");
    note.set_visible(false);
    let shown = std::rc::Rc::new(std::cell::RefCell::new(None));
    let turn = std::rc::Rc::new(std::cell::Cell::new(0u64));
    let follow = std::rc::Rc::new(glib::clone!(
        #[weak]
        note,
        move |model: &Model| {
            let started = turn.get().wrapping_add(1);
            turn.set(started);
            let Some((status, ours)) = asked(model, group) else {
                note.set_visible(false);
                return;
            };
            let turn = turn.clone();
            let shown = shown.clone();
            // Reading the unit directories blocks: off the main context.
            glib::spawn_future_local(async move {
                let server =
                    gtk::gio::spawn_blocking(move || swayosd::server(&status, &ours)).await;
                if turn.get() != started {
                    return;
                }
                let server = server.ok().filter(|server| *server != Server::Runs);
                note.set_visible(server.is_some());
                // Checked often: the same note stays, with the focus in it.
                if server.is_some() && *shown.borrow() != server {
                    if let Some(server) = &server {
                        fill(&note, server);
                    }
                    shown.replace(server);
                }
            });
        }
    ));
    follow(model);
    let changed = follow.clone();
    model.connect_changed(move |model| changed(model));
    // Started from a terminal meanwhile: checked again when shown and when the window comes back.
    let window_followed = std::cell::Cell::new(false);
    let weak = model.downgrade();
    note.connect_map(move |note| {
        let Some(model) = weak.upgrade() else { return };
        follow(&model);
        let window = note.root().and_downcast::<gtk::Window>();
        if let (Some(window), false) = (window, window_followed.replace(true)) {
            let follow = follow.clone();
            let weak = weak.clone();
            window.connect_is_active_notify(move |window| {
                if let (true, Some(model)) = (window.is_active(), weak.upgrade()) {
                    follow(&model);
                }
            });
        }
    });
    note.upcast()
}

/// What the server is looked for with while the display of `group` is on: the include status
/// with the user's config and the directory of the files Sway Things generates; `None` while it
/// is off.
fn asked(model: &Model, group: Group) -> Option<(IncludeStatus, PathBuf)> {
    let setting = sway_things_core::registry::Registry::builtin().get(group.osd)?;
    let on = model
        .view(setting, None)
        .is_some_and(|view| view.value == Value::Bool(true));
    if !on {
        return None;
    }
    let status = model.status()?;
    let locations = model.locations()?;
    Some((status, locations.directory().to_path_buf()))
}

/// Puts into `note` what to do about `server`, which doesn't run.
fn fill(note: &gtk::Box, server: &Server) {
    while let Some(child) = note.first_child() {
        note.remove(&child);
    }
    let say = |said: Rich| text::wrapped(said).upcast::<gtk::Widget>();
    let block = |block: &CopyBlock| block.widget().clone().upcast::<gtk::Widget>();
    let parts = match server {
        Server::Runs => return,
        Server::StartedByConfig { file, line } => vec![
            say(trf_rich(
                msg!(
                    "swayosd-server isn't running, so these keys do nothing. Your config starts \
                     it with sway at {place}. This command starts it now:"
                ),
                &[("place", &format!("{}:{line}", tilde(file)))],
            )),
            block(&CopyBlock::command(START_NOW)),
        ],
        Server::Unit(unit) => vec![
            say(trf_rich(
                msg!(
                    "swayosd-server isn't running, so these keys do nothing. The service \
                     {service} should start it. This command shows why it didn't:"
                ),
                &[("service", unit)],
            )),
            block(&CopyBlock::command(&format!(
                "systemctl --user status {unit}"
            ))),
        ],
        Server::Missing => vec![
            say(tr(msg!(
                "swayosd-server isn't running, so these keys do nothing. Add this line to your \
                 sway config to start it with sway:"
            ))
            .into()),
            block(&CopyBlock::line(START_LINE)),
            say(tr(msg!("This command starts it now:")).into()),
            block(&CopyBlock::command(START_NOW)),
        ],
    };
    let parts: Vec<&gtk::Widget> = parts.iter().collect();
    note.append(&message::inline(
        message::Kind::Warning,
        &message::blocks(&parts),
    ));
}
