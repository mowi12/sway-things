// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! A code view: a file or a program's output in monospace, framed, with the button that copies
//! it in the corner, as on a code snippet. The generated config, Waybar's files and the test of
//! a script share it.

use gtk::glib;
use gtk::prelude::*;

use crate::i18n::{Msg, msg, tr};

/// The tooltip of the button that copies the contents.
const COPY: Msg = msg!("Copy contents");

/// The icon of that button, and the one it shows for a moment once it copied.
const COPY_ICON: &str = "edit-copy-symbolic";
const COPIED_ICON: &str = "object-select-symbolic";

/// A read-only text view in monospace for `text`, named `name` for screen readers.
pub fn text_view(text: &str, name: &str) -> gtk::TextView {
    let buffer = gtk::TextBuffer::new(None);
    buffer.set_text(text);
    let view = gtk::TextView::with_buffer(&buffer);
    view.set_editable(false);
    view.set_monospace(true);
    view.set_wrap_mode(gtk::WrapMode::None);
    // Room for the copy button at the end of the first lines.
    view.set_right_margin(48);
    view.add_css_class("st-code-text");
    view.update_property(&[gtk::accessible::Property::Label(name)]);
    view
}

/// `content` in the frame of a code view with `copy` in its corner, if any. The frame shows only
/// while `content` does.
pub fn frame(content: &impl IsA<gtk::Widget>, copy: Option<&gtk::Button>) -> gtk::Overlay {
    let code = gtk::Overlay::new();
    code.add_css_class("st-code");
    code.set_overflow(gtk::Overflow::Hidden);
    code.set_child(Some(content));
    content
        .bind_property("visible", &code, "visible")
        .sync_create()
        .build();
    if let Some(copy) = copy {
        copy.set_halign(gtk::Align::End);
        copy.set_valign(gtk::Align::Start);
        copy.add_css_class("st-code-copy");
        code.add_overlay(copy);
    }
    code
}

/// The button of the corner of a code view: copies what `text` gives and shows a check mark for
/// a moment.
pub fn copy_button(text: impl Fn() -> String + 'static) -> gtk::Button {
    let button = bare_copy_button();
    button.connect_clicked(move |button| {
        button.clipboard().set_text(&text());
        show_copied(button);
    });
    button
}

/// A copy button for the corner of a code view that copies nothing yet; its caller connects it
/// and calls [`show_copied`].
pub fn bare_copy_button() -> gtk::Button {
    let button = gtk::Button::from_icon_name(COPY_ICON);
    button.set_tooltip_text(Some(tr(COPY)));
    button.update_property(&[gtk::accessible::Property::Label(tr(COPY))]);
    button
}

/// Shows on `button`, a copy button, for a moment that it copied.
pub fn show_copied(button: &gtk::Button) {
    button.set_icon_name(COPIED_ICON);
    button.set_tooltip_text(Some(tr(msg!("Copied"))));
    glib::timeout_add_seconds_local_once(
        2,
        glib::clone!(
            #[weak]
            button,
            move || {
                button.set_icon_name(COPY_ICON);
                button.set_tooltip_text(Some(tr(COPY)));
            }
        ),
    );
}
