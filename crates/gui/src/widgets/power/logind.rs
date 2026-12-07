// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The Lid and Power Button section of Power & Lock: what logind does when the lid closes (on
//! battery, plugged in, with another display on) and when the power button is pressed, read only,
//! and _Change…_, a dialog that builds the drop-in for the actions picked
//! ([`sway_things_core::power::logind`]) for the user to run in a terminal.
//!
//! These are the system's settings, root's: Sway Things never writes them. The section reads them
//! again when the dialog closes and whenever the page comes back on screen, as logind announces
//! no change of them. Hidden without logind.

use std::cell::RefCell;
use std::rc::Rc;

use gtk::glib;
use gtk::prelude::*;
use sway_things_core::power::Bus;
use sway_things_core::power::logind::{self, Action, Actions, Event, Logind};

use super::{note, subtitle};
use crate::i18n::{msg, tr, trf};
use crate::widgets::CopyBlock;
use crate::widgets::group_row::MEMBER;
use crate::widgets::list::{heading, list_row, row, section};
use crate::widgets::message;

/// What the section last read.
#[derive(Clone)]
struct Read {
    actions: Actions,
    /// The actions the computer can do, for the dialog.
    offered: Vec<Action>,
}

/// The Lid and Power Button section.
#[derive(Clone)]
pub struct LogindSection {
    inner: Rc<Inner>,
}

struct Inner {
    /// The heading and everything below it, hidden without logind.
    root: gtk::Box,
    /// The label of what logind does, per event.
    values: Vec<(Event, gtk::Label)>,
    /// The label of what logind does when the power button is held down.
    held: gtk::Label,
    /// The explanation below the list.
    explanation: gtk::Label,
    /// The warning while the Displays page turns the panel off with the lid and logind does
    /// something else than nothing then.
    docked: gtk::Label,
    /// Opens the dialog; only where systemd-logind takes a drop-in.
    change: gtk::Button,
    read: RefCell<Option<Read>>,
    bus: Bus,
    /// Whether locking happens on logind's lock, for the note in the dialog.
    locks: Box<dyn Fn() -> bool>,
    /// Whether the lid's switch of the Displays page is on.
    lid_on: Box<dyn Fn() -> bool>,
    /// The read that runs, ended when another starts or the section goes.
    task: RefCell<Option<glib::JoinHandle<()>>>,
}

impl Drop for Inner {
    fn drop(&mut self) {
        if let Some(task) = self.task.take() {
            task.abort();
        }
    }
}

impl LogindSection {
    /// The section, appended to `content` (as its `first`), with logind on `bus`, hidden until
    /// logind answers. `locks` says whether a session lock locks the screen: logind's `lock`
    /// asks for one; `lid_on` whether the Displays page turns the panel off with the lid.
    pub fn new(
        content: &gtk::Box,
        bus: &Bus,
        first: bool,
        locks: impl Fn() -> bool + 'static,
        lid_on: impl Fn() -> bool + 'static,
    ) -> Self {
        let title = tr(msg!("Lid and Power Button"));
        let root = gtk::Box::new(gtk::Orientation::Vertical, 0);
        root.set_visible(false);
        root.append(&heading(title, first));
        let list = gtk::ListBox::new();
        section(&list, title);

        let lid_title = gtk::Label::new(Some(tr(msg!("When the Lid Closes"))));
        lid_title.set_xalign(0.0);
        let lid_row = list_row(&lid_title);
        list.append(&lid_row);
        let mut values = Vec::new();
        for event in Event::ALL {
            let (title, member) = match event {
                Event::Lid => (tr(msg!("On battery")), true),
                Event::LidExternalPower => (tr(msg!("Plugged in")), true),
                Event::LidDocked => (tr(msg!("With another display on")), true),
                Event::PowerKey => (tr(msg!("When the Power Button Is Pressed")), false),
            };
            let (item, value) = value_row(title);
            if member {
                item.add_css_class(MEMBER);
            }
            list.append(&item);
            values.push((event, value));
        }
        // The long press is only shown: the drop-in leaves it as it is.
        let (held_row, held) = value_row(tr(msg!("Held down")));
        held_row.add_css_class(MEMBER);
        list.append(&held_row);
        root.append(&list);

        let docked = note(false);
        root.append(&message::wrap(message::Kind::Warning, &docked));
        message::show_as(&docked, Some(message::Kind::Warning));
        let explanation = note(false);
        explanation.set_visible(true);
        root.append(&explanation);
        let change = gtk::Button::with_label(tr(msg!("Change…")));
        change.set_halign(gtk::Align::End);
        change.set_margin_top(8);
        change.set_visible(false);
        root.append(&change);
        content.append(&root);

        let inner = Rc::new(Inner {
            root,
            values,
            held,
            explanation,
            docked,
            change,
            read: RefCell::default(),
            bus: bus.clone(),
            locks: Box::new(locks),
            lid_on: Box::new(lid_on),
            task: RefCell::default(),
        });
        let weak = Rc::downgrade(&inner);
        inner.change.connect_clicked(move |button| {
            let Some(inner) = weak.upgrade() else {
                return;
            };
            let Some(read) = inner.read.borrow().clone() else {
                return;
            };
            let parent = button.root().and_downcast::<gtk::Window>();
            let weak = weak.clone();
            open(parent.as_ref(), &read, (inner.locks)(), move || {
                if let Some(inner) = weak.upgrade() {
                    inner.refresh();
                }
            });
        });
        // logind announces no change of these: read them again when the page comes back.
        let weak = Rc::downgrade(&inner);
        inner.root.connect_map(move |_| {
            if let Some(inner) = weak.upgrade() {
                inner.refresh();
            }
        });
        inner.refresh();
        Self { inner }
    }

    /// What each event shows, for tests.
    pub fn values(&self) -> Vec<(Event, String)> {
        self.inner
            .values
            .iter()
            .map(|(event, label)| (*event, label.text().to_string()))
            .collect()
    }

    /// What holding the power button down shows, for tests.
    pub fn held(&self) -> String {
        self.inner.held.text().to_string()
    }

    /// Whether the section shows, for tests.
    pub fn is_shown(&self) -> bool {
        self.inner.root.is_visible()
    }

    /// Whether _Change…_ is offered, for tests.
    pub fn offers_change(&self) -> bool {
        self.inner.change.is_visible()
    }
}

impl Inner {
    /// Reads logind again and shows what it says.
    fn refresh(self: &Rc<Self>) {
        let weak = Rc::downgrade(self);
        let bus = self.bus.clone();
        let task = glib::spawn_future_local(async move {
            let read = match Logind::connect(&bus).await {
                Ok(logind) => match logind.actions().await {
                    Ok(actions) => Some(Read {
                        actions,
                        offered: logind.offered().await,
                    }),
                    Err(_) => None,
                },
                Err(_) => None,
            };
            if let Some(inner) = weak.upgrade() {
                inner.show(read);
            }
        });
        if let Some(old) = self.task.replace(Some(task)) {
            old.abort();
        }
    }

    /// Shows `read`; nothing hides the section.
    fn show(&self, read: Option<Read>) {
        self.root.set_visible(read.is_some());
        let Some(read) = read else {
            self.read.replace(None);
            return;
        };
        for (event, label) in &self.values {
            let action = read.actions.get(*event).text().translated();
            if read.actions.follows(*event) {
                label.set_text(&trf(
                    // TRANSLATORS: What logind does when the lid closes while plugged in, when
                    // nothing is set for it, such as "Suspend (as on battery)".
                    msg!("{action} (as on battery)"),
                    &[("action", &action)],
                ));
            } else {
                label.set_text(&action);
            }
        }
        let drop_in = logind::takes_drop_in();
        self.explanation.set_text(&if drop_in {
            tr(msg!(
                "These are the system's settings, kept by logind. Sway Things only shows them; \
                 Change… gives you the command that changes them."
            ))
            .to_owned()
        } else {
            trf(
                msg!(
                    "These are the system's settings, kept by elogind in {dir}. Sway Things only \
                     shows them."
                ),
                &[("dir", &logind::ELOGIND_DROP_INS)],
            )
        });
        self.held
            .set_text(&read.actions.power_key_long_press.text().translated());
        let docked = (self.lid_on)() && read.actions.lid_docked != Action::Ignore;
        self.docked.set_visible(docked);
        if docked {
            self.docked.set_text(tr(msg!(
                "The Displays page turns the built-in display off when the lid closes with \
                 another display on, but logind also acts then: set With another display on to \
                 Do nothing, or the computer won't stay on with the lid closed."
            )));
        }
        self.change.set_visible(drop_in);
        self.read.replace(Some(read));
    }
}

/// Opens the dialog over `parent` with what logind does now, `read`; `locks` says whether a
/// session lock locks the screen. `closed` runs when it closes.
fn open(parent: Option<&gtk::Window>, read: &Read, locks: bool, closed: impl Fn() + 'static) {
    let (window, content) =
        crate::widgets::region::dialog(parent, tr(msg!("Lid and Power Button")), false);
    window.set_default_width(560);

    content.append(&text(&trf(
        msg!(
            "Sway Things can't change the system's settings itself. Run the command below in a \
             terminal: it writes {file}, which logind reads at once and at every start."
        ),
        &[("file", &logind::DROP_IN)],
    )));
    let (grid, pickers) = pickers(read);
    content.append(&grid);

    let lock_note = text(tr(msg!(
        "Lock the screen only locks while Lock and Turn Off is on: logind asks the session to \
         lock, and swayidle does it."
    )));
    lock_note.set_visible(false);
    content.append(&message::wrap(message::Kind::Warning, &lock_note));

    let block = CopyBlock::command("");
    content.append(block.widget());
    let error = text("");
    error.set_visible(false);
    content.append(&message::wrap(message::Kind::Error, &error));

    let buttons = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    buttons.set_margin_top(8);
    buttons.set_halign(gtk::Align::End);
    let remove = gtk::ToggleButton::with_label(tr(msg!("Remove Drop-in")));
    remove.set_visible(logind::has_drop_in());
    remove.set_tooltip_text(Some(tr(msg!(
        "The command removes the file instead, and logind goes back to the system's settings"
    ))));
    let close = gtk::Button::with_label(tr(msg!("Close")));
    buttons.append(&remove);
    buttons.append(&close);
    content.append(&buttons);
    window.set_default_widget(Some(&close));

    let pickers = Rc::new(pickers);
    let base = read.actions.clone();
    let update = Rc::new(glib::clone!(
        #[weak]
        remove,
        #[weak]
        lock_note,
        #[weak]
        error,
        #[strong]
        block,
        #[strong]
        pickers,
        move || {
            let mut wanted = base.clone();
            for (event, picker, choices) in pickers.iter() {
                let index = usize::try_from(picker.selected()).unwrap_or(usize::MAX);
                if let Some(action) = choices.get(index) {
                    wanted.set(*event, action.clone());
                }
                picker.set_sensitive(!remove.is_active());
            }
            let command = if remove.is_active() {
                Ok(logind::remove_command())
            } else {
                logind::drop_in_command(&wanted)
            };
            match command {
                Ok(command) => {
                    block.set_text(&command);
                    block.widget().set_visible(true);
                    error.set_visible(false);
                }
                Err(why) => {
                    block.widget().set_visible(false);
                    error.set_text(&why.translated());
                    error.set_visible(true);
                }
            }
            let locking = Event::ALL
                .iter()
                .any(|event| *wanted.get(*event) == Action::Lock);
            lock_note.set_visible(locking && !locks && !remove.is_active());
        }
    ));
    for (_, picker, _) in pickers.iter() {
        let update = Rc::clone(&update);
        picker.connect_selected_notify(move |_| update());
    }
    let toggled = Rc::clone(&update);
    remove.connect_toggled(move |_| toggled());
    update();

    close.connect_clicked(glib::clone!(
        #[weak]
        window,
        move |_| window.close()
    ));
    window.connect_close_request(move |_| {
        closed();
        glib::Propagation::Proceed
    });
    window.present();
}

/// A drop-down of the dialog: the event it is for, and the actions it offers, in its order.
type Picker = (Event, gtk::DropDown, Vec<Action>);

/// The drop-downs of the dialog, one per event, at what logind does now (`read`), in a grid with
/// their names.
fn pickers(read: &Read) -> (gtk::Grid, Vec<Picker>) {
    let grid = gtk::Grid::new();
    grid.set_row_spacing(8);
    grid.set_column_spacing(12);
    let mut pickers = Vec::new();
    for (index, event) in Event::ALL.into_iter().enumerate() {
        let title = match event {
            Event::Lid => tr(msg!("Lid closed on battery")),
            Event::LidExternalPower => tr(msg!("Lid closed while plugged in")),
            Event::LidDocked => tr(msg!("Lid closed with another display on")),
            Event::PowerKey => tr(msg!("Power button pressed")),
        };
        let current = read.actions.get(event).clone();
        // What logind does now stays a choice, also one the dialog doesn't offer itself.
        let mut choices = read.offered.clone();
        if !choices.contains(&current) {
            choices.push(current.clone());
        }
        let names: Vec<String> = choices
            .iter()
            .map(|action| action.text().translated())
            .collect();
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        let picker = gtk::DropDown::from_strings(&names);
        let selected = choices
            .iter()
            .position(|action| *action == current)
            .and_then(|index| u32::try_from(index).ok())
            .unwrap_or(0);
        picker.set_selected(selected);
        picker.set_valign(gtk::Align::Center);
        picker.update_property(&[gtk::accessible::Property::Label(title)]);
        let label = gtk::Label::new(Some(title));
        label.set_xalign(0.0);
        label.set_hexpand(true);
        let row = i32::try_from(index).unwrap_or(0);
        grid.attach(&label, 0, row, 1, 1);
        grid.attach(&picker, 1, row, 1, 1);
        pickers.push((event, picker, choices));
    }
    (grid, pickers)
}

/// A row named `title` with the label of a value at its end.
fn value_row(title: &str) -> (gtk::ListBoxRow, gtk::Label) {
    let value = subtitle();
    let item = list_row(&row(
        &gtk::Label::new(Some(title)),
        &gtk::Label::new(None),
        &[value.upcast_ref()],
    ));
    (item, value)
}

/// A wrapped label for the text of the dialog.
fn text(text: &str) -> gtk::Label {
    let label = gtk::Label::new(Some(text));
    label.set_xalign(0.0);
    label.set_wrap(true);
    label.set_wrap_mode(gtk::pango::WrapMode::WordChar);
    label.set_max_width_chars(60);
    label
}
