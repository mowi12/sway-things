// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The construction kit of the app's dialogs. A question or a form has a centered title, its
//! content and a row of buttons, with the same margins and one of four widths; a window to read
//! or browse has a header bar; a confirmation is a question of the UI library ([`confirm`]). The dialogs hold
//! different content, so they share these parts instead of one widget.

use std::cell::RefCell;
use std::rc::Rc;

use gtk::glib;
use gtk::prelude::*;
use sway_things_ui::ask::{Question, Weight, ask};

use crate::i18n::{msg, tr};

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

/// The window `widget` is in.
pub fn window_of(widget: &impl IsA<gtk::Widget>) -> Option<gtk::Window> {
    widget.root().and_downcast()
}

/// What a dialog calls once with its answer.
type Done<T> = Rc<RefCell<Option<Box<dyn FnOnce(Option<T>)>>>>;

/// An open dialog that answers with a `T`, or with nothing when it is closed any other way than
/// its accept button.
pub struct Dialog<T> {
    window: gtk::Window,
    done: Done<T>,
}

impl<T> Clone for Dialog<T> {
    fn clone(&self) -> Self {
        Self {
            window: self.window.clone(),
            done: Rc::clone(&self.done),
        }
    }
}

impl<T: 'static> Dialog<T> {
    /// A dialog window titled `title` over `parent`, which calls `done` once.
    pub fn new(
        parent: Option<&gtk::Window>,
        title: &str,
        done: impl FnOnce(Option<T>) + 'static,
    ) -> (Self, gtk::Box) {
        let window = gtk::Window::builder()
            .modal(true)
            .resizable(false)
            .destroy_with_parent(true)
            .default_width(Width::Small.pixels())
            .title(title)
            .build();
        window.set_transient_for(parent);
        window.add_css_class("st-dialog");
        let content = content();
        content.append(&heading(title));
        window.set_child(Some(&content));
        let dialog = Self {
            window,
            done: Rc::new(RefCell::new(Some(Box::new(done)))),
        };
        let_go_once_closed(&dialog.window, || {});
        let closing = Rc::clone(&dialog.done);
        dialog.window.connect_close_request(move |_| {
            if let Some(done) = closing.borrow_mut().take() {
                done(None);
            }
            glib::Propagation::Proceed
        });
        // The window holds this: only the weak half of the dialog, or it would never go.
        let done = Rc::clone(&dialog.done);
        on_escape(&dialog.window, move |window| {
            if let Some(done) = done.borrow_mut().take() {
                done(None);
            }
            window.destroy();
        });
        (dialog, content)
    }

    /// The button `cancel` and, if `accept` is given, the button that accepts, at the end of `content`.
    /// Returns the accept button.
    pub fn buttons(
        &self,
        content: &gtk::Box,
        cancel: &str,
        accept: Option<&str>,
    ) -> Option<gtk::Button> {
        let buttons = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        buttons.set_homogeneous(true);
        buttons.set_margin_top(8);
        let cancel = gtk::Button::with_label(cancel);
        let dialog = self.clone();
        cancel.connect_clicked(move |_| dialog.finish(None));
        buttons.append(&cancel);
        let accept = accept.map(|label| {
            let button = gtk::Button::with_label(label);
            button.add_css_class("suggested-action");
            buttons.append(&button);
            self.window.set_default_widget(Some(&button));
            button
        });
        content.append(&buttons);
        if accept.is_none() {
            cancel.grab_focus();
        }
        accept
    }

    /// Closes the dialog without an answer, as when the service stops waiting.
    pub fn close(&self) {
        self.finish(None);
    }

    /// The dialog, whatever it answers with.
    pub fn opened(&self) -> Opened {
        let dialog = self.clone();
        Opened {
            window: self.window.clone(),
            close: Rc::new(move || dialog.close()),
        }
    }

    /// The dialog's window.
    pub fn window(&self) -> &gtk::Window {
        &self.window
    }

    /// Says `text`, what went wrong, in a window over `parent` if the user closed the dialog
    /// meanwhile, where it can't show it any more.
    pub fn tell_if_closed(&self, parent: Option<&gtk::Window>, text: &str) {
        if !self.window.is_visible() {
            tell(parent, &self.window.title().unwrap_or_default(), text);
        }
    }

    /// Answers once and closes.
    pub fn finish(&self, answer: Option<T>) {
        if let Some(done) = self.done.borrow_mut().take() {
            done(answer);
        }
        self.window.destroy();
    }
}

/// An open dialog, whatever it answers with: to close it, or find its window.
#[derive(Clone)]
pub struct Opened {
    window: gtk::Window,
    close: Rc<dyn Fn()>,
}

impl Opened {
    /// Closes the dialog without an answer.
    pub fn close(&self) {
        (self.close)();
    }

    /// The dialog's window.
    pub fn window(&self) -> &gtk::Window {
        &self.window
    }
}

/// Has `window` let go of its content once it is closed, after `last`. The buttons of a dialog
/// hold the dialog and its window holds the buttons, so without this neither would ever be freed,
/// nor what was typed in it.
pub fn let_go_once_closed(window: &gtk::Window, last: impl Fn() + 'static) {
    let last = Rc::new(last);
    window.connect_unrealize(move |window| {
        let (last, weak) = (Rc::clone(&last), window.downgrade());
        // Not while GTK still takes the window apart, or a handler of its content runs.
        glib::idle_add_local_once(move || {
            last();
            if let Some(window) = weak.upgrade() {
                // It keeps what had the focus last, also without its content.
                GtkWindowExt::set_focus(&window, gtk::Widget::NONE);
                window.set_child(gtk::Widget::NONE);
            }
        });
    });
}

/// Gives `dialog` to the handlers of its `window` itself until that is closed, which then lets go
/// of its content too: a handler that kept the dialog would keep the window for good.
pub fn until_closed<T: Clone + 'static>(
    window: &gtk::Window,
    dialog: T,
) -> impl Fn() -> Option<T> + Clone + 'static {
    let held = Rc::new(RefCell::new(Some(dialog)));
    let holder = Rc::clone(&held);
    let_go_once_closed(window, move || drop(holder.take()));
    move || held.borrow().clone()
}

/// Calls `escaped` with `window` when the user presses Escape in it.
pub fn on_escape(window: &gtk::Window, escaped: impl Fn(&gtk::Window) + 'static) {
    let controller = gtk::ShortcutController::new();
    let weak = window.downgrade();
    controller.add_shortcut(gtk::Shortcut::new(
        gtk::ShortcutTrigger::parse_string("Escape"),
        Some(gtk::CallbackAction::new(move |_, _| {
            if let Some(window) = weak.upgrade() {
                escaped(&window);
            }
            glib::Propagation::Stop
        })),
    ));
    window.add_controller(controller);
}

/// Asks `title` with `text` below it over `window`, and calls `yes` if the user picks `action`.
/// Both are plain text: names of devices and files can be in them.
pub fn confirm(
    window: Option<&gtk::Window>,
    (title, text): (&str, &str),
    action: &str,
    weight: Weight,
    yes: impl FnOnce() + 'static,
) {
    ask(window, question(title, text, action, weight), |is_yes| {
        if is_yes {
            yes();
        }
    });
}

/// The same for a task that goes on with the answer.
pub async fn is_confirmed(
    window: Option<&gtk::Window>,
    (title, text): (&str, &str),
    action: &str,
    weight: Weight,
) -> bool {
    let (sender, receiver) = async_channel::bounded(1);
    ask(
        window,
        question(title, text, action, weight),
        move |is_yes| {
            // The one who asked may be gone.
            sender.try_send(is_yes).ok();
        },
    );
    receiver.recv().await.unwrap_or(false)
}

fn question<'a>(title: &'a str, text: &'a str, action: &'a str, weight: Weight) -> Question<'a> {
    Question {
        title,
        text,
        cancel: tr(msg!("Cancel")),
        action,
        weight,
    }
}

/// Says `title` and `text` in a window over `window`: what a page has no place for.
pub fn tell(window: Option<&gtk::Window>, title: &str, text: &str) {
    sway_things_ui::ask::tell(window, title, text, tr(msg!("Close")));
}
