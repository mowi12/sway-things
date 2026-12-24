// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The tools that say what the gallery shows: what the desktop asks for, and how the made-up system
//! answers. They keep their own colors and sizes, so they stay where they are.

use std::rc::Rc;

use gtk::gdk;
use gtk::prelude::*;
use sway_things_core::command::Color;

use super::{Answer, Stage};

/// Buttons of which one is down. `picked` hears which.
pub fn choice(names: &[&str], first: usize, picked: impl Fn(usize) + 'static) -> gtk::Box {
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 4);
    let picked = Rc::new(picked);
    let mut group: Option<gtk::ToggleButton> = None;
    for (index, name) in names.iter().enumerate() {
        let button = gtk::ToggleButton::with_label(name);
        button.set_group(group.as_ref());
        button.set_active(index == first);
        let picked = Rc::clone(&picked);
        button.connect_toggled(move |button| {
            if button.is_active() {
                picked(index);
            }
        });
        row.append(&button);
        group.get_or_insert(button);
    }
    row
}

pub fn titled(title: &str, control: &impl IsA<gtk::Widget>) -> gtk::Box {
    let part = gtk::Box::new(gtk::Orientation::Vertical, 4);
    let label = gtk::Label::builder().label(title).xalign(0.0).build();
    label.add_css_class("tools-dim");
    part.append(&label);
    part.append(control);
    part
}

/// A color GTK picked, without its alpha.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "the channel is clamped to 0..=255 first"
)]
fn color(rgba: gdk::RGBA) -> Color {
    let byte = |channel: f32| (channel.clamp(0.0, 1.0) * 255.0).round() as u8;
    Color::rgb(byte(rgba.red()), byte(rgba.green()), byte(rgba.blue()))
}

fn accents(stage: &Rc<Stage>) -> gtk::Box {
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 4);
    let picker =
        gtk::ColorDialogButton::new(Some(gtk::ColorDialog::builder().with_alpha(false).build()));
    picker.set_rgba(&gdk::RGBA::new(0.157, 0.333, 0.467, 1.0));
    picker.connect_rgba_notify({
        let stage = Rc::clone(stage);
        move |picker| stage.change(|wishes| wishes.accent = color(picker.rgba()))
    });
    for (name, rgba) in [
        ("sway", (0.157, 0.333, 0.467)),
        ("Ours", (0.165, 0.435, 0.753)),
        ("Orange", (1.0, 0.541, 0.239)),
        ("Green", (0.18, 0.55, 0.36)),
        ("Gray", (0.5, 0.5, 0.5)),
    ] {
        let button = gtk::Button::with_label(name);
        let picker = picker.clone();
        button.connect_clicked(move |_| {
            picker.set_rgba(&gdk::RGBA::new(rgba.0, rgba.1, rgba.2, 1.0));
        });
        row.append(&button);
    }
    row.append(&picker);
    row
}

/// Sets the direction of `widget` and of everything in it.
fn direct(widget: &gtk::Widget, direction: gtk::TextDirection) {
    widget.set_direction(direction);
    let mut child = widget.first_child();
    while let Some(widget) = child {
        direct(&widget, direction);
        child = widget.next_sibling();
    }
}

fn text_size(stage: &Rc<Stage>) -> gtk::Box {
    let stage = Rc::clone(stage);
    choice(&["100 %", "125 %", "200 %"], 0, move |index| {
        let percent = [100, 125, 200].get(index).copied().unwrap_or(100);
        stage.text_size.set(percent);
        stage.refresh();
    })
}

fn direction(stage: &Rc<Stage>) -> gtk::Box {
    let stage = Rc::clone(stage);
    choice(&["Left to right", "Right to left"], 0, move |index| {
        let direction = if index == 1 {
            gtk::TextDirection::Rtl
        } else {
            gtk::TextDirection::Ltr
        };
        direct(stage.shown.upcast_ref(), direction);
    })
}

/// The controls for what is shown, one below the other.
pub fn preview(stage: &Rc<Stage>) -> gtk::Box {
    let column = gtk::Box::new(gtk::Orientation::Vertical, 10);
    let add = |title: &str, control: gtk::Box| column.append(&titled(title, &control));
    let of = |stage: &Rc<Stage>| Rc::clone(stage);
    add(
        "The system answers",
        choice(&["At once", "Slowly", "With an error"], 1, {
            let stage = of(stage);
            move |index| {
                let answers = [Answer::Instant, Answer::Slow, Answer::Fails];
                stage
                    .answer
                    .set(answers.get(index).copied().unwrap_or(Answer::Slow));
            }
        }),
    );
    add(
        "Scheme",
        choice(&["Light", "Dark"], 1, {
            let stage = of(stage);
            move |index| stage.change(|wishes| wishes.dark = index == 1)
        }),
    );
    add(
        "Contrast",
        choice(&["Normal", "High"], 0, {
            let stage = of(stage);
            move |index| stage.change(|wishes| wishes.high_contrast = index == 1)
        }),
    );
    add("Accent", accents(stage));
    add(
        "Animations",
        choice(&["On", "Slow motion", "Off"], 0, {
            let stage = of(stage);
            move |index| {
                stage.slow_motion.set(index == 1);
                if let Some(settings) = gtk::Settings::default() {
                    settings.set_gtk_enable_animations(index != 2);
                }
                // The durations in the stylesheet change too.
                stage.refresh();
            }
        }),
    );
    add("Text size", text_size(stage));
    add("Direction", direction(stage));
    column
}
