// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Each control in every state, side by side.
//!
//! A state that needs a pointer or the keyboard is a style class here, as GTK takes the real state
//! away again: [`forced`] lets every rule for `:hover` count for `.is-hover` too.

use gtk::glib;
use gtk::prelude::*;
use sway_things_ui::number::{Names, number};
use sway_things_ui::{Check, Field, Password, Slider, Switch, WaitButton, choices};

/// The pseudo-classes of the stylesheets and the class that stands for each.
const FORCED: [(&str, &str); 4] = [
    (":hover", ".is-hover"),
    (":active", ".is-pressed"),
    (":focus-visible", ".is-focused"),
    (":focus-within", ".is-focused"),
];

/// A column of the table.
#[derive(Clone, Copy, PartialEq, Eq)]
enum State {
    Normal,
    Hover,
    Pressed,
    Focused,
    Disabled,
}

impl State {
    const ALL: [(Self, &str); 5] = [
        (Self::Normal, "Normal"),
        (Self::Hover, "Hover"),
        (Self::Pressed, "Pressed"),
        (Self::Focused, "Focus"),
        (Self::Disabled, "Disabled"),
    ];

    fn class(self) -> Option<&'static str> {
        match self {
            Self::Normal | Self::Disabled => None,
            Self::Hover => Some("is-hover"),
            Self::Pressed => Some("is-pressed"),
            Self::Focused => Some("is-focused"),
        }
    }
}

/// `css` with every selector that has one of the pseudo-classes of [`FORCED`] a second time, with
/// the class in its place. The rules keep their order and weight.
pub fn forced(css: &str) -> String {
    let mut out = String::new();
    let mut rest = css;
    while let Some(start) = rest.find("/*") {
        let (before, comment) = rest.split_at(start);
        out.push_str(&forced_rules(before));
        rest = comment.find("*/").map_or("", |end| &comment[end + 2..]);
    }
    out.push_str(&forced_rules(rest));
    out
}

fn forced_rules(css: &str) -> String {
    let mut out = String::new();
    for rule in css.split_inclusive('}') {
        let Some((selectors, body)) = rule.split_once('{') else {
            out.push_str(rule);
            continue;
        };
        out.push_str(selectors);
        for selector in selectors.split(',') {
            let class = FORCED
                .iter()
                .fold(selector.to_owned(), |text, (pseudo, class)| {
                    text.replace(pseudo, class)
                });
            if class != selector {
                out.push(',');
                out.push_str(&class);
            }
        }
        out.push('{');
        out.push_str(body);
    }
    out
}

/// Shows `control` in `state`.
fn put(control: &gtk::Widget, state: State) {
    if state == State::Disabled {
        control.set_sensitive(false);
    }
    let Some(class) = state.class() else {
        return;
    };
    control.add_css_class(class);
    // The pieces that have states of their own: the button of a drop-down, the handle of a slider,
    // the field and the buttons of a number and a password. Tab doesn't stop at the latter.
    let mut inside = control.first_child();
    while let Some(piece) = inside {
        if let Some(field) = piece.downcast_ref::<Field>() {
            field.hold(state == State::Focused);
            if let Some(child) = field.child() {
                child.add_css_class(class);
            }
        }
        let small = piece.has_css_class("st-step") || piece.has_css_class("st-eye");
        if ["slider", "entry", "spinbutton"].contains(&piece.css_name().as_str())
            || small && state != State::Focused
            || control.is::<gtk::DropDown>()
        {
            piece.add_css_class(class);
        }
        inside = match piece.css_name().as_str() {
            "scale" => piece.first_child(),
            "trough" => piece.last_child(),
            _ => piece.next_sibling(),
        };
    }
}

fn waits() -> glib::Propagation {
    glib::Propagation::Stop
}

/// A switch in one of its own states: off, on, and waiting on the way to either side.
fn switch(on: bool, waiting: bool) -> gtk::Widget {
    let switch = Switch::new();
    switch.set_state(on);
    if waiting {
        switch.connect_state_set(|_, _| waits());
        switch.set_active(!on);
    }
    switch.upcast()
}

fn button(label: &str, class: &str) -> gtk::Widget {
    let button = gtk::Button::with_label(label);
    if !class.is_empty() {
        button.add_css_class(class);
    }
    button.upcast()
}

fn check(on: bool, radio: bool) -> gtk::Widget {
    if !radio {
        let check = Check::new("Left");
        check.set_active(on);
        return check.upcast();
    }
    let check = gtk::CheckButton::with_label("Left");
    // A button of a group is a radio button. The other one isn't shown, but has to live.
    let other = gtk::CheckButton::new();
    check.set_group(Some(&other));
    check.connect_destroy(move |_| other.set_active(false));
    check.set_active(on);
    check.upcast()
}

fn slider() -> gtk::Widget {
    let scale = gtk::Scale::with_range(gtk::Orientation::Horizontal, 0.0, 1.0, 0.1);
    scale.set_value(0.6);
    scale.set_width_request(130);
    Slider::new(&scale, |value| format!("{value:.1}")).upcast()
}

fn entry(text: &str, class: &str) -> gtk::Widget {
    let entry = gtk::Entry::builder()
        .text(text)
        .placeholder_text("Empty")
        .width_chars(10)
        .max_width_chars(10)
        .build();
    if !class.is_empty() {
        entry.add_css_class(class);
    }
    entry.upcast()
}

fn tile(class: &str, picked: bool) -> gtk::Widget {
    let tile = gtk::ToggleButton::with_label(if class.is_empty() { "DP-4" } else { "Off" });
    tile.add_css_class("st-tile");
    if !class.is_empty() {
        tile.add_css_class(class);
    }
    tile.set_active(picked);
    tile.set_size_request(84, 52);
    tile.upcast()
}

/// Makes one control.
type Make = Box<dyn Fn() -> gtk::Widget>;

/// The controls, each with the states it doesn't have.
fn kinds() -> Vec<(&'static str, &'static [State], Make)> {
    const ALL: &[State] = &[];
    // While it waits it is always usable, to take the change back.
    const WAITS: &[State] = &[State::Disabled];
    // A click puts the cursor in it: that is its focus.
    const TEXT: &[State] = &[State::Pressed];
    vec![
        ("Switch, off", ALL, Box::new(|| switch(false, false))),
        ("Switch, on", ALL, Box::new(|| switch(true, false))),
        (
            "Switch, turning on",
            WAITS,
            Box::new(|| switch(false, true)),
        ),
        (
            "Switch, turning off",
            WAITS,
            Box::new(|| switch(true, true)),
        ),
        ("Button", ALL, Box::new(|| button("Identify", ""))),
        (
            "Main button",
            ALL,
            Box::new(|| button("Save", "suggested-action")),
        ),
        (
            "Removing button",
            ALL,
            Box::new(|| button("Remove", "destructive-action")),
        ),
        (
            "Icon button",
            ALL,
            Box::new(|| gtk::Button::from_icon_name("view-more-symbolic").upcast()),
        ),
        ("Quiet button", ALL, Box::new(|| button("Details", "flat"))),
        (
            "Button, waiting",
            WAITS,
            Box::new(|| {
                let button = WaitButton::new("Connect");
                button.begin();
                button.upcast()
            }),
        ),
        (
            "Drop-down",
            ALL,
            Box::new(|| {
                let modes = gtk::DropDown::from_strings(&["Adaptive", "Flat"]);
                choices(&modes);
                modes.upcast()
            }),
        ),
        ("Check box", ALL, Box::new(|| check(false, false))),
        ("Check box, on", ALL, Box::new(|| check(true, false))),
        ("Radio button", ALL, Box::new(|| check(false, true))),
        ("Radio button, on", ALL, Box::new(|| check(true, true))),
        (
            "Number",
            ALL,
            Box::new(|| {
                let field = gtk::SpinButton::with_range(0.0, 60.0, 1.0);
                field.set_value(12.0);
                let names = Names {
                    less: "Less",
                    more: "More",
                };
                number(&field, names).upcast()
            }),
        ),
        (
            "Password",
            ALL,
            Box::new(|| {
                let password = Password::new();
                password.entry().set_text("horse");
                password.upcast()
            }),
        ),
        ("Slider", ALL, Box::new(slider)),
        ("Text field", TEXT, Box::new(|| entry("thinkpad", ""))),
        ("Text field, empty", TEXT, Box::new(|| entry("", ""))),
        (
            "Text field, wrong",
            TEXT,
            Box::new(|| entry("think pad", "error")),
        ),
        ("Display", ALL, Box::new(|| tile("", false))),
        ("Display, picked", ALL, Box::new(|| tile("", true))),
        ("Display, off", ALL, Box::new(|| tile("off", false))),
    ]
}

/// The table of states.
pub fn states() -> gtk::Box {
    let grid = gtk::Grid::builder()
        .column_spacing(20)
        .row_spacing(16)
        .margin_start(28)
        .margin_end(28)
        .build();
    let dim = |text: &str| {
        let label = gtk::Label::new(Some(text));
        label.add_css_class("st-dim");
        label
    };
    for (column, (_, name)) in (1..).zip(State::ALL) {
        grid.attach(&dim(name), column, 0, 1, 1);
    }
    for (row, (name, without, make)) in (1..).zip(kinds()) {
        let label = gtk::Label::builder().label(name).xalign(0.0).build();
        grid.attach(&label, 0, row, 1, 1);
        for (column, (state, _)) in (1..).zip(State::ALL) {
            if without.contains(&state) {
                grid.attach(&dim("–"), column, row, 1, 1);
                continue;
            }
            let control = make();
            control.set_halign(gtk::Align::Center);
            control.set_valign(gtk::Align::Center);
            put(&control, state);
            grid.attach(&control, column, row, 1, 1);
        }
    }
    let title = gtk::Label::builder()
        .label("Every state")
        .xalign(0.0)
        .margin_start(28)
        .build();
    title.add_css_class("st-title");
    let column = gtk::Box::new(gtk::Orientation::Vertical, 20);
    column.set_margin_top(24);
    column.set_margin_bottom(32);
    column.append(&title);
    column.append(&grid);
    column
}

#[cfg(test)]
mod tests {
    use super::forced;

    #[test]
    fn a_rule_for_a_state_counts_for_its_class_too() {
        let css = "/* a, b:hover { */\n.x a:hover,\n.x b {\n  color: red;\n}\n.x c {}\n";
        assert_eq!(
            forced(css),
            "\n.x a:hover,\n.x b ,\n.x a.is-hover{\n  color: red;\n}\n.x c {}\n"
        );
    }
}
