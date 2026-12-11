// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The block every page shows a text to copy in: a command to run in a terminal, with a `$`
//! before it, or a line to put into a config file. It is set off from the text around it, in
//! monospace, wraps only between words (never inside a word, never with a hyphen), puts each
//! part of a long command (`&&`, `|`) on a line of its own, and has its copy button inside it,
//! which says _Copied_ for a moment.
//!
//! What is copied is always the text as given; the line breaks are only shown. The text comes
//! from Sway Things or from the user's files and is only ever shown as plain text.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

use gtk::glib;
use gtk::prelude::*;

use crate::i18n::{msg, tr};
use crate::style;

/// How long the button says _Copied_.
const COPIED_FOR: Duration = Duration::from_secs(2);

/// What the block holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// A command to run in a terminal.
    Command,
    /// A line to put into a file.
    Line,
}

impl Kind {
    /// The name of the copy button.
    fn copy(self) -> &'static str {
        match self {
            Self::Command => tr(msg!("Copy Command")),
            Self::Line => tr(msg!("Copy Line")),
        }
    }
}

/// A command or line to copy. Cheap to clone; every clone is the same block.
#[derive(Clone, Debug)]
pub struct CopyBlock {
    root: gtk::Box,
    label: gtk::Label,
    button: gtk::Button,
    kind: Kind,
    /// The text as given, which the button copies.
    text: Rc<RefCell<String>>,
    /// Counts the clicks, so only the latest one's timeout takes _Copied_ back.
    clicks: Rc<Cell<u32>>,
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
        let root = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        root.add_css_class("st-copy-block");
        if kind == Kind::Command {
            let prompt = gtk::Label::new(Some("$"));
            prompt.add_css_class("monospace");
            prompt.add_css_class(style::DIM);
            prompt.set_valign(gtk::Align::Start);
            prompt.set_accessible_role(gtk::AccessibleRole::Presentation);
            root.append(&prompt);
        }
        let label = gtk::Label::new(None);
        label.add_css_class("monospace");
        label.set_xalign(0.0);
        label.set_hexpand(true);
        label.set_valign(gtk::Align::Center);
        label.set_selectable(true);
        // The button is the keyboard's way to the text.
        label.set_focusable(false);
        crate::widgets::text::wrap(&label);
        let attributes = gtk::pango::AttrList::new();
        attributes.insert(gtk::pango::AttrInt::new_insert_hyphens(false));
        label.set_attributes(Some(&attributes));
        root.append(&label);
        let button = gtk::Button::from_icon_name("edit-copy-symbolic");
        button.add_css_class("flat");
        button.set_valign(gtk::Align::Start);
        root.append(&button);
        let block = Self {
            root,
            label,
            button,
            kind,
            text: Rc::default(),
            clicks: Rc::default(),
        };
        block.set_text(text);
        show_copy(&block.button, kind);
        // The handler holds the text and the count, not the block: the block holds the button.
        let copied = Rc::clone(&block.text);
        let clicks = Rc::clone(&block.clicks);
        block.button.connect_clicked(move |button| {
            button.clipboard().set_text(&copied.borrow());
            button.set_icon_name("object-select-symbolic");
            button.set_tooltip_text(Some(tr(msg!("Copied"))));
            let click = clicks.get().wrapping_add(1);
            clicks.set(click);
            let clicks = Rc::clone(&clicks);
            glib::timeout_add_local_once(
                COPIED_FOR,
                glib::clone!(
                    #[weak]
                    button,
                    move || {
                        if clicks.get() == click {
                            show_copy(&button, kind);
                        }
                    }
                ),
            );
        });
        block
    }

    /// The block, to put on a page.
    pub fn widget(&self) -> &gtk::Box {
        &self.root
    }

    /// Shows `text` instead, and copies it.
    pub fn set_text(&self, text: &str) {
        text.clone_into(&mut self.text.borrow_mut());
        let shown = match self.kind {
            Kind::Command => broken(text),
            Kind::Line => text.to_owned(),
        };
        self.label.set_text(&shown);
    }

    /// The text the button copies.
    pub fn text(&self) -> String {
        self.text.borrow().clone()
    }

    /// The copy button, for tests.
    pub fn button(&self) -> &gtk::Button {
        &self.button
    }
}

/// Puts `button` of a block of `kind` back to _Copy_.
fn show_copy(button: &gtk::Button, kind: Kind) {
    button.set_icon_name("edit-copy-symbolic");
    button.set_tooltip_text(Some(kind.copy()));
    button.update_property(&[gtk::accessible::Property::Label(kind.copy())]);
}

/// `command` with each part after ` && `, ` || ` and ` | ` on a line of its own, as a shell reads
/// it back (each line but the last ends in ` \`). Inside quotes nothing is broken.
pub fn broken(command: &str) -> String {
    let mut shown = String::with_capacity(command.len() + 16);
    let mut quote: Option<char> = None;
    let mut rest = command;
    while let Some(c) = rest.chars().next() {
        match quote {
            Some(open) if c == open => quote = None,
            Some(_) => {}
            None if c == '\'' || c == '"' => quote = Some(c),
            None => {
                if let Some(operator) = [" && ", " || ", " | "]
                    .into_iter()
                    .find(|operator| rest.starts_with(operator))
                {
                    shown.push_str(" \\\n  ");
                    shown.push_str(operator.trim_start());
                    rest = &rest[operator.len()..];
                    continue;
                }
            }
        }
        shown.push(c);
        rest = &rest[c.len_utf8()..];
    }
    shown
}

/// The command that installs `packages` here, or a plain list of them.
pub fn install_command(packages: &[&str]) -> String {
    sway_things_core::packages::Manager::detect().map_or_else(
        || packages.join(" "),
        |manager| manager.install_command(packages),
    )
}

#[cfg(test)]
mod tests {
    use super::broken;

    #[test]
    fn long_commands_break_between_their_parts_only() {
        assert_eq!(
            broken("sudo usermod -aG i2c $USER"),
            "sudo usermod -aG i2c $USER"
        );
        assert_eq!(
            broken("printf '%s\\n' 'a | b' | sudo tee /f > /dev/null && sudo systemd-tmpfiles"),
            "printf '%s\\n' 'a | b' \\\n  | sudo tee /f > /dev/null \\\n  && sudo systemd-tmpfiles"
        );
        assert_eq!(broken("a || b"), "a \\\n  || b");
        assert_eq!(broken("echo \"x && y\""), "echo \"x && y\"");
    }
}
