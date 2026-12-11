// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Text whose verbatim parts, such as paths, commands and variable names, show in a monospace
//! font. The parts come from a [`Rich`] text and are set as Pango attributes on the label: the
//! text itself stays plain and is never parsed as markup, so a path or a device name in it shows
//! exactly as it is.

use gtk::pango;
use sway_things_core::i18n::Rich;

/// The attributes that show the verbatim parts of `rich` in monospace, without hyphens added
/// where a long path wraps.
pub fn attributes(rich: &Rich) -> pango::AttrList {
    let attributes = pango::AttrList::new();
    for range in rich.verbatim() {
        let (Ok(start), Ok(end)) = (u32::try_from(range.start), u32::try_from(range.end)) else {
            continue;
        };
        let mut family = pango::AttrString::new_family("monospace");
        family.set_start_index(start);
        family.set_end_index(end);
        attributes.insert(family);
        let mut hyphens = pango::AttrInt::new_insert_hyphens(false);
        hyphens.set_start_index(start);
        hyphens.set_end_index(end);
        attributes.insert(hyphens);
    }
    attributes
}

/// Shows `text` in `label`, its verbatim parts in monospace.
pub fn set(label: &gtk::Label, text: impl Into<Rich>) {
    let rich = text.into();
    label.set_text(rich.text());
    label.set_attributes(Some(&attributes(&rich)));
}

/// A label that shows `text`, its verbatim parts in monospace.
pub fn label(text: impl Into<Rich>) -> gtk::Label {
    let label = gtk::Label::new(None);
    set(&label, text);
    label
}
