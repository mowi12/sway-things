// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! An inline message: an error, a warning or a hint in a row, a dialog or below a control. Every
//! page draws it the same way: the icon of its kind in the theme's color, aligned with the first
//! line of the text, and the text in the normal color, so it stays readable in every theme.

use gtk::glib;
use gtk::prelude::*;

/// What a message is about, which picks its icon and the icon's color.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// Worth knowing; nothing is wrong.
    Info,
    /// Something may not work as the user expects.
    Warning,
    /// Something failed.
    Error,
    /// Something worked or is as it should be.
    Success,
}

/// Every kind.
const KINDS: [Kind; 4] = [Kind::Info, Kind::Warning, Kind::Error, Kind::Success];

impl Kind {
    /// The name of the icon of the kind.
    fn icon_name(self) -> &'static str {
        match self {
            Self::Info => "dialog-information-symbolic",
            Self::Warning => "dialog-warning-symbolic",
            Self::Error => "dialog-error-symbolic",
            Self::Success => "object-select-symbolic",
        }
    }

    /// The style class of the kind.
    fn class(self) -> &'static str {
        match self {
            Self::Info => "st-info",
            Self::Warning => "st-warning",
            Self::Error => "st-error",
            Self::Success => "st-success",
        }
    }
}

/// The size of the icon, in pixels.
const ICON_SIZE: i32 = 16;

/// A message of `kind` with `text`.
pub fn new(kind: Kind, text: &str) -> gtk::Box {
    let label = gtk::Label::new(Some(text));
    wrap(kind, &label)
}

/// `label` as the text of a message of `kind`. The message shows only while `label` does, so
/// code that sets the label's text and visibility keeps working.
pub fn wrap(kind: Kind, label: &gtk::Label) -> gtk::Box {
    label.set_xalign(0.0);
    label.set_wrap(true);
    label.set_wrap_mode(gtk::pango::WrapMode::WordChar);
    label.set_hexpand(true);
    label.set_valign(gtk::Align::Start);
    let icon = gtk::Image::from_icon_name(kind.icon_name());
    icon.set_pixel_size(ICON_SIZE);
    icon.set_valign(gtk::Align::Start);
    icon.set_accessible_role(gtk::AccessibleRole::Presentation);
    let line = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    line.add_css_class("st-message");
    line.add_css_class(kind.class());
    line.append(&icon);
    line.append(label);
    line.set_margin_top(label.margin_top());
    line.set_margin_bottom(label.margin_bottom());
    label.set_margin_top(0);
    label.set_margin_bottom(0);
    label
        .bind_property("visible", &line, "visible")
        .sync_create()
        .build();
    label.connect_map(glib::clone!(
        #[weak]
        icon,
        move |label| align_to_first_line(&icon, label)
    ));
    line
}

/// Shows the message whose text is `label`, made by [`wrap`], as one of `kind`, or as plain
/// secondary text without an icon.
pub fn show_as(label: &gtk::Label, kind: Option<Kind>) {
    let Some(line) = label.parent().and_downcast::<gtk::Box>() else {
        return;
    };
    for other in KINDS {
        line.remove_css_class(other.class());
    }
    let icon = line.first_child().and_downcast::<gtk::Image>();
    if let Some(kind) = kind {
        line.add_css_class(kind.class());
        label.remove_css_class(crate::style::DIM);
    } else {
        label.add_css_class(crate::style::DIM);
    }
    if let Some(icon) = icon {
        icon.set_visible(kind.is_some());
        if let Some(kind) = kind {
            icon.set_icon_name(Some(kind.icon_name()));
        }
    }
}

/// A status icon of `kind` in the theme's color, centered on its line. It is decoration; a
/// caller whose icon says something no text says gives it a tooltip and an accessible label.
pub fn icon(kind: Kind) -> gtk::Image {
    let icon = gtk::Image::from_icon_name(kind.icon_name());
    icon.set_pixel_size(ICON_SIZE);
    icon.set_valign(gtk::Align::Center);
    icon.add_css_class("st-status");
    icon.add_css_class(kind.class());
    icon
}

/// Gives `icon`, made by [`icon`], the look of `kind`.
pub fn set_icon(icon: &gtk::Image, kind: Kind) {
    for other in KINDS {
        icon.remove_css_class(other.class());
    }
    icon.add_css_class("st-status");
    icon.add_css_class(kind.class());
    icon.set_icon_name(Some(kind.icon_name()));
}

/// Moves `icon` down so its middle is on the middle of the first line of `label`.
fn align_to_first_line(icon: &gtk::Image, label: &gtk::Label) {
    let metrics = label.pango_context().metrics(None, None);
    let units = metrics.height().max(metrics.ascent() + metrics.descent());
    let line = (units + gtk::pango::SCALE / 2) / gtk::pango::SCALE;
    icon.set_margin_top(((line - ICON_SIZE) / 2).max(0));
}
