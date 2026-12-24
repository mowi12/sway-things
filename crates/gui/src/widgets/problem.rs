// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! What went wrong with one row, right below it: it unfolds there, stays until the next try or
//! until the user closes it, and can hold a command that does the same in a terminal.

use gtk::prelude::*;
use sway_things_ui::message::{Kind, Placement};
use sway_things_ui::{Message, Unfold};

use super::copy_block::CopyBlock;
use crate::i18n::{msg, tr};

/// Why something failed, as the user reads it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Trouble {
    /// The reason.
    pub text: String,
    /// The command that does it in a terminal, if that helps.
    pub command: Option<String>,
}

impl From<String> for Trouble {
    fn from(text: String) -> Self {
        Self {
            text,
            command: None,
        }
    }
}

/// The place below a row for what went wrong with it, folded away until then.
#[derive(Debug, Clone)]
pub struct Problem {
    message: Message,
    command: CopyBlock,
    unfold: Unfold,
}

impl Default for Problem {
    fn default() -> Self {
        let message = Message::new(Kind::Error, Placement::Row, "");
        message.set_closable(tr(msg!("Dismiss")));
        let command = CopyBlock::command("");
        let unfold = Unfold::new(command.widget());
        let below = unfold.clone();
        message.connect_dismissed(move |_| below.set_open(false));
        Self {
            message,
            command,
            unfold,
        }
    }
}

impl Problem {
    /// `line` with this below it, about `control`.
    pub fn below(&self, line: &gtk::Box, control: &impl IsA<gtk::Widget>) -> gtk::Box {
        self.message.set_about(control);
        let row = gtk::Box::new(gtk::Orientation::Vertical, 0);
        row.append(line);
        row.append(&self.message);
        row.append(&self.unfold);
        row
    }

    /// Says what went wrong.
    pub fn say(&self, trouble: &Trouble) {
        self.message.say(Kind::Error, &trouble.text);
        if let Some(command) = &trouble.command {
            self.command.set_text(command);
        }
        self.unfold.set_open(trouble.command.is_some());
    }

    /// Folds it away: another try begins.
    pub fn clear(&self) {
        self.message.set_open(false);
        self.unfold.set_open(false);
    }

    /// What it says, empty while folded away.
    pub fn text(&self) -> String {
        if self.message.open() {
            self.message.text()
        } else {
            String::new()
        }
    }

    /// The command it shows, empty without one.
    pub fn command(&self) -> String {
        if self.unfold.is_open() {
            self.command.text()
        } else {
            String::new()
        }
    }
}
