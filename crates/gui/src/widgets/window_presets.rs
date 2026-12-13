// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The color presets at the top of the Windows page: a button per palette with a small drawing
//! of a focused and an unfocused window in its colors, and its name. A click sets every color of
//! the window states and of the focused tab title at once; a note offers _Undo_, which puts the
//! colors from before it back. The button of the preset whose colors are in effect is checked;
//! once a single color changes, none is. The app's accent follows the focused border as always.
//!
//! _Create Your Own…_ opens the dialog that creates a theme ([`Apply::create`]). The theme is the
//! first button from then on, and a click on it colors the windows and the apps.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use gtk::glib;
use gtk::prelude::*;
use sway_things_core::command::Color;
use sway_things_core::look::theme::{self, Palette};
use sway_things_core::registry::look::{
    GTK_THEME, THEME_ACCENT, THEME_BACKGROUND, THEME_COLORS, THEME_CORNERS, THEME_SECOND,
    THEME_TEXT,
};
use sway_things_core::registry::windows::presets::{self, PRESETS, Preset};
use sway_things_core::registry::{Registry, Value};

use super::look_theme::{Apply, windows_locked};
use crate::i18n::{Msg, msg, tr, trf};
use crate::model::Model;

/// Said once a preset is applied.
const APPLIED: Msg = msg!("Applied the colors of “{preset}” to the windows");

/// The settings of the user's own colors, besides the ones of the windows.
const THEME: [&str; 7] = [
    GTK_THEME,
    THEME_ACCENT,
    THEME_BACKGROUND,
    THEME_COLORS,
    THEME_CORNERS,
    THEME_SECOND,
    THEME_TEXT,
];

/// The buttons, following the colors in effect.
#[derive(Debug, Clone)]
pub struct WindowPresets {
    root: gtk::Box,
}

impl WindowPresets {
    /// The buttons, applied through `model`.
    pub fn new(model: &Model) -> Self {
        let root = gtk::Box::new(gtk::Orientation::Vertical, 8);
        root.add_css_class("st-window-presets");
        let hint = gtk::Label::new(Some(tr(msg!(
            "Set every window color below at once, or create colors for the windows and the apps"
        ))));
        crate::widgets::text::wrap(&hint);
        hint.add_css_class(crate::style::DIM);
        root.append(&hint);
        let flow = gtk::FlowBox::new();
        flow.set_selection_mode(gtk::SelectionMode::None);
        flow.set_homogeneous(true);
        flow.set_min_children_per_line(2);
        flow.set_max_children_per_line(5);
        flow.set_column_spacing(8);
        flow.set_row_spacing(8);
        flow.update_property(&[gtk::accessible::Property::Label(tr(msg!("Color presets")))]);
        root.append(&flow);
        let apply = Apply::new(model);
        let own = Own::new(model, &apply);
        flow.append(&own.child);
        let create = gtk::Button::with_label(tr(msg!("Create Your Own…")));
        create.set_halign(gtk::Align::Start);
        create.connect_clicked(glib::clone!(
            #[weak]
            model,
            #[strong]
            apply,
            move |button| {
                if let Some(state) = model.state() {
                    let current = Palette::own(&state).unwrap_or_else(|| Palette::of(&state));
                    apply.create(button, &model, &current);
                }
            }
        ));
        root.append(&create);
        root.append(apply.note());
        let buttons: Vec<(&'static Preset, gtk::Button)> = PRESETS
            .iter()
            .map(|preset| {
                let button = button(
                    tr(preset.title),
                    tr(msg!("Sets every window color to this palette")),
                    &Rc::new(Cell::new(preset.swatches())),
                );
                button.set_tooltip_text(Some(preset.source.url()));
                let child = gtk::FlowBoxChild::new();
                child.set_focusable(false);
                child.set_child(Some(&button));
                flow.append(&child);
                button.connect_clicked(glib::clone!(
                    #[weak]
                    model,
                    #[strong]
                    apply,
                    move |_| {
                        let done = trf(APPLIED, &[("preset", &tr(preset.title))]);
                        apply.settings(&model, preset.values(), &done);
                    }
                ));
                (preset, button)
            })
            .collect();
        let update = move |model: &Model| {
            let current = presets::in_use(|key| value(model, key)).map(|preset| preset.id);
            for (preset, button) in &buttons {
                select(button, current == Some(preset.id));
            }
            own.update(model);
            let locked = windows_locked(model);
            flow.set_sensitive(locked.is_none());
            flow.set_tooltip_text(locked.as_deref());
        };
        update(model);
        let weak = root.downgrade();
        let handler = RefCell::new(Some(model.connect_changed_reading(
            presets::keys().chain(THEME).collect(),
            move |model| {
                if weak.upgrade().is_some() {
                    update(model);
                }
            },
        )));
        root.connect_destroy(glib::clone!(
            #[weak]
            model,
            move |_| {
                if let Some(handler) = handler.take() {
                    model.disconnect(handler);
                }
            }
        ));
        Self { root }
    }

    /// The widget to show.
    pub fn widget(&self) -> &gtk::Box {
        &self.root
    }
}

/// The value of `key` in effect.
fn value(model: &Model, key: &'static str) -> Option<Value> {
    let setting = Registry::builtin().get(key)?;
    model.view(setting, None).map(|view| view.value)
}

/// The button of the user's own colors, which shows once there are any.
#[derive(Debug, Clone)]
struct Own {
    child: gtk::FlowBoxChild,
    button: gtk::Button,
    swatches: Rc<Cell<[Color; 4]>>,
}

impl Own {
    /// The button, which colors the windows and the apps through `apply`.
    fn new(model: &Model, apply: &Apply) -> Self {
        let swatches = Rc::new(Cell::new([Color::rgb(0, 0, 0); 4]));
        let about = tr(msg!("Colors the windows and the apps"));
        let button = button(tr(msg!("Your Colors")), about, &swatches);
        button.set_tooltip_text(Some(about));
        button.add_css_class("st-own-preset");
        button.connect_clicked(glib::clone!(
            #[weak]
            model,
            #[strong]
            apply,
            move |_| {
                if let Some(palette) = model.state().as_ref().and_then(Palette::own) {
                    apply.theme(&model, &palette, true, None);
                }
            }
        ));
        let child = gtk::FlowBoxChild::new();
        child.set_focusable(false);
        child.set_child(Some(&button));
        Self {
            child,
            button,
            swatches,
        }
    }

    /// Follows the colors in `model`. They are in use while the windows and the apps have them.
    fn update(&self, model: &Model) {
        let state = model.state();
        let palette = state.as_ref().and_then(Palette::own);
        self.child.set_visible(palette.is_some());
        let (Some(state), Some(palette)) = (state, palette) else {
            return;
        };
        if self.swatches.replace(palette.window_swatches()) != palette.window_swatches() {
            if let Some(drawing) = self.button.child().and_then(|child| child.first_child()) {
                drawing.queue_draw();
            }
        }
        let used = theme::is_on(&state)
            && Palette::of(&state) == palette
            && palette
                .windows()
                .into_iter()
                .all(|(key, color)| value(model, key) == Some(color));
        select(&self.button, used);
    }
}

/// Marks `button` as the preset in use, or not: an accent outline, a check, and the state for
/// screen readers.
fn select(button: &gtk::Button, used: bool) {
    if used {
        button.add_css_class("st-current");
    } else {
        button.remove_css_class("st-current");
    }
    if let Some(check) = button
        .child()
        .and_then(|content| content.last_child())
        .and_then(|heading| heading.last_child())
    {
        check.set_visible(used);
    }
    button.update_state(&[gtk::accessible::State::Pressed(if used {
        gtk::AccessibleTristate::True
    } else {
        gtk::AccessibleTristate::False
    })]);
}

/// The button of a preset: its drawing in `swatches`, its name and the check of the preset in use.
fn button(name: &str, about: &str, swatches: &Rc<Cell<[Color; 4]>>) -> gtk::Button {
    let title = gtk::Label::new(Some(name));
    title.set_xalign(0.0);
    title.set_hexpand(true);
    title.set_ellipsize(gtk::pango::EllipsizeMode::End);
    let check = gtk::Image::from_icon_name("object-select-symbolic");
    check.set_accessible_role(gtk::AccessibleRole::Presentation);
    check.set_visible(false);
    let heading = gtk::Box::new(gtk::Orientation::Horizontal, 4);
    heading.append(&title);
    heading.append(&check);
    let content = gtk::Box::new(gtk::Orientation::Vertical, 6);
    content.append(&drawing(swatches));
    content.append(&heading);
    let button = gtk::Button::new();
    button.add_css_class("st-window-preset");
    button.set_child(Some(&content));
    button.update_property(&[
        gtk::accessible::Property::Label(name),
        gtk::accessible::Property::Description(about),
    ]);
    button
}

/// `color` as cairo takes it.
fn rgb(color: Color) -> (f64, f64, f64) {
    let [red, green, blue] = color.channels();
    (
        f64::from(red) / 255.0,
        f64::from(green) / 255.0,
        f64::from(blue) / 255.0,
    )
}

/// A focused window in front of an unfocused one, in the colors `swatches` (the focused border,
/// title bar background and text, the unfocused title bar background).
fn drawing(swatches: &Rc<Cell<[Color; 4]>>) -> gtk::DrawingArea {
    let area = gtk::DrawingArea::builder()
        .content_width(96)
        .content_height(44)
        .hexpand(true)
        .accessible_role(gtk::AccessibleRole::Presentation)
        .build();
    let swatches = Rc::clone(swatches);
    area.set_draw_func(move |_, cr, width, height| {
        let [border, title, text, unfocused] = swatches.get().map(rgb);
        let (width, height) = (f64::from(width), f64::from(height));
        let half = width / 2.0;
        // The unfocused window on the right, only its title bar and a pale body.
        cr.set_source_rgb(unfocused.0, unfocused.1, unfocused.2);
        cr.rectangle(half, 0.0, half, height);
        crate::draw::done(cr.fill());
        // The focused window on the left: its border, its title bar, a line of its title.
        cr.set_source_rgb(border.0, border.1, border.2);
        cr.rectangle(0.0, 0.0, half, height);
        crate::draw::done(cr.fill());
        cr.set_source_rgb(title.0, title.1, title.2);
        cr.rectangle(2.0, 2.0, half - 4.0, 12.0);
        crate::draw::done(cr.fill());
        cr.set_source_rgb(text.0, text.1, text.2);
        cr.rectangle(6.0, 7.0, (half - 12.0) / 2.0, 2.0);
        crate::draw::done(cr.fill());
        // The window's content, neutral.
        cr.set_source_rgb(0.95, 0.95, 0.95);
        cr.rectangle(2.0, 16.0, half - 4.0, height - 18.0);
        crate::draw::done(cr.fill());
    });
    area
}
