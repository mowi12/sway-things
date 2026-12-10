// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The warning on the Bar page about an icon font the bar needs that isn't installed: which
//! font, what needs it (the items whose definitions show its icons, or the bar's font), and how
//! to install it on this distribution, else where to get it ([`icon_fonts`]). The installed
//! fonts are asked with `fc-list` on the blocking pool, again only when the definitions or the
//! bar's font change; nothing shows while waybar isn't the bar.

use std::cell::RefCell;
use std::rc::Rc;

use gtk::prelude::*;
use gtk::{gio, glib};
use sway_things_core::bar::icon_fonts::{self, FcList};
use sway_things_core::packages::Manager;
use sway_things_core::registry::{Value, bar as keys};

use super::{Ctx, follow};
use crate::widgets::message;

/// The place of the warnings, empty while every icon font is there.
pub fn warnings(ctx: &Rc<Ctx>) -> gtk::Box {
    let holder = gtk::Box::new(gtk::Orientation::Vertical, 8);
    holder.add_css_class("st-bar-fonts");
    holder.set_visible(false);
    // What the fonts were last asked for: the definitions and the bar's font.
    let asked: Rc<RefCell<Option<String>>> = Rc::default();
    let weak = Rc::downgrade(ctx);
    let shown = holder.downgrade();
    follow(ctx.model(), &holder, move || {
        let (Some(ctx), Some(holder)) = (weak.upgrade(), shown.upgrade()) else {
            return;
        };
        let waybar = matches!(ctx.value(keys::BACKEND), Some(Value::Choice(id)) if id == "waybar");
        let font = match ctx.value(keys::FONT) {
            Some(Value::Text(font)) => Some(font),
            _ => None,
        };
        let modules = ctx.shown_modules();
        let key = waybar.then(|| format!("{}\n{font:?}", modules.text()));
        if *asked.borrow() == key {
            return;
        }
        asked.replace(key.clone());
        if key.is_none() {
            holder.set_visible(false);
            return;
        }
        let modules = (*modules).clone();
        let asked = Rc::clone(&asked);
        glib::spawn_future_local(async move {
            let found = gio::spawn_blocking(move || {
                let missing = icon_fonts::missing(&modules, font.as_deref(), &FcList::new(None));
                (missing, Manager::detect())
            })
            .await;
            // A newer question replaced this one meanwhile.
            if *asked.borrow() != key {
                return;
            }
            let (missing, manager) = found.unwrap_or_default();
            while let Some(child) = holder.first_child() {
                holder.remove(&child);
            }
            for missing in &missing {
                let (message, hint) = missing.describe(manager);
                let text = format!("{} {}", message.translated(), hint.translated());
                holder.append(&message::framed(
                    message::Kind::Warning,
                    &crate::widgets::text::wrapped(&text),
                    &[],
                ));
            }
            holder.set_visible(!missing.is_empty());
        });
    });
    holder
}
