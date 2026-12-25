// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The building blocks of a section as every page draws it: a heading, a bordered list of rows,
//! a row with its title and subtitle on the left and its controls on the right, and the hint in
//! place of an empty list. The pages built from the registry and the live pages (Bluetooth,
//! Network, Sound) use the same ones, so they look alike.

use gtk::prelude::*;
use sway_things_ui::Code;

use crate::i18n::Rich;
use crate::style;

/// A section heading as on the pages built from the registry; `first` has no space above it.
pub fn heading(title: &str, first: bool) -> gtk::Label {
    let label = heading_label(title);
    style_heading(&label, first);
    label
}

/// The heading above a list or a group of rows, without the space around it.
pub fn heading_label(title: &str) -> gtk::Label {
    let label = gtk::Label::new(Some(title));
    label.set_xalign(0.0);
    label.set_accessible_role(gtk::AccessibleRole::Heading);
    label.add_css_class("st-heading");
    label
}

/// Styles `label` as a section heading; `first` has no space above it.
pub fn style_heading(label: &gtk::Label, first: bool) {
    label.set_xalign(0.0);
    label.set_margin_start(6);
    label.set_margin_bottom(8);
    label.set_margin_top(if first { 0 } else { 24 });
    label.set_accessible_role(gtk::AccessibleRole::Heading);
    label.add_css_class("st-heading");
}

/// A bordered list for the rows of a section named `title`.
pub fn section_list(title: &str) -> gtk::ListBox {
    let list = gtk::ListBox::new();
    section(&list, title);
    list
}

/// Makes `list` a bordered list of a section named `title`.
pub fn section(list: &gtk::ListBox, title: &str) {
    list.set_selection_mode(gtk::SelectionMode::None);
    list.add_css_class("st-section");
    list.update_property(&[gtk::accessible::Property::Label(title)]);
}

/// Makes `list`, a section list, compact: smaller rows, for a picker in a dialog.
pub fn compact(list: &gtk::ListBox) {
    list.add_css_class("st-compact");
}

/// Styles `label` as the hint shown in place of an empty list, hidden until it has a text.
pub fn hint(label: &gtk::Label) {
    crate::widgets::text::wrap(label);
    label.add_css_class(style::DIM);
    label.add_css_class("st-section-hint");
    label.set_visible(false);
}

/// Shows `text` in `label`, or hides it.
pub fn set_hint(label: &gtk::Label, text: Option<&str>) {
    set_rich_hint(label, text.map(Rich::plain).as_ref());
}

/// [`set_hint`] with the verbatim parts of `text`, such as paths, in monospace.
pub fn set_rich_hint(label: &gtk::Label, text: Option<&Rich>) {
    super::verbatim::set(label, text.unwrap_or(&Rich::default()));
    label.set_visible(text.is_some());
}

/// `child` as a row of a section list, which is there only while `child` is visible. The row itself
/// takes no focus; its controls do.
pub fn list_row(child: &impl IsA<gtk::Widget>) -> gtk::ListBoxRow {
    let item = gtk::ListBoxRow::new();
    item.set_child(Some(child));
    child
        .bind_property("visible", &item, "visible")
        .sync_create()
        .build();
    plain_row(&item);
    item
}

/// Makes `row` a row that takes no focus and can't be activated; its controls can.
pub fn plain_row(row: &gtk::ListBoxRow) {
    row.set_activatable(false);
    row.set_focusable(false);
}

/// The sign at the end of a line that opens a dialog or another page.
pub fn chevron() -> gtk::Image {
    let next = gtk::Image::from_icon_name("go-next-symbolic");
    next.set_accessible_role(gtk::AccessibleRole::Presentation);
    next.add_css_class(style::DIM);
    next.set_valign(gtk::Align::Center);
    next
}

/// A row with `title` above `subtitle` on the left and `controls` on the right.
pub fn row(title: &gtk::Label, subtitle: &gtk::Label, controls: &[&gtk::Widget]) -> gtk::Box {
    for label in [title, subtitle] {
        label.set_xalign(0.0);
        label.set_ellipsize(gtk::pango::EllipsizeMode::End);
    }
    // A title alone stands in the middle of its row.
    subtitle
        .bind_property("label", subtitle, "visible")
        .transform_to(|_, text: String| Some(!text.is_empty()))
        .sync_create()
        .build();
    let text = gtk::Box::new(gtk::Orientation::Vertical, 2);
    text.set_hexpand(true);
    text.set_valign(gtk::Align::Center);
    text.append(title);
    text.append(subtitle);
    let line = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    line.append(&text);
    for control in controls {
        line.append(*control);
    }
    line
}

/// The class that draws the tile behind a small sign.
pub const ICON_TILE: &str = "st-icon-tile";
/// The size of the tile in front of an item row, in pixels.
const TILE_SIZE: i32 = 32;

/// `icon` on the rounded tile an item row starts with, as large as an app's icon. The tile shows
/// only while `icon` does. The icon is decoration: the row's text says what it stands for.
pub fn icon_tile(icon: &gtk::Image) -> gtk::Box {
    icon.set_pixel_size(16);
    icon.set_accessible_role(gtk::AccessibleRole::Presentation);
    tile_with(icon)
}

/// The tile of [`icon_tile`] with any small picture, such as a [`Glyph`](sway_things_ui::Glyph).
pub fn tile_with(icon: &impl IsA<gtk::Widget>) -> gtk::Box {
    icon.set_hexpand(true);
    icon.set_halign(gtk::Align::Center);
    icon.set_valign(gtk::Align::Center);
    let tile = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    tile.add_css_class(ICON_TILE);
    tile.set_size_request(TILE_SIZE, TILE_SIZE);
    // The icon's expansion centers it; the tile itself stays its size.
    tile.set_hexpand(false);
    tile.set_valign(gtk::Align::Center);
    tile.append(icon);
    icon.bind_property("visible", &tile, "visible")
        .sync_create()
        .build();
    tile
}

/// How a card is drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Card {
    /// A card on a page: 16 px inside.
    Regular,
    /// A small card in a grid or a lane: 10 px inside, tinted, as it holds things that are
    /// dragged or arranged.
    Compact,
}

/// Makes `widget` a card: framed with the theme's border and 10 px corners, its title (if any)
/// in GTK's heading style.
pub fn card(widget: &impl IsA<gtk::Widget>, look: Card) {
    widget.add_css_class("st-card");
    if look == Card::Compact {
        widget.add_css_class("st-compact");
    }
}

/// Puts `rows` into `list` in this order, moving only what is out of place, so a row with the
/// focus keeps it unless it moves.
pub fn arrange(list: &gtk::ListBox, rows: &[gtk::ListBoxRow]) {
    let mut current = Vec::new();
    let mut child = list.first_child();
    while let Some(widget) = child {
        child = widget.next_sibling();
        current.push(widget);
    }
    let wanted: Vec<gtk::Widget> = rows.iter().map(|row| row.clone().upcast()).collect();
    if current == wanted {
        return;
    }
    let focus = list.root().and_then(|root| root.focus()).filter(|focus| {
        rows.iter()
            .any(|row| focus.is_ancestor(row) || focus == row)
    });
    for row in rows {
        remove_row(row);
    }
    for row in rows {
        list.append(row);
    }
    if let Some(focus) = focus {
        focus.grab_focus();
    }
}

/// Takes `row` out of the list it is in.
pub fn remove_row(row: &gtk::ListBoxRow) {
    if let Some(list) = row.parent().and_downcast::<gtk::ListBox>() {
        list.remove(row);
    }
}

/// The texts of the labels below `widget`, and of the commands and files it shows, in order.
pub fn labels_in(widget: &gtk::Widget) -> Vec<String> {
    let mut texts = Vec::new();
    let mut child = widget.first_child();
    while let Some(current) = child {
        if let Some(code) = current.downcast_ref::<Code>() {
            texts.push(code.text());
        } else {
            if let Some(label) = current.downcast_ref::<gtk::Label>() {
                texts.push(label.text().to_string());
            }
            texts.extend(labels_in(&current));
        }
        child = current.next_sibling();
    }
    texts
}
