// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The control of a row: which widget a value type gets, the number control with the mark
//! of its default, and how a value is shown in it.
use std::str::FromStr;

use gtk::glib;
use gtk::prelude::*;
use sway_things_core::command::Color;
use sway_things_core::registry::{Kind, Registry, Setting, Value};
use sway_things_ui::{Slider, Switch};

use super::{Control, DIRECTIVES_KEY, SLIDER_MINIMUM_WIDTH};
use crate::i18n::tr;
use crate::model::Model;

/// The control for the value type of `setting`, or `None` if it has none.
pub(super) fn control(setting: &'static Setting) -> Option<Control> {
    Some(match setting.kind() {
        Kind::Bool { .. } => Control::Toggle(Switch::new()),
        Kind::Integer { min, max, .. } => {
            #[expect(
                clippy::cast_precision_loss,
                reason = "the ranges of whole-number settings are far below 2^52"
            )]
            let range = (*min as f64, *max as f64);
            number_control(setting, range, true)?
        }
        Kind::Decimal { min, max, .. } => number_control(setting, (*min, *max), false)?,
        Kind::Choice { choices, .. } => {
            let labels: Vec<&str> = choices.iter().map(|choice| tr(choice.label)).collect();
            let dropdown = crate::widgets::fields::drop_down(&labels);
            dropdown.set_valign(gtk::Align::Center);
            Control::Choice {
                dropdown,
                ids: choices.iter().map(|choice| choice.id).collect(),
            }
        }
        Kind::Color { alpha, .. } => {
            let dialog = gtk::ColorDialog::new();
            dialog.set_with_alpha(*alpha);
            let button = gtk::ColorDialogButton::new(Some(dialog));
            button.set_valign(gtk::Align::Center);
            Control::Color(button)
        }
        Kind::Text { .. } if setting.font().is_some() => {
            let label = gtk::Label::new(None);
            label.set_ellipsize(gtk::pango::EllipsizeMode::End);
            label.set_max_width_chars(28);
            let button = gtk::Button::new();
            button.set_child(Some(&label));
            button.set_valign(gtk::Align::Center);
            Control::Font(button)
        }
        Kind::Text { .. } => {
            let entry = gtk::Entry::new();
            entry.set_width_chars(20);
            if let Some(placeholder) = setting.placeholder() {
                let placeholder = tr(placeholder);
                entry.set_placeholder_text(Some(placeholder));
                // The hint fits in full where there is room; on a narrow row the entry shrinks to
                // 20 characters and cuts it off.
                let width = i32::try_from(placeholder.chars().count()).unwrap_or(i32::MAX);
                entry.set_max_width_chars(width.max(20));
            }
            entry.set_valign(gtk::Align::Center);
            let field = crate::widgets::fields::framed(&entry);
            Control::Text { entry, field }
        }
        Kind::List { .. } => Control::None,
    })
}

/// How long a number control whose changes wait ([`SettingRow::defers`]) stays still before its
/// value is sent: clicks on its buttons in a row become one change.
pub(super) const COMMIT_DELAY: std::time::Duration = std::time::Duration::from_millis(600);

/// With more steps than this a pointer can't pick a value on a slider: a place on the map.
const MOST_STEPS: f64 = 10_000.0;

/// A slider over the slider range, with the setting's default marked, in which every value the
/// setting accepts can be typed. A range too fine for a slider gets a number field.
pub(super) fn number_control(
    setting: &Setting,
    (min, max): (f64, f64),
    whole: bool,
) -> Option<Control> {
    let range = setting.slider()?;
    let places = digits(range.step, whole);
    if (range.max - range.min) / range.step > MOST_STEPS {
        let spin = gtk::SpinButton::with_range(min, max, range.step);
        spin.set_digits(places);
        spin.set_width_chars(7);
        let field = crate::widgets::fields::boxed(&spin);
        field.set_valign(gtk::Align::Center);
        return Some(Control::Field { spin, field, whole });
    }
    #[expect(
        clippy::cast_precision_loss,
        reason = "the ranges of whole-number settings are far below 2^52"
    )]
    let default = match setting.default_value() {
        Value::Integer(number) => Some(number as f64),
        Value::Decimal(number) => Some(number),
        _ => None,
    };
    let slider = Slider::over((range.min, range.max), range.step, move |value| {
        shown(value, places)
    });
    slider.set_limits(min, max);
    slider.set_mark(default.filter(|default| (range.min..=range.max).contains(default)));
    // At its minimum on a narrow row; the row lets it grow to `SLIDER_WIDTH` when there is room.
    slider.set_size_request(SLIDER_MINIMUM_WIDTH, -1);
    slider.set_hexpand(true);
    slider.set_valign(gtk::Align::Center);
    Some(Control::Number { slider, whole })
}

/// `value` with `places` decimal places, or with up to four if it was typed more exactly.
fn shown(value: f64, places: u32) -> String {
    let places = usize::try_from(places).unwrap_or(0);
    (places..=4)
        .map(|places| format!("{value:.places$}"))
        .find(|text| {
            text.parse::<f64>()
                .is_ok_and(|shown| (shown - value).abs() < 5e-5)
        })
        .unwrap_or_else(|| format!("{value:.4}"))
}

/// The decimal places for numbers in steps of `step`.
pub(super) fn digits(step: f64, whole: bool) -> u32 {
    if whole {
        return 0;
    }
    (0..4)
        .find(|places| {
            let scaled = step * 10f64.powi(*places);
            (scaled - scaled.round()).abs() < 1e-9
        })
        .and_then(|places| u32::try_from(places).ok())
        .unwrap_or(4)
}

/// The number value of a control position.
pub(super) fn number(value: f64, whole: bool) -> Value {
    if whole {
        #[expect(
            clippy::cast_possible_truncation,
            reason = "the control's range is that of the setting, far within i64"
        )]
        Value::Integer(value.round() as i64)
    } else {
        // The slider moves in binary fractions; the stored value is what the field shows.
        Value::Decimal((value * 1e4).round() / 1e4)
    }
}

fn show_number(control: &Control, value: f64) {
    match control {
        Control::Number { slider, .. } => slider.show(value),
        Control::Field { spin, .. } => spin.set_value(value),
        _ => {}
    }
}

/// Puts `value` into the control.
pub(super) fn show_value(control: &Control, setting: &Setting, value: &Value) {
    match (control, value) {
        (Control::Toggle(switch), Value::Bool(on)) => {
            switch.set_state(*on);
        }
        (Control::Number { .. } | Control::Field { .. }, Value::Integer(number)) => {
            #[expect(
                clippy::cast_precision_loss,
                reason = "the ranges of whole-number settings are far below 2^52"
            )]
            let number = *number as f64;
            show_number(control, number);
        }
        (Control::Number { .. } | Control::Field { .. }, Value::Decimal(number)) => {
            show_number(control, *number);
        }
        (Control::Choice { dropdown, ids }, Value::Choice(id)) => {
            if let Some(index) = ids.iter().position(|known| known == id) {
                if let Ok(index) = u32::try_from(index) {
                    dropdown.set_selected(index);
                }
            }
        }
        (Control::Color(button), Value::Color(color)) => {
            if let Ok(rgba) = gtk::gdk::RGBA::parse(color.to_string()) {
                button.set_rgba(&rgba);
            }
        }
        (Control::Font(button), Value::Text(text)) => {
            if let Some(label) = button.child().and_downcast::<gtk::Label>() {
                if label.text() != *text {
                    label.set_text(text);
                    // In the font itself, at the size of the label: the size is in the text.
                    let mut font = gtk::pango::FontDescription::from_string(text);
                    font.unset_fields(gtk::pango::FontMask::SIZE);
                    let attributes = gtk::pango::AttrList::new();
                    attributes.insert(gtk::pango::AttrFontDesc::new(&font));
                    label.set_attributes(Some(&attributes));
                }
            }
        }
        (Control::Text { entry, .. }, Value::Text(text)) => {
            if entry.text() != *text {
                entry.set_text(text);
                // GTK's GPU renderers can leave a few pixels of a longer text before (seen with a
                // position after picking another display): the whole field is drawn again.
                entry.queue_draw();
                if let Some(inner) = entry.first_child() {
                    inner.queue_draw();
                }
            }
        }
        (
            Control::Pick {
                dropdown,
                labels,
                values,
            },
            Value::Text(_) | Value::Integer(_),
        ) => {
            let text = &match value {
                Value::Text(text) => text.clone(),
                other => other.to_string(),
            };
            let known = values.borrow().iter().position(|value| value == text);
            let index = known.unwrap_or_else(|| {
                // A value typed by hand: shown by its name.
                labels.append(text);
                values.borrow_mut().push(text.clone());
                values.borrow().len() - 1
            });
            if let Ok(index) = u32::try_from(index) {
                dropdown.set_selected(index);
            }
        }
        (Control::None, _) => {}
        _ => glib::g_warning!(
            "sway-things",
            "{}: value {value:?} doesn't fit its row",
            setting.key()
        ),
    }
}

/// The color of `rgba`, with an alpha only if it isn't opaque.
pub(super) fn color(rgba: &gtk::gdk::RGBA) -> Option<Color> {
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "the channel is clamped to 0 ..= 255 first"
    )]
    let channel = |value: f32| (value.clamp(0.0, 1.0) * 255.0).round() as u8;
    let (red, green, blue, alpha) = (
        channel(rgba.red()),
        channel(rgba.green()),
        channel(rgba.blue()),
        channel(rgba.alpha()),
    );
    let text = if alpha == 0xff {
        format!("#{red:02x}{green:02x}{blue:02x}")
    } else {
        format!("#{red:02x}{green:02x}{blue:02x}{alpha:02x}")
    };
    Color::from_str(&text).ok()
}

/// Whether rows show the line of the sway config, as the preference `app.show_directives` says.
pub(in crate::widgets) fn shows_directives(model: &Model) -> bool {
    Registry::builtin()
        .get(DIRECTIVES_KEY)
        .and_then(|setting| model.view(setting, None))
        .is_some_and(|view| view.value == Value::Bool(true))
}

#[cfg(test)]
mod tests {
    use super::{digits, number, shown};
    use sway_things_core::registry::Value;

    #[test]
    fn decimal_places_follow_the_step() {
        assert_eq!(digits(1.0, true), 0);
        assert_eq!(digits(0.05, false), 2);
        assert_eq!(digits(0.5, false), 1);
        assert_eq!(digits(0.02, false), 2);
        assert_eq!(digits(1.0, false), 0);
    }

    #[test]
    fn a_number_shows_what_was_typed() {
        assert_eq!(shown(30.0, 0), "30");
        assert_eq!(shown(0.3, 2), "0.30");
        assert_eq!(shown(0.337, 2), "0.337");
        assert_eq!(shown(-0.2, 1), "-0.2");
    }

    #[test]
    fn control_positions_become_values() {
        assert_eq!(number(599.6, true), Value::Integer(600));
        assert_eq!(number(0.300_000_000_4, false), Value::Decimal(0.3));
    }
}
