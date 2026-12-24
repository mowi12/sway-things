// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The dialog that sets the clock by hand: a calendar, the hour and the minute, in the system's
//! time zone.

use std::cell::RefCell;
use std::rc::Rc;

use gtk::glib;
use gtk::prelude::*;
use sway_things_core::region::zones::{self, LocalTime};

use crate::i18n::{msg, tr, trf};
use crate::style;
use crate::widgets::pickers;

/// What the dialog calls with the date and time picked, once.
type Picked = Rc<RefCell<Option<Box<dyn FnOnce(LocalTime)>>>>;

/// Opens the dialog over `parent`, starting at the time it is now in `zone`; `picked` gets what
/// the user sets. Closing it otherwise sets nothing.
pub fn open(
    parent: Option<&gtk::Window>,
    zone: &str,
    picked: impl FnOnce(LocalTime) + 'static,
) -> gtk::Window {
    let (window, content) = super::dialog(parent, tr(msg!("Date & Time")), false);

    let now = zones::local_now(zone);
    let calendar = pickers::date_picker();
    if let Ok(date) = glib::DateTime::from_utc(
        i32::from(now.year),
        i32::from(now.month),
        i32::from(now.day),
        12,
        0,
        0.0,
    ) {
        calendar.set_date(&date);
    }
    content.append(&calendar);

    let time = pickers::time(
        u8::try_from(now.hour).unwrap_or(0),
        u8::try_from(now.minute).unwrap_or(0),
    );
    content.append(&time.widget);
    let (hour, minute) = (time.hour, time.minute);

    let note = gtk::Label::new(Some(&trf(
        msg!("In the time zone {zone}"),
        &[("zone", &zone)],
    )));
    note.add_css_class(style::DIM);
    crate::widgets::text::wrap_centered(&note);
    content.append(&note);

    let buttons = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    buttons.set_homogeneous(true);
    buttons.set_margin_top(8);
    let cancel = super::cancel_button(&window);
    let set = gtk::Button::with_label(tr(msg!("Set")));
    set.add_css_class("suggested-action");
    buttons.append(&cancel);
    buttons.append(&set);
    content.append(&buttons);
    window.set_default_widget(Some(&set));

    let picked: Picked = Rc::new(RefCell::new(Some(Box::new(picked))));
    set.connect_clicked(glib::clone!(
        #[weak]
        window,
        #[weak]
        calendar,
        #[weak]
        hour,
        #[weak]
        minute,
        move |_| {
            let Some(date) = calendar.date() else { return };
            let time = LocalTime {
                year: i16::try_from(date.year()).unwrap_or(1970),
                month: i8::try_from(date.month()).unwrap_or(1),
                day: i8::try_from(date.day_of_month()).unwrap_or(1),
                hour: i8::try_from(hour.value_as_int()).unwrap_or(0),
                minute: i8::try_from(minute.value_as_int()).unwrap_or(0),
            };
            if let Some(done) = picked.borrow_mut().take() {
                done(time);
            }
            window.close();
        }
    ));
    window.present();
    calendar.child_focus(gtk::DirectionType::TabForward);
    window
}
