// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The Apps Look & Feel page's own parts, which [`PageView`](super::PageView) adds to the rows
//! built from the registry:
//!
//! - the GTK theme as a drop-down of the installed themes;
//! - the icon theme as a drop-down of the installed icon themes, each with a few of its icons;
//! - a note at the top of the page when GSettings has no `org.gnome.desktop.interface`, since
//!   nothing on the page can reach apps then, and one when no Settings portal reports the style,
//!   which is how GTK 4, libadwaita and the browsers learn it.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use gtk::prelude::*;
use gtk::{gio, glib};
use sway_things_core::gsettings::{Gio, INTERFACE};
use sway_things_core::registry::Setting;

use super::SettingRow;
use crate::i18n::{msg, tr};
use crate::theme;
use crate::widgets::message;

/// The key of the icon theme.
const ICON_THEME: &str = sway_things_core::registry::look::ICON_THEME;

/// The icons an icon theme is shown with: a folder, a document, settings and the trash, which
/// every complete theme has.
const SAMPLE_ICONS: [&str; 4] = [
    "folder",
    "text-x-generic",
    "preferences-system",
    "user-trash",
];

/// The size the sample icons are drawn at.
const SAMPLE_SIZE: i32 = 20;

/// The choices of a setting the page offers as a drop-down, each a value and its label: the
/// installed GTK themes and icon themes. `None` for other settings.
pub fn choices(setting: &Setting) -> Option<Vec<(String, String)>> {
    super::values::theme_choices(setting)
}

/// Draws the items of the icon theme drop-down with a few icons of each theme.
pub fn follow(row: &SettingRow) {
    if row.setting().map(Setting::key) == Some(ICON_THEME) {
        draw_samples(row);
    }
}

/// The note above the page's rows: that GSettings lacks the schema or keeps nothing, or else
/// that no Settings portal reports the style (hidden unless so).
pub fn note() -> gtk::Widget {
    note_with(tr(msg!(
        "Apps can't learn the style, because no desktop portal tells them. Install \
         xdg-desktop-portal-gtk, then log in again."
    )))
}

/// The note above the rows of a page of GSettings keys: that GSettings lacks the schema or keeps
/// nothing, or else `portal`, the page's text for when no Settings portal runs (hidden unless
/// so).
pub fn note_with(portal: &str) -> gtk::Widget {
    let has_schema = gio::SettingsSchemaSource::default()
        .and_then(|source| source.lookup(INTERFACE, true))
        .is_some();
    if !has_schema {
        note_label(tr(msg!(
            "Apps can't read these settings, because GSettings has no org.gnome.desktop.interface. \
             Install the package gsettings-desktop-schemas, then open Sway Things again."
        )))
        .upcast()
    } else if !Gio::keeps_values() {
        note_label(tr(msg!(
            "Apps can't read these settings, because dconf isn't installed to keep them. Install \
             dconf, then log in again."
        )))
        .upcast()
    } else {
        portal_note(portal)
    }
}

/// A note above the page's rows: a warning, since something keeps the page from reaching apps.
fn note_label(text: &str) -> gtk::Box {
    let note = message::framed(
        message::Kind::Warning,
        &crate::widgets::text::wrapped(text),
        &[],
    );
    note.set_margin_bottom(12);
    note
}

/// A note with `text`, shown once it is known that no Settings portal reports the style, so
/// none runs that passes GSettings on. Hidden until then, and for good if one does.
fn portal_note(text: &str) -> gtk::Widget {
    let note = note_label(text);
    note.set_visible(false);
    glib::spawn_future_local(glib::clone!(
        #[weak]
        note,
        async move {
            note.set_visible(!theme::portal_has_color_scheme().await);
        }
    ));
    note.upcast()
}

fn draw_samples(row: &SettingRow) {
    let Some(dropdown) = row.dropdown() else {
        return;
    };
    // An icon theme object per title, made when its item is first drawn.
    let themes: Rc<RefCell<BTreeMap<String, gtk::IconTheme>>> = Rc::default();
    let factory = gtk::SignalListItemFactory::new();
    factory.connect_setup(|_, item| {
        let Some(item) = item.downcast_ref::<gtk::ListItem>() else {
            return;
        };
        let content = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        let label = gtk::Label::new(None);
        label.set_xalign(0.0);
        label.set_hexpand(true);
        content.append(&label);
        let icons = gtk::Box::new(gtk::Orientation::Horizontal, 4);
        for _ in SAMPLE_ICONS {
            let image = gtk::Image::new();
            image.set_pixel_size(SAMPLE_SIZE);
            image.set_accessible_role(gtk::AccessibleRole::Presentation);
            icons.append(&image);
        }
        content.append(&icons);
        item.set_child(Some(&content));
    });
    factory.connect_bind(move |_, item| {
        let Some(item) = item.downcast_ref::<gtk::ListItem>() else {
            return;
        };
        let Some(title) = item
            .item()
            .and_downcast::<gtk::StringObject>()
            .map(|object| object.string().to_string())
        else {
            return;
        };
        let Some(content) = item.child() else {
            return;
        };
        if let Some(label) = content.first_child().and_downcast::<gtk::Label>() {
            label.set_text(&title);
        }
        let icons = content.last_child();
        let name = crate::themes::icon()
            .iter()
            .find(|theme| theme.title == title)
            .map(|theme| theme.name.clone());
        // A theme that isn't installed shows no icons rather than another theme's.
        if let Some(icons) = &icons {
            icons.set_visible(name.is_some());
        }
        let Some(name) = name else {
            return;
        };
        let theme = themes
            .borrow_mut()
            .entry(name.clone())
            .or_insert_with(|| {
                let theme = gtk::IconTheme::new();
                theme.set_theme_name(Some(&name));
                theme
            })
            .clone();
        let mut child = icons.and_then(|icons| icons.first_child());
        for icon in SAMPLE_ICONS {
            let Some(image) = child.and_downcast_ref::<gtk::Image>().cloned() else {
                break;
            };
            let paintable = theme.lookup_icon(
                icon,
                &[],
                SAMPLE_SIZE,
                image.scale_factor(),
                gtk::TextDirection::None,
                gtk::IconLookupFlags::empty(),
            );
            image.set_paintable(Some(&paintable));
            child = image.next_sibling();
        }
    });
    // The button keeps showing the title alone; the list shows the icons.
    dropdown.set_list_factory(Some(&factory));
}
