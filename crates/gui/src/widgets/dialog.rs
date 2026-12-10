// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The construction kit of the app's dialogs. A question or a form has a centered title, its
//! content and a row of buttons, with the same margins and one of four widths; a window to read
//! or browse has a header bar; a confirmation is a `gtk::AlertDialog`. The dialogs hold
//! different content, so they share these parts instead of one widget.

use gtk::prelude::*;

/// The width of a dialog.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Width {
    /// A short question or a field or two: 360 px.
    Small,
    /// A form: 460 px.
    Medium,
    /// A form with many parts: 560 px.
    Large,
    /// A dialog with a preview beside its form: 760 px.
    ExtraLarge,
}

impl Width {
    /// The width in pixels.
    pub fn pixels(self) -> i32 {
        match self {
            Self::Small => 360,
            Self::Medium => 460,
            Self::Large => 560,
            Self::ExtraLarge => 760,
        }
    }
}

/// The column of a dialog's content, with the margins every dialog has.
pub fn content() -> gtk::Box {
    let content = gtk::Box::new(gtk::Orientation::Vertical, 12);
    content.set_margin_top(24);
    content.set_margin_bottom(16);
    content.set_margin_start(20);
    content.set_margin_end(20);
    content
}

/// A paragraph of a dialog's text: wrapped, aligned to the start, its lines no longer than 60
/// characters.
pub fn text(text: impl Into<crate::i18n::Rich>) -> gtk::Label {
    let label = crate::widgets::text::wrapped(text);
    label.set_max_width_chars(60);
    label
}

/// The centered title of a dialog, wrapping where it is long.
pub fn heading(title: &str) -> gtk::Label {
    let heading = gtk::Label::new(Some(title));
    crate::widgets::text::wrap_centered(&heading);
    heading.set_natural_wrap_mode(gtk::NaturalWrapMode::Word);
    heading.set_max_width_chars(40);
    heading.add_css_class("title-2");
    heading.set_accessible_role(gtk::AccessibleRole::Heading);
    heading
}
