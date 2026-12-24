// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! A question in a window of its own, before something that can't be taken back.

use std::cell::Cell;
use std::rc::Rc;

use gtk::prelude::*;
use gtk::{gdk, glib, pango};

use crate::{appear, style};

/// What is asked, translated by the caller.
#[derive(Debug, Clone, Copy)]
pub struct Question<'a> {
    /// The question itself, such as _Forget “Office”?_.
    pub title: &'a str,
    /// What happens then. It can be empty.
    pub text: &'a str,
    /// The button that changes nothing.
    pub cancel: &'a str,
    /// The button that does it, named after what it does.
    pub action: &'a str,
    /// Whether it removes something: its button is red then, and Enter cancels.
    pub removes: bool,
}

/// Asks `question` over `parent` and calls `answered` once, with whether to do it. Closing the
/// window or pressing Escape means no.
pub fn ask(
    parent: Option<&gtk::Window>,
    question: Question,
    answered: impl FnOnce(bool) + 'static,
) -> gtk::Window {
    let form = gtk::Box::new(gtk::Orientation::Vertical, 0);
    form.add_css_class(style::ROOT);
    form.add_css_class("st-dialog");
    appear(&form);
    for (text, class) in [
        (question.title, "st-dialog-title"),
        (question.text, "st-dim"),
    ] {
        if text.is_empty() {
            continue;
        }
        let label = gtk::Label::builder()
            .label(text)
            .wrap(true)
            .wrap_mode(pango::WrapMode::WordChar)
            .justify(gtk::Justification::Center)
            .build();
        label.add_css_class(class);
        form.append(&label);
    }
    let [cancel, action] = [question.cancel, question.action].map(gtk::Button::with_label);
    action.add_css_class(if question.removes {
        "destructive-action"
    } else {
        "suggested-action"
    });
    let buttons = gtk::Box::builder().homogeneous(true).build();
    buttons.add_css_class("st-dialog-buttons");
    buttons.append(&cancel);
    buttons.append(&action);
    form.append(&buttons);
    let window = gtk::Window::builder()
        .title(question.title)
        .modal(true)
        .resizable(false)
        .default_width(360)
        .child(&form)
        .build();
    window.set_transient_for(parent);
    let is_yes = Rc::new(Cell::new(false));
    cancel.connect_clicked(glib::clone!(
        #[weak]
        window,
        move |_| window.close()
    ));
    action.connect_clicked(glib::clone!(
        #[weak]
        window,
        #[strong]
        is_yes,
        move |_| {
            is_yes.set(true);
            window.close();
        }
    ));
    let keys = gtk::EventControllerKey::new();
    keys.connect_key_pressed(glib::clone!(
        #[weak]
        window,
        #[upgrade_or]
        glib::Propagation::Proceed,
        move |_, key, _, _| {
            if key != gdk::Key::Escape {
                return glib::Propagation::Proceed;
            }
            window.close();
            glib::Propagation::Stop
        }
    ));
    window.add_controller(keys);
    let answered = Cell::new(Some(answered));
    window.connect_close_request(move |_| {
        if let Some(answered) = answered.take() {
            answered(is_yes.get());
        }
        glib::Propagation::Proceed
    });
    let first = if question.removes { &cancel } else { &action };
    window.set_default_widget(Some(first));
    window.present();
    first.grab_focus();
    window
}
