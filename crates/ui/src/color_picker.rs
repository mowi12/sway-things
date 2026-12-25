// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! A color picker: ready colors, a field and a slider for any other one, and its code to type or to
//! copy, in the [format](crate::color_code) the user likes. It changes the color at once; the color
//! from before is one click away.

use std::cell::Cell;
use std::rc::Rc;

use gtk::glib;
use gtk::prelude::*;
use gtk::subclass::prelude::*;
use sway_things_core::command::Color;

use crate::color_code::Format;
use crate::color_field::{ColorField, Shade};
use crate::copy_button::{self, copy_button};
use crate::hsv::Hsv;
use crate::message::{Kind, Placement};
use crate::swap::{Swap, Way};
use crate::swatch::Round;
use crate::{Message, Segments, Swatch, appear};

/// The names of its parts, translated by the caller.
#[derive(Debug, Clone, Copy)]
pub struct Names<'a> {
    /// Of the field with how colorful and how bright.
    pub shade: &'a str,
    /// Of the slider for the hue.
    pub hue: &'a str,
    /// Of the slider for how opaque it is.
    pub opacity: &'a str,
    /// Of the field with the code, such as `#2b6cb0`.
    pub code: &'a str,
    /// Of the button that goes back to the color from before.
    pub before: &'a str,
    /// Of the button that copies the code.
    pub copy: &'a str,
    /// What that button says once it is done.
    pub copied: &'a str,
    /// Of the choice between the ways to write the code.
    pub format: &'a str,
    /// Of the button that picks a color from the screen.
    pub screen: &'a str,
}

/// How many ready colors are in a line.
const IN_LINE: u32 = 8;

mod imp {
    use std::cell::{Cell, OnceCell, RefCell};

    use gtk::glib;
    use gtk::subclass::prelude::*;
    use sway_things_core::command::Color;

    use crate::color_code::Format;
    use crate::color_field::{ColorField, Shade};
    use crate::hsv::Hsv;
    use crate::{Message, Swatch};

    pub type Changed = Box<dyn Fn(Color)>;

    pub struct Parts {
        pub field: ColorField,
        pub hue: Shade,
        pub alpha: Option<Shade>,
        pub code: gtk::Entry,
        pub now: Swatch,
        pub before: Swatch,
        pub ready: Vec<Swatch>,
        /// Shown once there is a way to pick from the screen, with what is said if that fails.
        pub screen: gtk::Button,
        pub problem: Message,
    }

    pub struct ColorPicker {
        /// While its popover opens again, the color from before stays.
        pub reopens: Cell<bool>,
        pub parts: OnceCell<Parts>,
        pub color: Cell<Hsv>,
        pub alpha: Cell<u8>,
        /// While it shows a color, its parts report nothing.
        pub shows: Cell<bool>,
        pub changed: RefCell<Vec<Changed>>,
        /// Told when it is shown another color.
        pub shown: RefCell<Vec<Box<dyn Fn()>>>,
        pub format: Cell<Format>,
        /// Told when the code is written in another way.
        pub rewritten: RefCell<Vec<Box<dyn Fn()>>>,
    }

    impl Default for ColorPicker {
        fn default() -> Self {
            Self {
                reopens: Cell::default(),
                parts: OnceCell::new(),
                color: Cell::default(),
                alpha: Cell::new(u8::MAX),
                shows: Cell::default(),
                changed: RefCell::default(),
                shown: RefCell::default(),
                format: Cell::default(),
                rewritten: RefCell::default(),
            }
        }
    }

    #[glib::object_subclass]
    impl ObjectSubclass for ColorPicker {
        const NAME: &'static str = "StColorPicker";
        type Type = super::ColorPicker;
        type ParentType = gtk::Box;
    }

    impl ObjectImpl for ColorPicker {}
    impl WidgetImpl for ColorPicker {}
    impl BoxImpl for ColorPicker {}
}

glib::wrapper! {
    /// The picker. In CSS it is `.st-color-picker`.
    pub struct ColorPicker(ObjectSubclass<imp::ColorPicker>)
        @extends gtk::Box, gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget, gtk::Orientable;
}

/// What hears about a color from the screen: the color, nothing if the user changed their mind, or
/// why it couldn't be picked.
pub type FromScreen = Box<dyn FnOnce(Result<Option<Color>, String>)>;

/// Which part changed the color, which needn't be shown it again.
#[derive(Clone, Copy, PartialEq, Eq)]
enum By {
    Pointer,
    Code,
    Click,
}

impl ColorPicker {
    /// A picker at `color` with the `ready` colors and their names. If `color` has an alpha, that
    /// can be picked too.
    pub fn new(names: Names, ready: &[(&str, Color)], color: Color) -> Self {
        let picker: Self = glib::Object::builder()
            .property("orientation", gtk::Orientation::Vertical)
            .build();
        picker.add_css_class("st-color-picker");

        let (colors, swatches) = picker.ready_colors(ready);
        let field = ColorField::new(
            names.shade,
            glib::clone!(
                #[weak]
                picker,
                move |saturation, value| {
                    let color = Hsv {
                        saturation,
                        value,
                        ..picker.imp().color.get()
                    };
                    picker.change(color, None, By::Pointer);
                }
            ),
        );
        let (hue, alpha) = picker.sliders(names, color.alpha().is_some());

        let screen = gtk::Button::from_icon_name("color-select-symbolic");
        screen.add_css_class("st-from-screen");
        screen.set_visible(false);
        screen.set_valign(gtk::Align::Center);
        screen.set_tooltip_text(Some(names.screen));
        screen.update_property(&[gtk::accessible::Property::Label(names.screen)]);
        let problem = Message::new(Kind::Error, Placement::Field, "");
        problem.set_about(&screen);
        problem.keep_narrow();
        let sliders = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .hexpand(true)
            .valign(gtk::Align::Center)
            .build();
        sliders.append(&hue);
        if let Some(alpha) = &alpha {
            sliders.append(alpha);
        }
        let tools = gtk::Box::new(gtk::Orientation::Horizontal, 10);
        tools.append(&screen);
        tools.append(&sliders);
        let any = gtk::Box::new(gtk::Orientation::Vertical, 10);
        any.append(&field);
        any.append(&tools);

        // One shape: the color from before at its start, the new one with more room beside it.
        let [before, now] = [Round::Start, Round::End].map(|round| {
            let swatch = Swatch::new(color);
            swatch.set_round(round);
            swatch
        });
        now.add_css_class("st-now");
        let back = picker.sample(&before, names.before);
        back.add_css_class("st-before");
        let pair = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        pair.append(&back);
        pair.append(&now);
        let code = picker.code_field(names.code);
        let kind = gtk::Box::new(gtk::Orientation::Horizontal, 10);
        kind.append(&pair);
        kind.append(&picker.formats(names.format));
        let line = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        line.append(&crate::Field::new(&code));
        line.append(&picker.copies(names));

        picker.append(&colors);
        picker.append(&any);
        picker.append(&kind);
        picker.append(&line);
        picker.append(&problem);
        picker.imp().parts.get_or_init(|| imp::Parts {
            field,
            hue,
            alpha,
            code,
            now,
            before,
            ready: swatches,
            screen,
            problem,
        });
        picker.set_color(color);
        picker
    }

    fn ready_colors(&self, ready: &[(&str, Color)]) -> (gtk::Grid, Vec<Swatch>) {
        let colors = gtk::Grid::builder().column_homogeneous(true).build();
        colors.add_css_class("st-ready");
        let swatches: Vec<Swatch> = (0..)
            .zip(ready)
            .map(|(index, (name, color)): (u32, _)| {
                let swatch = Swatch::new(*color);
                let button = self.sample(&swatch, name);
                let place = |index: u32| i32::try_from(index).unwrap_or_default();
                colors.attach(
                    &button,
                    place(index % IN_LINE),
                    place(index / IN_LINE),
                    1,
                    1,
                );
                swatch
            })
            .collect();
        (colors, swatches)
    }

    /// The sliders for the hue, and for how opaque it is.
    fn sliders(&self, names: Names, has_alpha: bool) -> (Shade, Option<Shade>) {
        let hue = Shade::new(names.hue, 360.0);
        if let Some(scale) = hue.scale() {
            scale.connect_value_changed(glib::clone!(
                #[weak(rename_to = picker)]
                self,
                move |scale| {
                    let color = Hsv {
                        hue: scale.value(),
                        ..picker.imp().color.get()
                    };
                    picker.change(color, None, By::Pointer);
                }
            ));
        }
        let alpha = has_alpha.then(|| Shade::new(names.opacity, 255.0));
        if let Some(scale) = alpha.as_ref().and_then(Shade::scale) {
            scale.connect_value_changed(glib::clone!(
                #[weak(rename_to = picker)]
                self,
                move |scale| {
                    #[expect(
                        clippy::cast_possible_truncation,
                        clippy::cast_sign_loss,
                        reason = "a slider from 0 to 255"
                    )]
                    let alpha = scale.value().round() as u8;
                    picker.change(picker.imp().color.get(), Some(alpha), By::Pointer);
                }
            ));
        }
        (hue, alpha)
    }

    /// A button that picks the color `swatch` shows then.
    fn sample(&self, swatch: &Swatch, name: &str) -> gtk::Button {
        let button = gtk::Button::builder().child(swatch).build();
        button.add_css_class("st-sample");
        button.set_tooltip_text(Some(name));
        button.update_property(&[gtk::accessible::Property::Label(name)]);
        button.connect_clicked(glib::clone!(
            #[weak(rename_to = picker)]
            self,
            #[weak]
            swatch,
            move |_| {
                let color = swatch.shows();
                let imp = picker.imp();
                let alpha = color.alpha().unwrap_or(imp.alpha.get());
                let hsv = Hsv::of(color, imp.color.get());
                picker.change(hsv, Some(alpha), By::Click);
            }
        ));
        button
    }

    /// A button that copies the code as it is written.
    fn copies(&self, names: Names) -> gtk::Button {
        let copy = copy_button(
            copy_button::Names {
                copy: names.copy.to_owned(),
                copied: names.copied.to_owned(),
            },
            glib::clone!(
                #[weak(rename_to = picker)]
                self,
                move |button| button.clipboard().set_text(&picker.code())
            ),
        );
        copy.set_valign(gtk::Align::Center);
        copy
    }

    /// The choice between the ways to write the code.
    fn formats(&self, name: &str) -> Segments {
        let formats = Segments::new(&Format::ALL.map(Format::name));
        formats.set_halign(gtk::Align::Fill);
        formats.set_hexpand(true);
        formats.set_valign(gtk::Align::Center);
        formats.update_property(&[gtk::accessible::Property::Label(name)]);
        formats.connect_picked(glib::clone!(
            #[weak(rename_to = picker)]
            self,
            move |_, index| {
                let index = usize::try_from(index).unwrap_or_default();
                let format = Format::ALL.get(index).copied().unwrap_or_default();
                picker.imp().format.set(format);
                picker.show_code();
                for tell in picker.imp().rewritten.borrow().iter() {
                    tell();
                }
            }
        ));
        formats
    }

    /// The code of the color, as it is written now.
    pub fn code(&self) -> String {
        self.imp().format.get().write(self.color())
    }

    /// Offers to pick a color from the screen, which `pick` does: it calls what it is given with
    /// the color, with nothing if the user changed their mind, or with why it can't.
    pub fn set_from_screen(&self, pick: impl Fn(FromScreen) + 'static) {
        let Some(parts) = self.imp().parts.get() else {
            return;
        };
        parts.screen.set_visible(true);
        parts.screen.connect_clicked(glib::clone!(
            #[weak(rename_to = picker)]
            self,
            move |_| {
                // It would be in the way.
                let popover = picker.ancestor(gtk::Popover::static_type());
                let popover = popover.and_downcast::<gtk::Popover>();
                if let Some(popover) = &popover {
                    popover.popdown();
                }
                let picker = picker.downgrade();
                pick(Box::new(move |answer| {
                    let Some(picker) = picker.upgrade() else {
                        return;
                    };
                    if let Some(popover) = &popover {
                        picker.imp().reopens.set(true);
                        popover.popup();
                        picker.imp().reopens.set(false);
                    }
                    picker.take(answer);
                }));
            }
        ));
    }

    fn take(&self, answer: Result<Option<Color>, String>) {
        let imp = self.imp();
        let Some(parts) = imp.parts.get() else {
            return;
        };
        parts.problem.set_open(false);
        match answer {
            Ok(Some(color)) => {
                self.change(Hsv::of(color, imp.color.get()), None, By::Click);
            }
            Ok(None) => {}
            Err(why) => parts.problem.say(Kind::Error, &why),
        }
    }

    /// The field with the code. What is no color leaves the color as it is.
    fn code_field(&self, name: &str) -> gtk::Entry {
        let code = gtk::Entry::builder()
            .width_chars(12)
            .max_width_chars(12)
            .hexpand(true)
            .build();
        code.add_css_class("st-code");
        code.update_property(&[gtk::accessible::Property::Label(name)]);
        code.connect_changed(glib::clone!(
            #[weak(rename_to = picker)]
            self,
            move |code| {
                if picker.imp().shows.get() {
                    return;
                }
                let color = picker.imp().format.get().read(&code.text());
                if let Some(color) = color {
                    let imp = picker.imp();
                    let alpha = color.alpha().unwrap_or(u8::MAX);
                    picker.change(Hsv::of(color, imp.color.get()), Some(alpha), By::Code);
                    code.remove_css_class("error");
                } else {
                    code.add_css_class("error");
                }
                code.update_state(&[gtk::accessible::State::Invalid(if color.is_some() {
                    gtk::AccessibleInvalidState::False
                } else {
                    gtk::AccessibleInvalidState::True
                })]);
            }
        ));
        // Once it is left, it says the color again, in full.
        let focus = gtk::EventControllerFocus::new();
        focus.connect_leave(glib::clone!(
            #[weak(rename_to = picker)]
            self,
            move |_| picker.show_code()
        ));
        code.add_controller(focus);
        code.connect_activate(glib::clone!(
            #[weak(rename_to = picker)]
            self,
            move |_| picker.show_code()
        ));
        code
    }

    /// The color that is picked.
    pub fn color(&self) -> Color {
        let imp = self.imp();
        let color = imp.color.get().color();
        if imp.parts.get().is_some_and(|parts| parts.alpha.is_none()) {
            return color;
        }
        let [red, green, blue] = color.channels();
        Color::rgba(red, green, blue, imp.alpha.get())
    }

    /// Shows `color`, also as the one from before, and tells nobody.
    pub fn set_color(&self, color: Color) {
        let imp = self.imp();
        imp.color.set(Hsv::of(color, imp.color.get()));
        imp.alpha.set(color.alpha().unwrap_or(u8::MAX));
        self.show(By::Click);
        self.keep();
        for shown in imp.shown.borrow().iter() {
            shown();
        }
    }

    /// Makes the color it has now the one from before.
    pub fn keep(&self) {
        if let Some(parts) = self.imp().parts.get() {
            parts.before.set_color(self.color());
        }
    }

    /// Calls `changed` with each color the user picks.
    pub fn connect_changed(&self, changed: impl Fn(Color) + 'static) {
        self.imp().changed.borrow_mut().push(Box::new(changed));
    }

    fn change(&self, color: Hsv, alpha: Option<u8>, by: By) {
        let imp = self.imp();
        if imp.shows.get() {
            return;
        }
        let old = self.color();
        imp.color.set(color);
        imp.alpha.set(alpha.unwrap_or(imp.alpha.get()));
        self.show(by);
        let new = self.color();
        if new != old {
            for changed in imp.changed.borrow().iter() {
                changed(new);
            }
        }
    }

    fn show(&self, by: By) {
        let imp = self.imp();
        let Some(parts) = imp.parts.get() else {
            return;
        };
        let (hsv, color) = (imp.color.get(), self.color());
        let was_showing = imp.shows.replace(true);
        parts.field.show(hsv, by != By::Pointer);
        if let Some(scale) = parts.hue.scale() {
            scale.set_value(hsv.hue);
        }
        if let Some(alpha) = &parts.alpha {
            alpha.fade_to(color);
            if let Some(scale) = alpha.scale() {
                scale.set_value(f64::from(imp.alpha.get()));
            }
        }
        parts.now.set_color(color);
        for swatch in &parts.ready {
            swatch.set_picked(swatch.shows().opaque() == color.opaque());
        }
        imp.shows.set(was_showing);
        if by != By::Code {
            self.show_code();
        }
    }

    fn show_code(&self) {
        let imp = self.imp();
        if let Some(parts) = imp.parts.get() {
            let was_showing = imp.shows.replace(true);
            parts.code.set_text(&self.code());
            parts.code.remove_css_class("error");
            let valid = gtk::accessible::State::Invalid(gtk::AccessibleInvalidState::False);
            parts.code.update_state(&[valid]);
            imp.shows.set(was_showing);
        }
    }
}

/// A button that shows the color of `picker` and opens it below. In CSS it is `.st-color-button`.
pub fn color_button(picker: &ColorPicker, name: &str) -> gtk::MenuButton {
    let swatch = Swatch::new(picker.color());
    let code = Swap::default();
    code.show_text(&picker.code(), None, Way::Cut);
    let content = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    content.append(&swatch);
    content.append(&code);
    let popover = gtk::Popover::builder()
        .child(picker)
        .has_arrow(false)
        .build();
    // The button gets wider with a longer text, but its end stays where it is.
    code.keep_still(&popover);
    appear(&popover);
    let button = gtk::MenuButton::builder()
        .child(&content)
        .popover(&popover)
        .build();
    button.add_css_class("st-color-button");
    button.update_property(&[gtk::accessible::Property::Label(name)]);
    // What it was when it opened is the color from before.
    let was_open = Rc::new(Cell::new(false));
    popover.connect_visible_notify(glib::clone!(
        #[weak]
        picker,
        #[weak]
        code,
        move |popover| {
            code.hold(popover.is_visible());
            let opens = popover.is_visible() && !was_open.replace(popover.is_visible());
            if opens && !picker.imp().reopens.get() {
                picker.keep();
            }
            was_open.set(popover.is_visible());
        }
    ));
    picker.connect_changed(glib::clone!(
        #[weak]
        swatch,
        #[weak]
        code,
        #[weak]
        picker,
        move |color| {
            swatch.set_color(color);
            code.show_text(&picker.code(), None, Way::Cut);
        }
    ));
    let shown = glib::clone!(
        #[weak]
        picker,
        #[weak]
        swatch,
        #[weak]
        code,
        move || {
            swatch.set_color(picker.color());
            code.show_text(&picker.code(), None, Way::Cut);
        }
    );
    picker.imp().shown.borrow_mut().push(Box::new(shown));
    let rewritten = glib::clone!(
        #[weak]
        picker,
        #[weak]
        code,
        move || {
            // As wide as the shorter code, if it is one.
            code.hold(false);
            code.show_text(&picker.code(), None, Way::Fade);
            code.hold(true);
        }
    );
    picker
        .imp()
        .rewritten
        .borrow_mut()
        .push(Box::new(rewritten));
    button
}
