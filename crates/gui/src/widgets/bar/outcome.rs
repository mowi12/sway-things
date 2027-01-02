// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! What the card of the bar program says about the last bar that was set up: why the user's own
//! is back without their asking, with what waybar wrote or the commands for its systemd service
//! ([`crate::model::SwitchedBack`]), and what couldn't be taken over from their Waybar config.

use std::cell::RefCell;
use std::rc::Rc;

use gtk::prelude::*;
use sway_things_ui::Folding;

use super::{Ctx, follow};
use crate::i18n::{msg, tr};
use crate::model::SwitchedBack;
use crate::widgets::{CopyBlock, message, text};

/// The part of the card, empty while there is nothing to say.
pub fn section(ctx: &Rc<Ctx>) -> gtk::Box {
    let root = gtk::Box::new(gtk::Orientation::Vertical, 8);
    root.add_css_class("st-bar-outcome");
    root.set_visible(false);
    let shown: RefCell<(Option<SwitchedBack>, Vec<String>)> = RefCell::default();
    let (weak, holder) = (Rc::downgrade(ctx), root.downgrade());
    follow(ctx.model(), &root, move || {
        let (Some(ctx), Some(root)) = (weak.upgrade(), holder.upgrade()) else {
            return;
        };
        let bar = ctx.model().bar();
        let now = (bar.switched_back(), bar.import_notes());
        if *shown.borrow() == now {
            return;
        }
        while let Some(child) = root.first_child() {
            root.remove(&child);
        }
        let (back, notes) = &now;
        if let Some(back) = back {
            switched_back(&root, back);
        }
        if !notes.is_empty() {
            root.append(&message::new(
                message::Kind::Info,
                format!(
                    "{}\n{}",
                    tr(msg!("Your Waybar config was read, with notes:")),
                    notes.join("\n")
                ),
            ));
        }
        root.set_visible(root.first_child().is_some());
        shown.replace(now);
    });
    root
}

/// Says in `root` why the bar before is back.
fn switched_back(root: &gtk::Box, back: &SwitchedBack) {
    root.append(&message::new(
        message::Kind::Warning,
        format!("{} {}", tr(back.what), tr(back.why)),
    ));
    if !back.log.is_empty() {
        let lines = text::wrapped(back.log.join("\n"));
        lines.add_css_class("monospace");
        lines.add_css_class(crate::style::DIM);
        lines.set_selectable(true);
        root.append(&Folding::new(tr(msg!("What Waybar said")), &lines));
    }
    if let Some(commands) = &back.service {
        root.append(&text::dim(tr(msg!(
            "To have sway start the bar of the Bar page instead, turn the service off and set up \
             the bar again. Run the first command in a terminal yourself. The second one takes it \
             back."
        ))));
        for command in [&commands.change, &commands.undo] {
            root.append(CopyBlock::command(command).widget());
        }
    }
}
