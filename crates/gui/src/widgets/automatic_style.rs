// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The automatic style on Apps Look & Feel:
//!
//! - only the rows of the style chosen show: the schedule, its times and the two GTK themes with
//!   Automatic, the one GTK theme with the others;
//! - below the style while it is Automatic: until when it stays light or dark, or what keeps it from
//!   following the time. That darkman turns the style instead, and that nothing turns it between two
//!   starts of sway without systemd.
//!
//! The timer follows the settings through the model once they stood still for a moment
//! ([`Model::connect_followed`]); a timer that can't be started shows here too.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use gtk::glib;
use gtk::prelude::*;
use sway_things_core::look::schedule::{self, Schedule, Turns};
use sway_things_core::participant::Done;
use sway_things_core::registry::Registry;
use sway_things_core::registry::look::{
    DARK_FROM, DARK_TO, GTK_THEME, GTK_THEME_DARK, GTK_THEME_LIGHT, SCHEDULE, STYLE,
};
use sway_things_core::systemd;
use sway_things_core::view::Locked;

use super::SettingRow;
use crate::i18n::{Msg, msg, tr, trf};
use crate::model::Model;
use crate::widgets::live::on_screen;
use crate::widgets::message;

/// How often the note looks at the time and for darkman while it is on screen, in seconds.
const LOOK: u32 = 10;

/// The rows that show only while they change something.
const ROWS: [&str; 6] = [
    SCHEDULE,
    DARK_FROM,
    DARK_TO,
    GTK_THEME,
    GTK_THEME_LIGHT,
    GTK_THEME_DARK,
];

// Messages used inside closures, which xgettext can't look into: they are marked out here.
// TRANSLATORS: The style of the apps now, and the time it turns, such as 20:00.
const LIGHT_UNTIL: Msg = msg!("Light until {time}");
// TRANSLATORS: The style of the apps now, and the time it turns, such as 07:00.
const DARK_UNTIL: Msg = msg!("Dark until {time}");
const LIGHT_UNTIL_SUNSET: Msg = msg!("Light until sunset at {time}");
const DARK_UNTIL_SUNRISE: Msg = msg!("Dark until sunrise at {time}");
const NO_SUNSET: Msg = msg!("Light all day, because the sun doesn\u{2019}t set");
const NO_SUNRISE: Msg = msg!("Dark all day, because the sun doesn\u{2019}t rise");
const DARKMAN: Msg = msg!(
    "darkman runs and turns the style itself, so this schedule waits. Stop darkman to use it."
);
const NO_TIMER: Msg = msg!(
    "There is no systemd user session to turn the style at that time. It turns when sway starts \
     or reloads."
);

/// What the note shows, to rebuild it only when that changes.
#[derive(Clone, PartialEq, Eq)]
enum Shown {
    Nothing,
    /// Until when the style stays as it is, and whether a timer turns it then.
    Until {
        text: String,
        timer: bool,
    },
    Darkman,
    Problem(String),
}

/// The note and what it follows.
struct Ui {
    model: glib::WeakRef<Model>,
    notes: gtk::Box,
    shown: RefCell<Shown>,
    darkman: Cell<bool>,
    /// Why the timer couldn't be started for the settings as they are.
    failed: RefCell<Option<String>>,
}

/// Hides `row` while it changes nothing with the style chosen, if it is one of [`ROWS`].
pub fn follow(model: &Model, row: &SettingRow) {
    let Some(setting) = row
        .setting()
        .filter(|setting| ROWS.contains(&setting.key()))
    else {
        return;
    };
    // Its item in the list hides with it.
    let show = move |model: &Model, row: &SettingRow| {
        if let Some(view) = model.view(setting, None) {
            row.set_visible(!matches!(view.locked, Some(Locked::Needs(_))));
        }
    };
    show(model, row);
    model.connect_changed(glib::clone!(
        #[weak]
        row,
        move |model| show(model, &row)
    ));
}

/// The note below the row of the style.
pub fn below(model: &Model, row: &SettingRow) -> Option<gtk::Widget> {
    if row.setting()?.key() != STYLE {
        return None;
    }
    let notes = message::notes();
    let ui = Rc::new(Ui {
        model: model.downgrade(),
        notes: notes.clone(),
        shown: RefCell::new(Shown::Nothing),
        darkman: Cell::new(false),
        failed: RefCell::new(None),
    });
    let weak = Rc::downgrade(&ui);
    model.connect_changed(move |_| {
        if let Some(ui) = weak.upgrade() {
            ui.refresh();
        }
    });
    let weak = Rc::downgrade(&ui);
    model.connect_followed(move |_, done| {
        if let (Some(ui), Done::Style(result)) = (weak.upgrade(), done) {
            let error = result.as_ref().err();
            ui.failed
                .replace(error.map(sway_things_core::i18n::Text::translated));
            ui.refresh();
        }
    });
    let weak = Rc::downgrade(&ui);
    notes.connect_map(move |_| {
        if let Some(ui) = weak.upgrade() {
            ui.look_for_darkman();
        }
    });
    // The time goes on and darkman starts or ends while the page is on screen.
    let weak = Rc::downgrade(&ui);
    glib::timeout_add_seconds_local(LOOK, move || {
        let Some(ui) = weak.upgrade() else {
            return glib::ControlFlow::Break;
        };
        if on_screen(&ui.notes) {
            ui.look_for_darkman();
        }
        glib::ControlFlow::Continue
    });
    ui.refresh();
    // The closures hold the note's state weakly; the widget keeps it until it goes.
    notes.connect_destroy(move |_| {
        let _ = &ui;
    });
    Some(notes.upcast())
}

impl Ui {
    /// Asks whether darkman runs, then refreshes.
    fn look_for_darkman(self: &Rc<Self>) {
        let ui = Rc::clone(self);
        glib::spawn_future_local(async move {
            ui.darkman.set(schedule::darkman_runs().await);
            ui.refresh();
        });
    }

    /// What there is to say now.
    fn now(&self) -> Shown {
        let schedule = self.model.upgrade().and_then(|model| {
            Schedule::read(|key| {
                let setting = Registry::builtin().get(key)?;
                model.view(setting, None).map(|view| view.value)
            })
        });
        let Some(schedule) = schedule else {
            return Shown::Nothing;
        };
        if self.darkman.get() {
            return Shown::Darkman;
        }
        let moment = match schedule.now() {
            Ok(moment) => moment,
            Err(problem) => return Shown::Problem(problem.text().translated()),
        };
        if let Some(error) = self.failed.borrow().as_ref() {
            return Shown::Problem(error.clone());
        }
        let by_sun = matches!(schedule.turns, Turns::Sunset(_));
        let text = match (moment.dark, by_sun) {
            (false, false) => LIGHT_UNTIL,
            (true, false) => DARK_UNTIL,
            (false, true) => LIGHT_UNTIL_SUNSET,
            (true, true) => DARK_UNTIL_SUNRISE,
        };
        let text = match moment.until() {
            Some(time) => trf(text, &[("time", &time)]),
            None if moment.dark => tr(NO_SUNRISE).to_owned(),
            None => tr(NO_SUNSET).to_owned(),
        };
        Shown::Until {
            text,
            timer: systemd::has_timers(),
        }
    }

    /// Rebuilds the note if what it says changed.
    fn refresh(&self) {
        let shown = self.now();
        if *self.shown.borrow() == shown {
            self.notes.set_visible(shown != Shown::Nothing);
            return;
        }
        while let Some(child) = self.notes.first_child() {
            self.notes.remove(&child);
        }
        match &shown {
            Shown::Nothing => {}
            Shown::Until { text, timer } => {
                self.notes.append(&crate::widgets::text::dim(text.as_str()));
                if !timer {
                    let note = message::new(message::Kind::Warning, tr(NO_TIMER));
                    self.notes.append(&note);
                }
            }
            Shown::Darkman => {
                let note = message::new(message::Kind::Info, tr(DARKMAN));
                self.notes.append(&note);
            }
            Shown::Problem(problem) => {
                let note = message::new(message::Kind::Error, problem.as_str());
                self.notes.append(&note);
            }
        }
        self.notes.set_visible(shown != Shown::Nothing);
        self.shown.replace(shown);
    }
}
