// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The block every page shows a text to copy in: a command to run in a terminal, or a line to put
//! into a config file. The text comes from Sway Things or from the user's files and is only ever
//! shown as plain text.

use sway_things_ui::code::Language;
use sway_things_ui::{Code, copy_button};

use crate::i18n::{msg, tr};

/// What the block holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// A command to run in a terminal.
    Command,
    /// A line to put into a file.
    Line,
}

/// A command or line to copy. Cheap to clone; every clone is the same block.
#[derive(Clone, Debug)]
pub struct CopyBlock {
    code: Code,
}

impl CopyBlock {
    /// A block with the command `text`.
    pub fn command(text: &str) -> Self {
        Self::new(Kind::Command, text)
    }

    /// A block with the line `text`.
    pub fn line(text: &str) -> Self {
        Self::new(Kind::Line, text)
    }

    /// A block of `kind` with `text`.
    pub fn new(kind: Kind, text: &str) -> Self {
        let (name, copy, language) = match kind {
            Kind::Command => (msg!("Command"), tr(msg!("Copy Command")), Language::Command),
            Kind::Line => (msg!("Line"), tr(msg!("Copy Line")), Language::Plain),
        };
        let code = Code::new(tr(name), text, language, copy_names(copy));
        code.set_wraps();
        Self { code }
    }

    /// The block, to put on a page.
    pub fn widget(&self) -> &Code {
        &self.code
    }

    /// Shows `text` instead, and copies it.
    pub fn set_text(&self, text: &str) {
        self.code.set_text(text);
    }

    /// The text the button copies.
    pub fn text(&self) -> String {
        self.code.text()
    }
}

/// The names of a button that copies, which says `copy`.
pub fn copy_names(copy: &str) -> copy_button::Names {
    copy_button::Names {
        copy: copy.to_owned(),
        copied: tr(msg!("Copied")).to_owned(),
    }
}

/// The command that installs `packages` here, or a plain list of them.
pub fn install_command(packages: &[&str]) -> String {
    sway_things_core::packages::Manager::detect().map_or_else(
        || packages.join(" "),
        |manager| manager.install_command(packages),
    )
}
