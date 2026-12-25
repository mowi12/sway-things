// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! A date and a time to pick.
//!
//! The days are those of GTK's calendar: it knows on which day the week starts in the user's
//! country, and works with the keyboard and with screen readers. The heading above it is our own.
//! A click on the month shows all months, one on the year a list of years.
//!
//! In GTK's calendar the selected day moves along with the month. Here it stays the one that was
//! picked while the user looks around: a class marks it, wherever it is seen.

use gtk::prelude::*;
use gtk::subclass::prelude::*;
use gtk::{gdk, glib, pango};

use crate::motion;
use crate::number::steps;

/// The names of the buttons, translated by the caller.
#[derive(Debug, Clone, Copy)]
pub struct Names<'a> {
    /// Of the arrow to the month before, or to earlier years.
    pub previous: &'a str,
    /// Of the arrow to the next one, or to later ones.
    pub next: &'a str,
    /// What a click on the month does.
    pub months: &'a str,
    /// What a click on the year does.
    pub years: &'a str,
}

mod imp {
    use std::cell::{Cell, OnceCell, RefCell};

    use gtk::glib;
    use gtk::subclass::prelude::*;

    pub struct Parts {
        pub month: gtk::ToggleButton,
        pub year: gtk::ToggleButton,
        pub calendar: gtk::Calendar,
        pub stack: gtk::Stack,
        pub months: Vec<gtk::Button>,
        pub years: Vec<gtk::Button>,
        pub list: gtk::ScrolledWindow,
    }

    pub type Changed = Box<dyn Fn(&glib::DateTime)>;

    #[derive(Default)]
    pub struct DatePicker {
        pub parts: OnceCell<Parts>,
        /// The day that is picked, while the calendar may show another month.
        pub date: RefCell<Option<glib::DateTime>>,
        pub changed: RefCell<Vec<Changed>>,
        /// The month shown, counted from the year 0, and whether it came with the second of two
        /// equal animations: only another one starts again.
        pub shown: Cell<Option<i32>>,
        pub second: Cell<bool>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for DatePicker {
        const NAME: &'static str = "StDatePicker";
        type Type = super::DatePicker;
        type ParentType = gtk::Box;
    }

    impl ObjectImpl for DatePicker {}
    impl WidgetImpl for DatePicker {}
    impl BoxImpl for DatePicker {}
}

glib::wrapper! {
    /// The calendar with its heading. In CSS it is `.st-date-picker`.
    pub struct DatePicker(ObjectSubclass<imp::DatePicker>)
        @extends gtk::Box, gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget, gtk::Orientable;
}

/// The classes of the days while they come in, from the start and from the end.
const COMES: [[&str; 2]; 2] = [
    ["st-from-start", "st-from-start-again"],
    ["st-from-end", "st-from-end-again"],
];

/// The years that can be picked from the list.
const YEARS: std::ops::RangeInclusive<i32> = 1900..=2100;

/// What is shown below the heading.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum View {
    Days,
    Months,
    Years,
}

impl DatePicker {
    /// A calendar at today.
    pub fn new(names: Names) -> Self {
        let picker: Self = glib::Object::builder()
            .property("orientation", gtk::Orientation::Vertical)
            .build();
        picker.add_css_class("st-date-picker");
        let [month, year] = [names.months, names.years].map(|name| {
            let button = gtk::ToggleButton::new();
            button.add_css_class("flat");
            button.add_css_class("st-month");
            button.set_tooltip_text(Some(name));
            button.connect_toggled(glib::clone!(
                #[weak]
                picker,
                move |button| picker.turn_to(button)
            ));
            button
        });
        let calendar = gtk::Calendar::builder().show_heading(false).build();
        picker.hear(&calendar);
        let (month_grid, months) = grid(
            (1..=12).map(|_| String::new()),
            3,
            glib::clone!(
                #[weak]
                picker,
                move |index| picker.look_at(|year, _| (year, index + 1))
            ),
        );
        month_grid.set_row_homogeneous(true);
        let (year_grid, years) = grid(
            YEARS.map(|year| year.to_string()),
            4,
            glib::clone!(
                #[weak]
                picker,
                move |index| picker.look_at(|_, month| (YEARS.start() + index, month))
            ),
        );
        let list = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .child(&year_grid)
            .build();
        list.connect_map(glib::clone!(
            #[weak]
            picker,
            move |_| picker.show_year()
        ));
        let stack = gtk::Stack::builder()
            .transition_type(gtk::StackTransitionType::Crossfade)
            .build();
        stack.add_child(&calendar);
        stack.add_child(&month_grid);
        stack.add_child(&list);
        picker.append(&picker.heading(names, &month, &year));
        picker.append(&stack);
        picker.imp().parts.get_or_init(|| imp::Parts {
            month,
            year,
            calendar,
            stack,
            months,
            years,
            list,
        });
        if let Ok(today) = glib::DateTime::now_local() {
            picker.set_date(&today);
        }
        picker
    }

    /// The month and the year between the two arrows.
    fn heading(
        &self,
        names: Names,
        month: &gtk::ToggleButton,
        year: &gtk::ToggleButton,
    ) -> gtk::Box {
        let arrow = |icon: &str, name: &str, by: i32| {
            let button = gtk::Button::from_icon_name(icon);
            button.add_css_class("flat");
            button.set_tooltip_text(Some(name));
            button.update_property(&[gtk::accessible::Property::Label(name)]);
            button.connect_clicked(glib::clone!(
                #[weak(rename_to = picker)]
                self,
                move |_| picker.go(by)
            ));
            button
        };
        let title = gtk::Box::builder()
            .halign(gtk::Align::Center)
            .hexpand(true)
            .build();
        title.append(month);
        title.append(year);
        let heading = gtk::Box::new(gtk::Orientation::Horizontal, 4);
        heading.append(&arrow("go-previous-symbolic", names.previous, -1));
        heading.append(&title);
        heading.append(&arrow("go-next-symbolic", names.next, 1));
        heading
    }

    /// Follows the month of `calendar`, and hears which day the user picks in it.
    fn hear(&self, calendar: &gtk::Calendar) {
        for part in ["month", "year"] {
            calendar.connect_notify_local(
                Some(part),
                glib::clone!(
                    #[weak(rename_to = picker)]
                    self,
                    move |_, _| picker.follow()
                ),
            );
        }
        // GTK selects first, and says so only if the day has another number.
        let take = glib::clone!(
            #[weak(rename_to = picker)]
            self,
            move || {
                glib::idle_add_local_once(glib::clone!(
                    #[weak]
                    picker,
                    move || picker.take_day()
                ));
            }
        );
        let click = gtk::GestureClick::new();
        click.set_propagation_phase(gtk::PropagationPhase::Capture);
        let took = take.clone();
        click.connect_pressed(move |click, _, x, y| {
            let under = click
                .widget()
                .and_then(|calendar| calendar.pick(x, y, gtk::PickFlags::DEFAULT));
            if under.is_some_and(|day| day.has_css_class("day-number")) {
                took();
            }
        });
        calendar.add_controller(click);
        let keys = gtk::EventControllerKey::new();
        keys.set_propagation_phase(gtk::PropagationPhase::Capture);
        keys.connect_key_pressed(move |_, key, _, _| {
            let picks = [
                gdk::Key::space,
                gdk::Key::KP_Space,
                gdk::Key::Return,
                gdk::Key::KP_Enter,
            ];
            if picks.contains(&key) {
                take();
            }
            glib::Propagation::Proceed
        });
        calendar.add_controller(keys);
    }

    /// The day that is picked.
    pub fn date(&self) -> Option<glib::DateTime> {
        self.imp().date.borrow().clone()
    }

    /// Picks the day of `date`, shows its month and tells nobody.
    pub fn set_date(&self, date: &glib::DateTime) {
        self.imp().date.replace(Some(date.clone()));
        if let Some(parts) = self.imp().parts.get() {
            parts.calendar.select_day(date);
        }
        self.follow();
    }

    /// Calls `changed` with each day the user picks.
    pub fn connect_changed(&self, changed: impl Fn(&glib::DateTime) + 'static) {
        self.imp().changed.borrow_mut().push(Box::new(changed));
    }

    /// Takes the day the user selected in the calendar.
    fn take_day(&self) {
        let imp = self.imp();
        let Some(parts) = imp.parts.get() else {
            return;
        };
        let date = parts.calendar.date();
        let is_new = self.date().is_none_or(|old| old.ymd() != date.ymd());
        imp.date.replace(Some(date.clone()));
        self.mark();
        if is_new {
            for changed in imp.changed.borrow().iter() {
                changed(&date);
            }
        }
    }

    fn view(&self) -> View {
        match self.imp().parts.get() {
            Some(parts) if parts.month.is_active() => View::Months,
            Some(parts) if parts.year.is_active() => View::Years,
            _ => View::Days,
        }
    }

    /// Shows what the two buttons of the heading say, of which `button` was clicked.
    fn turn_to(&self, button: &gtk::ToggleButton) {
        let Some(parts) = self.imp().parts.get() else {
            return;
        };
        if button.is_active() {
            for other in [&parts.month, &parts.year] {
                if other != button {
                    other.set_active(false);
                }
            }
        }
        let time = motion::STATE.mul_f64(motion::slowdown());
        let time = u32::try_from(time.as_millis()).unwrap_or(0);
        parts.stack.set_transition_duration(time);
        let shown = match self.view() {
            View::Days => Some(parts.calendar.clone().upcast()),
            View::Months => parts.months.first().and_then(WidgetExt::parent),
            View::Years => Some(parts.list.clone().upcast::<gtk::Widget>()),
        };
        if let Some(shown) = shown {
            parts.stack.set_visible_child(&shown);
        }
    }

    /// Goes one month on or back. The months go by a year, and the years by a page.
    fn go(&self, by: i32) {
        let Some(parts) = self.imp().parts.get() else {
            return;
        };
        let months = match self.view() {
            View::Days => by,
            View::Months => 12 * by,
            View::Years => {
                let place = parts.list.vadjustment();
                place.set_value(place.value() + f64::from(by) * place.page_size() * 0.8);
                return;
            }
        };
        let date = parts.calendar.date();
        let month = date.year() * 12 + date.month() - 1 + months;
        self.show_month(month.div_euclid(12), month.rem_euclid(12) + 1);
    }

    /// Shows the month `which` makes of the year and the month shown, with its days.
    fn look_at(&self, which: impl Fn(i32, i32) -> (i32, i32)) {
        let Some(parts) = self.imp().parts.get() else {
            return;
        };
        let date = parts.calendar.date();
        let (year, month) = which(date.year(), date.month());
        self.show_month(year, month);
        parts.month.set_active(false);
        parts.year.set_active(false);
        parts.calendar.grab_focus();
    }

    /// Shows a month without picking a day of it.
    fn show_month(&self, year: i32, month: i32) {
        let Some(parts) = self.imp().parts.get() else {
            return;
        };
        let picked = self.date();
        let of_picked = picked.filter(|date| (date.year(), date.month()) == (year, month));
        let date = match of_picked {
            Some(date) => Ok(date),
            None => glib::DateTime::from_local(year, month, 1, 12, 0, 0.0),
        };
        if let Ok(date) = date {
            parts.calendar.select_day(&date);
            self.follow();
        }
    }

    /// Scrolls the list to the year shown, in the middle.
    fn show_year(&self) {
        let Some(parts) = self.imp().parts.get() else {
            return;
        };
        let index = usize::try_from(parts.calendar.date().year() - YEARS.start());
        let button = index.ok().and_then(|index| parts.years.get(index)).cloned();
        let Some(button) = button else { return };
        // Once it has its size.
        parts.list.add_tick_callback(move |list, _| {
            let place = list.vadjustment();
            let bounds = button
                .parent()
                .and_then(|years| button.compute_bounds(&years))
                .filter(|_| place.upper() > place.page_size() && place.page_size() > 0.0);
            let Some(bounds) = bounds else {
                return glib::ControlFlow::Continue;
            };
            button.grab_focus();
            place.set_value(f64::from(bounds.center().y()) - place.page_size() / 2.0);
            glib::ControlFlow::Break
        });
    }

    /// Shows the month of the calendar in the heading, and lets its days come from where it is.
    fn follow(&self) {
        let imp = self.imp();
        let Some(parts) = imp.parts.get() else {
            return;
        };
        let date = parts.calendar.date();
        // `%OB` is the name of the month where it stands alone.
        if let Ok(name) = date.format("%OB") {
            parts.month.set_label(&name);
        }
        parts.year.set_label(&date.year().to_string());
        for (index, button) in (1..).zip(&parts.months) {
            let day = glib::DateTime::from_local(date.year(), index, 1, 12, 0, 0.0);
            if let Ok(name) = day.and_then(|day| day.format("%Ob")) {
                button.set_label(&name);
            }
            set_class(button, "st-picked", index == date.month());
        }
        for (year, button) in YEARS.zip(&parts.years) {
            set_class(button, "st-picked", year == date.year());
        }
        self.mark();
        let month = date.year() * 12 + date.month();
        let Some(before) = imp.shown.replace(Some(month)).filter(|was| *was != month) else {
            return;
        };
        for class in COMES.into_iter().flatten() {
            parts.calendar.remove_css_class(class);
        }
        if !self.is_mapped() || !motion::enabled(self) {
            return;
        }
        let forward = (month > before) == (self.direction() != gtk::TextDirection::Rtl);
        let second = !imp.second.replace(!imp.second.get());
        let class = COMES
            .get(usize::from(forward))
            .and_then(|classes| classes.get(usize::from(second)));
        if let Some(class) = class {
            parts.calendar.add_css_class(class);
        }
    }

    /// Marks the picked day where it is seen: in its month, or in grey at the edge of the one
    /// before or after it.
    fn mark(&self) {
        let (Some(parts), Some(picked)) = (self.imp().parts.get(), self.date()) else {
            return;
        };
        let shown = parts.calendar.date();
        let months = |date: &glib::DateTime| date.year() * 12 + date.month();
        let away = months(&picked) - months(&shown);
        let number = picked.day_of_month().to_string();
        // Which month a day is of: the days in grey come before and after those of this month.
        let mut of = -1;
        for day in days(parts.calendar.upcast_ref()) {
            let is_other = day.has_css_class("other-month");
            if of == -1 && !is_other {
                of = 0;
            } else if of == 0 && is_other {
                of = 1;
            }
            let is_picked = of == away && day.label() == number;
            set_class(&day, "st-picked-day", is_picked);
            day.update_state(&[gtk::accessible::State::Selected(Some(is_picked))]);
        }
    }

    /// Whether the months or the years are shown in the place of the days.
    pub fn shows_days(&self) -> bool {
        self.view() == View::Days
    }
}

fn set_class(widget: &impl IsA<gtk::Widget>, class: &str, on: bool) {
    if on {
        widget.add_css_class(class);
    } else {
        widget.remove_css_class(class);
    }
}

/// The labels of the days in `calendar`, in their order.
fn days(calendar: &gtk::Widget) -> Vec<gtk::Label> {
    let mut found = Vec::new();
    let mut child = calendar.first_child();
    while let Some(part) = child {
        match part.downcast_ref::<gtk::Label>() {
            Some(label) if label.has_css_class("day-number") => found.push(label.clone()),
            _ => found.extend(days(&part)),
        }
        child = part.next_sibling();
    }
    found
}

/// Buttons with `names` in lines of `in_line`. Calls `picked` with the index of the one clicked.
fn grid(
    names: impl Iterator<Item = String>,
    in_line: i32,
    picked: impl Fn(i32) + Clone + 'static,
) -> (gtk::Grid, Vec<gtk::Button>) {
    let grid = gtk::Grid::builder().column_homogeneous(true).build();
    grid.add_css_class("st-months");
    let buttons = (0..)
        .zip(names)
        .map(|(index, name)| {
            let button = gtk::Button::with_label(&name);
            button.add_css_class("flat");
            let picked = picked.clone();
            button.connect_clicked(move |_| picked(index));
            grid.attach(&button, index % in_line, index / in_line, 1, 1);
            button
        })
        .collect();
    (grid, buttons)
}

/// The names of the parts of a [`time`], translated by the caller.
#[derive(Debug, Clone, Copy)]
pub struct TimeNames<'a> {
    /// Of the field with the hour.
    pub hour: &'a str,
    /// Of the field with the minute.
    pub minute: &'a str,
    /// Of the arrows for a later and for an earlier time.
    pub later: &'a str,
    /// See `later`.
    pub earlier: &'a str,
}

/// A time of the day to type, or to change with the arrows above and below.
#[derive(Debug, Clone)]
pub struct Time {
    /// What to show. In CSS it is `.st-time`.
    pub widget: gtk::Box,
    /// The hour, from 0 to 23.
    pub hour: gtk::SpinButton,
    /// The minute, from 0 to 59.
    pub minute: gtk::SpinButton,
}

/// A time at `hour` and `minute`. After the last hour or minute comes the first one.
pub fn time(hour: u8, minute: u8, names: TimeNames) -> Time {
    let widget = gtk::Box::builder().halign(gtk::Align::Center).build();
    widget.add_css_class("st-time");
    // Hours are left of minutes in every language.
    widget.set_direction(gtk::TextDirection::Ltr);
    let [hour, minute] =
        [(23.0, hour, names.hour), (59.0, minute, names.minute)].map(|(most, value, name)| {
            let field = gtk::SpinButton::with_range(0.0, most, 1.0);
            field.set_value(f64::from(value));
            field.set_wrap(true);
            field.set_numeric(true);
            field.set_width_chars(2);
            field.set_max_width_chars(2);
            field.set_alignment(0.5);
            field.connect_output(|field| {
                field.set_text(&format!("{:02}", field.value_as_int()));
                glib::Propagation::Stop
            });
            field.update();
            field.update_property(&[gtk::accessible::Property::Label(name)]);
            crate::number::hide_buttons(&field);
            let arrow = |icon: &str, name: &str, up: bool| {
                let button = gtk::Button::from_icon_name(icon);
                button.add_css_class("flat");
                button.add_css_class("st-arrow");
                // The arrow keys do the same in the field.
                button.set_focusable(false);
                button.update_property(&[gtk::accessible::Property::Label(name)]);
                steps(&button, &field, up);
                button
            };
            let whole = gtk::Box::new(gtk::Orientation::Vertical, 2);
            whole.append(&arrow("pan-up-symbolic", names.later, true));
            whole.append(&crate::Field::new(&field));
            whole.append(&arrow("pan-down-symbolic", names.earlier, false));
            if widget.first_child().is_some() {
                let colon = gtk::Label::new(Some(":"));
                colon.set_attributes(Some(&bold()));
                widget.append(&colon);
            }
            widget.append(&whole);
            field
        });
    Time {
        widget,
        hour,
        minute,
    }
}

fn bold() -> pango::AttrList {
    let attributes = pango::AttrList::new();
    attributes.insert(pango::AttrInt::new_weight(pango::Weight::Bold));
    attributes
}
