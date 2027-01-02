// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The card of the bar program above the rows: which bar Sway Things sets up, in one line and
//! plain words, with the one button that sets up another or goes back to the user's own
//! ([`super::setup`]), what the last one told ([`super::outcome`]), and below it how the bar runs
//! ([`super::status`]).
//!
//! Without a choice the user's own bar stays as it is, which is why Sway Things never picks a
//! program by itself.

use std::rc::Rc;

use gtk::prelude::*;
use sway_things_ui::Folding;

use super::setup::{self, Program};
use super::{Ctx, earlier, follow, outcome, status};
use crate::i18n::{msg, tr};
use crate::widgets::note::why_greyed_out;

/// The card of the bar program, following the settings.
pub fn card(ctx: &Rc<Ctx>) -> gtk::Box {
    let card = gtk::Box::new(gtk::Orientation::Vertical, 10);
    card.add_css_class("st-bar-program");
    crate::widgets::list::card(&card, crate::widgets::list::Card::Regular);
    let head = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    let icon = gtk::Image::from_icon_name("preferences-desktop-display-symbolic");
    icon.set_icon_size(gtk::IconSize::Large);
    icon.set_valign(gtk::Align::Center);
    icon.set_accessible_role(gtk::AccessibleRole::Presentation);
    head.append(&icon);
    let texts = gtk::Box::new(gtk::Orientation::Vertical, 2);
    texts.set_hexpand(true);
    texts.set_valign(gtk::Align::Center);
    let title = gtk::Label::new(None);
    crate::widgets::text::wrap(&title);
    title.add_css_class("heading");
    let subtitle = gtk::Label::new(None);
    crate::widgets::text::wrap(&subtitle);
    subtitle.add_css_class(crate::style::DIM);
    texts.append(&title);
    texts.append(&subtitle);
    head.append(&texts);
    let change = gtk::Button::new();
    change.set_valign(gtk::Align::Center);
    let weak = Rc::downgrade(ctx);
    change.connect_clicked(move |button| {
        if let Some(ctx) = weak.upgrade() {
            setup::open(&ctx, button.upcast_ref());
        }
    });
    let earlier = gtk::Button::with_label(tr(msg!("Earlier Bars…")));
    earlier.set_valign(gtk::Align::Center);
    let weak = Rc::downgrade(ctx);
    earlier.connect_clicked(move |button| {
        if let Some(ctx) = weak.upgrade() {
            earlier::open(&ctx, button.upcast_ref());
        }
    });
    head.append(&earlier);
    head.append(&change);
    card.append(&head);
    card.append(&outcome::section(ctx));
    let status = status::Status::new(ctx.model());
    let details = Folding::new(tr(msg!("Details")), status.widget());
    details.add_css_class("st-bar-details");
    card.append(&details);
    // The state in one line under the program; details open by themselves when something needs
    // the user, once.
    let told = subtitle.downgrade();
    let shown = details.downgrade();
    let opened = Rc::new(std::cell::Cell::new(false));
    let lines = status.clone();
    status.connect_state(move |state, attention, details_say_more| {
        if let Some(subtitle) = told.upgrade() {
            subtitle.set_text(state);
            if attention {
                subtitle.add_css_class("st-attention");
            } else {
                subtitle.remove_css_class("st-attention");
            }
        }
        if let Some(details) = shown.upgrade() {
            details.set_visible(!lines.is_empty());
            if details_say_more && !opened.replace(true) {
                details.set_open(true);
            }
        }
    });
    status.update(ctx.model());
    let weak = Rc::downgrade(ctx);
    follow(ctx.model(), &card, move || {
        let Some(ctx) = weak.upgrade() else { return };
        let now = Program::current(&ctx);
        let (heading, button) = match now {
            Program::Waybar => (msg!("Bar program: Waybar"), msg!("Change…")),
            Program::Swaybar => (msg!("Bar program: swaybar"), msg!("Change…")),
            Program::Own => (msg!("No bar is set up here"), msg!("Set Up a Bar…")),
        };
        title.set_text(tr(heading));
        change.set_label(tr(button));
        // Also where a bar of the user's still shows in place of the one set up.
        if now == Program::Own || (now == Program::Waybar && setup::replaces_own(&ctx)) {
            change.add_css_class("suggested-action");
        } else {
            change.remove_css_class("suggested-action");
        }
        let waits = ctx.model().asks_to_keep();
        for button in [&earlier, &change] {
            button.set_sensitive(ctx.writable() && !waits);
            button.set_tooltip_text(why_greyed_out(waits));
        }
    });
    card
}
