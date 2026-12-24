// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! A question in a window of its own, before something that can't be taken back, and a message that
//! has no place on a page.

use std::cell::Cell;
use std::rc::Rc;

use gtk::prelude::*;
use gtk::{gdk, glib, pango};

use crate::{appear, style};

/// How tall a text gets before it scrolls, in pixels.
const TALL: i32 = 360;

/// How much a question warns before its action.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Weight {
    /// Enter does it.
    Plain,
    /// Enter cancels, as it can't be taken back easily.
    Careful,
    /// It removes something: its button is red, and Enter cancels.
    Removes,
}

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
    /// How much it warns.
    pub weight: Weight,
}

/// Asks `question` over `parent` and calls `answered` once, with whether to do it. Closing the
/// window or pressing Escape means no.
pub fn ask(
    parent: Option<&gtk::Window>,
    question: Question,
    answered: impl FnOnce(bool) + 'static,
) -> gtk::Window {
    let class = match question.weight {
        Weight::Removes => "destructive-action",
        Weight::Plain | Weight::Careful => "suggested-action",
    };
    let buttons = [(question.cancel, ""), (question.action, class)];
    let first = usize::from(question.weight == Weight::Plain);
    open(
        parent,
        (question.title, question.text),
        &buttons,
        first,
        move |answer| answered(answer == Some(1)),
    )
}

/// Asks `title` over `parent` with a button for each of `answers`, of which Enter takes the one at
/// `first`, and one that changes nothing, `cancel`. Calls `answered` once, with the index of the
/// answer.
pub fn choose(
    parent: Option<&gtk::Window>,
    (title, text): (&str, &str),
    answers: &[&str],
    first: usize,
    cancel: &str,
    answered: impl FnOnce(Option<usize>) + 'static,
) -> gtk::Window {
    let mut buttons = vec![(cancel, "")];
    for (index, answer) in answers.iter().enumerate() {
        let class = if index == first {
            "suggested-action"
        } else {
            ""
        };
        buttons.push((answer, class));
    }
    open(parent, (title, text), &buttons, first + 1, move |answer| {
        answered(answer.and_then(|answer| answer.checked_sub(1)));
    })
}

/// Says `title` and `text` over `parent`, with a button `close` to close it: what a page has no
/// place for, as it is about something that is gone. Everything else is a
/// [`Message`](crate::Message) where it belongs.
pub fn tell(parent: Option<&gtk::Window>, title: &str, text: &str, close: &str) -> gtk::Window {
    open(
        parent,
        (title, text),
        &[(close, "suggested-action")],
        0,
        |_| {},
    )
}

/// A window with `title`, `text` and `buttons`, each with its class in CSS, of which the one at
/// `first` has the focus. Calls `answered` once, with the index of the button.
fn open(
    parent: Option<&gtk::Window>,
    (title, text): (&str, &str),
    buttons: &[(&str, &str)],
    first: usize,
    answered: impl FnOnce(Option<usize>) + 'static,
) -> gtk::Window {
    let form = gtk::Box::new(gtk::Orientation::Vertical, 0);
    form.add_css_class(style::ROOT);
    form.add_css_class("st-dialog");
    appear(&form);
    let heading = line(title, "st-dialog-title");
    heading.set_accessible_role(gtk::AccessibleRole::Heading);
    form.append(&heading);
    let about = (!text.is_empty()).then(|| line(text, "st-dim"));
    if let Some(about) = &about {
        let scrolled = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .propagate_natural_height(true)
            .max_content_height(TALL)
            .child(about)
            .build();
        form.append(&scrolled);
    }
    let window = gtk::Window::builder()
        .title(title)
        .modal(true)
        .resizable(false)
        .destroy_with_parent(true)
        .default_width(if buttons.len() > 2 { 460 } else { 360 })
        .child(&form)
        .accessible_role(gtk::AccessibleRole::AlertDialog)
        .build();
    if let Some(about) = &about {
        window.update_relation(&[gtk::accessible::Relation::DescribedBy(
            &[about.upcast_ref()],
        )]);
    }
    window.set_transient_for(parent);
    let answer: Rc<Cell<Option<usize>>> = Rc::default();
    let row = gtk::Box::builder().homogeneous(true).build();
    row.add_css_class("st-dialog-buttons");
    let mut focused = None;
    for (index, (name, class)) in buttons.iter().enumerate() {
        let button = gtk::Button::with_label(name);
        if !class.is_empty() {
            button.add_css_class(class);
        }
        button.connect_clicked(glib::clone!(
            #[weak]
            window,
            #[strong]
            answer,
            move |_| {
                answer.set(Some(index));
                window.close();
            }
        ));
        row.append(&button);
        if index == first {
            focused = Some(button);
        }
    }
    form.append(&row);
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
            answered(answer.get());
        }
        glib::Propagation::Proceed
    });
    window.set_default_widget(focused.as_ref());
    window.present();
    if let Some(button) = focused {
        button.grab_focus();
    }
    window
}

/// A text of the window: in the middle, or from the start if it has several lines.
fn line(text: &str, class: &str) -> gtk::Label {
    let has_lines = text.contains('\n');
    let label = gtk::Label::builder()
        .label(text)
        .wrap(true)
        .wrap_mode(pango::WrapMode::WordChar)
        .justify(if has_lines {
            gtk::Justification::Left
        } else {
            gtk::Justification::Center
        })
        .xalign(if has_lines { 0.0 } else { 0.5 })
        .build();
    label.add_css_class(class);
    label
}
