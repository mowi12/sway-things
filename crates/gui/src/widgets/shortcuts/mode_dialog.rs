// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The dialog of _Add Mode…_ in the ⋮ menu of the Keyboard Shortcuts page: the name of a new
//! binding mode, the keys that enter it (taken in a field like the binding dialog's), _Leave with
//! Escape and Enter_, and what it starts with: nothing, or the resize keys of sway's sample
//! config. While the user has no mode called `resize`, it opens as that one: `resize`, the main
//! modifier and R, the resize keys. _Add_ stores the mode's bindings as items of
//! `shortcuts.bindings` ([`sway_things_core::bindings::modes`]); its other bindings are added
//! like any shortcut afterwards, with the dialog's _Mode_ drop-down.

use std::cell::RefCell;
use std::rc::Rc;

use gtk::gdk;
use gtk::glib;
use gtk::prelude::*;
use sway_things_core::bindings::modes::{self, ModeError, Start};
use sway_things_core::bindings::{DEFAULT_MODE, Listing, RowKind, ours};
use sway_things_core::sway_config::bindings::{Keymap, Line, Modifiers, is_mode_name};

use super::editor::{caption, first_level};
use super::{Captured, GdkKeymap, capture, parts};
use crate::i18n::{msg, tr, trf};
use crate::model::Model;
use crate::widgets::message;
use sway_things_ui::Message;
use sway_things_ui::{Check, Radio};

thread_local! {
    /// The dialog opened last, for [`ModeDialog::last_opened`].
    static LAST: RefCell<Option<ModeDialog>> = const { RefCell::new(None) };
}

/// The dialog's widgets and what it makes.
#[derive(Debug, Clone)]
pub struct ModeDialog {
    window: gtk::Window,
    name: gtk::Entry,
    capture: gtk::Button,
    capture_label: gtk::Label,
    status: Message,
    status_text: gtk::Label,
    leave: Check,
    nothing: Radio,
    resize: Radio,
    cancel: gtk::Button,
    add: gtk::Button,
    state: Rc<RefCell<Making>>,
}

/// What the dialog makes.
#[derive(Debug, Default)]
struct Making {
    /// The keys that enter the mode, as an item writes them; `None` until pressed.
    keys: Option<String>,
    /// Whether the field listens for keys.
    capturing: bool,
    model: Option<Model>,
    keymap: Rc<Option<GdkKeymap>>,
}

impl ModeDialog {
    /// Opens the dialog over the window of `from`.
    pub fn open(
        from: &impl IsA<gtk::Widget>,
        model: &Model,
        keymap: Rc<Option<GdkKeymap>>,
    ) -> Self {
        let dialog = Self::build(model, keymap);
        if let Some(parent) = from.as_ref().root().and_downcast::<gtk::Window>() {
            dialog.window.set_transient_for(Some(&parent));
        }
        let has_resize = dialog
            .listing()
            .is_some_and(|listing| listing.modes().iter().any(|mode| mode == modes::RESIZE));
        if has_resize {
            dialog.nothing.set_active(true);
        } else {
            dialog.name.set_text(modes::RESIZE);
            dialog.state.borrow_mut().keys = Some(modes::RESIZE_KEYS.to_owned());
            dialog.resize.set_active(true);
        }
        dialog.refresh();
        dialog.window.present();
        if has_resize {
            dialog.name.grab_focus();
        }
        LAST.with(|last| last.replace(Some(dialog.clone())));
        dialog
    }

    /// The dialog opened last, for the tests.
    pub fn last_opened() -> Option<Self> {
        LAST.with(|last| last.borrow().clone())
    }

    /// The window.
    pub fn window(&self) -> &gtk::Window {
        &self.window
    }

    /// The field of the mode's name.
    pub fn name_entry(&self) -> &gtk::Entry {
        &self.name
    }

    /// The choice to start with the resize keys.
    pub fn resize_choice(&self) -> &Radio {
        &self.resize
    }

    /// The choice to leave with Escape and Enter.
    pub fn leave_choice(&self) -> &Check {
        &self.leave
    }

    /// The button that adds the mode.
    pub fn add_button(&self) -> &gtk::Button {
        &self.add
    }

    /// The line below the keys, if it shows.
    pub fn status(&self) -> Option<String> {
        self.status
            .is_visible()
            .then(|| self.status_text.text().to_string())
    }

    /// Sets the keys that enter the mode as if pressed, for the tests.
    pub fn set_keys(&self, keys: &str) {
        self.state.borrow_mut().keys = Some(keys.to_owned());
        self.refresh();
    }

    fn build(model: &Model, keymap: Rc<Option<GdkKeymap>>) -> Self {
        let window = gtk::Window::builder()
            .modal(true)
            .default_width(crate::widgets::dialog::Width::Medium.pixels())
            .resizable(false)
            .destroy_with_parent(true)
            .title(tr(msg!("Add Mode")))
            .build();
        window.add_css_class("st-dialog");
        window.add_css_class("st-mode-dialog");
        let (status, status_text) = parts::status_line(message::Kind::Success);
        let nothing = Radio::new(tr(msg!("Nothing")), None);
        let resize = Radio::new(
            tr(msg!("Resize keys: H, J, K, L and the arrows")),
            Some(&nothing),
        );
        let dialog = Self {
            window,
            name: gtk::Entry::new(),
            capture: gtk::Button::new(),
            capture_label: gtk::Label::new(None),
            status,
            status_text,
            leave: Check::new(tr(msg!("Leave with Escape and Enter"))),
            nothing,
            resize,
            cancel: gtk::Button::with_label(tr(msg!("Cancel"))),
            add: gtk::Button::with_label(tr(msg!("Add"))),
            state: Rc::new(RefCell::new(Making {
                model: Some(model.clone()),
                keymap,
                ..Making::default()
            })),
        };
        dialog.leave.set_active(true);
        dialog.lay_out();
        dialog.connect();
        dialog
    }

    /// Puts the widgets in the window.
    fn lay_out(&self) {
        let heading = gtk::Label::new(Some(tr(msg!("Add Mode"))));
        heading.add_css_class("title-2");
        heading.set_accessible_role(gtk::AccessibleRole::Heading);
        self.name.set_placeholder_text(Some("launch"));
        self.name.set_activates_default(true);
        let name_caption = caption(msg!("Name"));
        name_caption.set_mnemonic_widget(Some(&self.name));
        self.capture.set_child(Some(&self.capture_label));
        self.capture.add_css_class("st-shortcut-capture");
        let start = gtk::Box::new(gtk::Orientation::Vertical, 2);
        start.append(&self.nothing);
        start.append(&self.resize);
        self.add.add_css_class("suggested-action");
        let buttons = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        buttons.set_halign(gtk::Align::End);
        buttons.add_css_class("st-shortcut-buttons");
        buttons.append(&self.cancel);
        buttons.append(&self.add);
        let content = gtk::Box::new(gtk::Orientation::Vertical, 8);
        content.set_margin_top(24);
        content.set_margin_bottom(16);
        content.set_margin_start(20);
        content.set_margin_end(20);
        content.append(&heading);
        content.append(&name_caption);
        content.append(&crate::widgets::fields::framed(&self.name));
        content.append(&caption(msg!("Enter with")));
        content.append(&self.capture);
        content.append(&self.status);
        content.append(&self.leave);
        content.append(&caption(msg!("Start with")));
        content.append(&start);
        content.append(&buttons);
        self.window.set_child(Some(&content));
        self.window.set_default_widget(Some(&self.add));
    }

    /// Follows the widgets.
    fn connect(&self) {
        let dialog = self.clone();
        self.name.connect_changed(move |_| dialog.refresh());
        let dialog = self.clone();
        self.leave.connect_toggled(move |_| dialog.refresh());
        for start in [&self.nothing, &self.resize] {
            let dialog = self.clone();
            start.connect_toggled(move |_| dialog.refresh());
        }
        let dialog = self.clone();
        self.capture.connect_clicked(move |_| dialog.listen(true));
        let dialog = self.clone();
        self.add.connect_clicked(move |_| dialog.store());
        let window = self.window.clone();
        self.cancel.connect_clicked(move |_| window.close());
        let keys = gtk::EventControllerKey::new();
        keys.set_propagation_phase(gtk::PropagationPhase::Capture);
        let dialog = self.clone();
        keys.connect_key_pressed(move |controller, keyval, keycode, state| {
            dialog.key_pressed(controller, keyval, keycode, state)
        });
        self.window.add_controller(keys);
        let dialog = self.clone();
        self.window.connect_close_request(move |_| {
            dialog.listen(false);
            glib::Propagation::Proceed
        });
        let dialog = self.clone();
        self.window.connect_is_active_notify(move |window| {
            if !window.is_active() {
                dialog.listen(false);
            }
        });
    }

    /// Starts or stops listening for keys. While it listens, sway passes every key to the
    /// window.
    fn listen(&self, on: bool) {
        let was = std::mem::replace(&mut self.state.borrow_mut().capturing, on);
        if let Some(toplevel) = self.window.surface().and_downcast::<gdk::Toplevel>() {
            if on && !was {
                toplevel.inhibit_system_shortcuts(None::<&gdk::Event>);
            } else if !on && was {
                toplevel.restore_system_shortcuts();
            }
        }
        self.refresh();
    }

    /// A key pressed on the window: taken while the field listens; Esc closes the dialog
    /// otherwise.
    fn key_pressed(
        &self,
        controller: &gtk::EventControllerKey,
        keyval: gdk::Key,
        keycode: u32,
        state: gdk::ModifierType,
    ) -> glib::Propagation {
        if !self.state.borrow().capturing {
            if keyval == gdk::Key::Escape && state.is_empty() {
                self.window.close();
                return glib::Propagation::Stop;
            }
            return glib::Propagation::Proceed;
        }
        let event = controller
            .current_event()
            .and_then(|event| event.downcast::<gdk::KeyEvent>().ok());
        let modifier = event.as_ref().map_or(
            !parts::modifier_key(keyval).is_empty(),
            gdk::KeyEvent::is_modifier,
        );
        let layout = event.as_ref().map_or(0, gdk::KeyEvent::layout);
        let level = event.as_ref().map_or(0, gdk::KeyEvent::level);
        let name = first_level(&WidgetExt::display(&self.window), keycode, layout)
            .or_else(|| keyval.to_lower().name().map(|name| name.to_string()))
            .unwrap_or_default();
        match capture(&name, state, level, self.main_modifier(), modifier) {
            Captured::Wait => return glib::Propagation::Stop,
            Captured::Cancel => {}
            Captured::Clear => self.state.borrow_mut().keys = None,
            Captured::Keys(keys) => self.state.borrow_mut().keys = Some(keys),
        }
        self.listen(false);
        glib::Propagation::Stop
    }

    fn main_modifier(&self) -> Modifiers {
        let model = self.state.borrow().model.clone();
        model.map_or(Modifiers::SUPER, |model| parts::main_modifier(&model))
    }

    /// The listing of the model, with the keymap.
    fn listing(&self) -> Option<Listing> {
        let making = self.state.borrow();
        let keymap = (*making.keymap)
            .as_ref()
            .map(|keymap| keymap as &dyn Keymap);
        making.model.as_ref()?.upcoming_bindings(keymap)
    }

    /// The binding of the default mode on the keys pressed, whose command `modes::add` sets.
    fn enter(&self) -> Option<Line> {
        let keys = self.state.borrow().keys.clone()?;
        ours::parse_item(&format!("bindsym {keys} nop")).ok()
    }

    /// The mode the dialog makes, as items, or why it can't make one.
    fn items(&self) -> Result<(Vec<String>, Vec<String>), String> {
        let model = self.state.borrow().model.clone().ok_or_else(String::new)?;
        let listing = self.listing().ok_or_else(String::new)?;
        let enter = self
            .enter()
            .ok_or_else(|| tr(msg!("Press the keys that enter the mode")).to_owned())?;
        let start = if self.resize.is_active() {
            Start::Resize
        } else {
            Start::Nothing
        };
        let items = model.binding_items();
        let keymap = self.state.borrow().keymap.clone();
        let keymap = (*keymap).as_ref().map(|keymap| keymap as &dyn Keymap);
        let new = modes::add(
            &listing,
            &items,
            &self.name.text(),
            &enter,
            self.leave.is_active(),
            start,
            keymap,
        )
        .map_err(|error| match error {
            ModeError::Name => tr(msg!(
                "Give the mode a name other than \u{201c}default\u{201d}, without quotes, \
                 backslashes or $"
            ))
            .to_owned(),
            ModeError::Exists => tr(msg!("There is a mode of this name already")).to_owned(),
            ModeError::Line(error) => error.text().translated(),
        })?;
        Ok((items, new))
    }

    /// What the keys that enter the mode clash with, in words, and whether they can't be taken.
    fn conflicts(&self, enter: &Line) -> (Vec<String>, bool) {
        let Some(listing) = self.listing() else {
            return (Vec::new(), false);
        };
        let keymap = self.state.borrow().keymap.clone();
        let keymap = (*keymap).as_ref().map(|keymap| keymap as &dyn Keymap);
        let identity = ours::resolve(enter, listing.modifier()).identity(keymap);
        let mut texts = Vec::new();
        let mut blocked = false;
        for other in listing.users_of(enter, keymap, None) {
            let same = other.line.identity(keymap) == identity;
            let fixed = !matches!(
                other.kind,
                RowKind::Hand | RowKind::Added { .. } | RowKind::Changed { .. }
            ) || (other.kind == RowKind::Hand && !other.editable());
            blocked |= same && fixed;
            texts.push(parts::conflict_text(other, same, fixed));
        }
        (texts, blocked)
    }

    /// Shows the keys, the line below them and whether the mode can be added.
    fn refresh(&self) {
        let (capturing, keys) = {
            let making = self.state.borrow();
            (making.capturing, making.keys.clone())
        };
        let labels = self.enter().map(|line| {
            let keymap = self.state.borrow().keymap.clone();
            let keymap = (*keymap).as_ref().map(|keymap| keymap as &dyn Keymap);
            line.labels(self.main_modifier(), keymap)
                .iter()
                .map(sway_things_core::i18n::Text::translated)
                .collect::<Vec<_>>()
                .join(" + ")
        });
        let shown = if capturing {
            tr(msg!("Press the keys…")).to_owned()
        } else {
            labels
                .clone()
                .unwrap_or_else(|| tr(msg!("Click to set the keys")).to_owned())
        };
        self.capture_label.set_text(&shown);
        self.capture
            .update_property(&[gtk::accessible::Property::Label(&trf(
                msg!("Keys that enter the mode: {keys}"),
                &[("keys", &labels.unwrap_or_default())],
            ))]);
        let name = self.name.text();
        let named = is_mode_name(name.trim()) && !name.trim().eq_ignore_ascii_case(DEFAULT_MODE);
        let made = self.items();
        let (status, blocked) = match (&made, self.enter()) {
            _ if capturing || keys.is_none() => (None, false),
            (Err(error), _) if named => (Some((message::Kind::Error, error.clone())), false),
            (_, Some(enter)) => {
                let (texts, blocked) = self.conflicts(&enter);
                let icon = if blocked {
                    message::Kind::Error
                } else {
                    message::Kind::Warning
                };
                (
                    (!texts.is_empty()).then(|| (icon, texts.join("\n"))),
                    blocked,
                )
            }
            _ => (None, false),
        };
        self.status.set_visible(status.is_some());
        if let Some((icon, text)) = status {
            message::show_as(&self.status_text, icon);
            self.status_text.set_text(&text);
        }
        let writable = self
            .state
            .borrow()
            .model
            .as_ref()
            .and_then(Model::status)
            .is_some_and(|status| status.is_active());
        self.add
            .set_sensitive(made.is_ok() && !blocked && writable && !capturing);
        let tip = match &made {
            Err(error) if !named || keys.is_some() => Some(error.clone()),
            _ => None,
        };
        self.add.set_tooltip_text(tip.as_deref());
    }

    /// Stores the mode's bindings and closes the dialog.
    fn store(&self) {
        let Ok((items, new)) = self.items() else {
            return;
        };
        let model = self.state.borrow().model.clone();
        if let Some(model) = model
            && new != items
        {
            super::store(&model, |_, _| new);
        }
        self.window.close();
    }
}
