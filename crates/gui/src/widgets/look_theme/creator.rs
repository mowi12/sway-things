// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The dialog of _Create Theme…_: one main color, how the second one goes with it, and four
//! choices about the windows. Beside them, real widgets and every shade show the theme as it
//! will be ([`Recipe`]). Nothing changes before _Use Theme_.

use std::rc::Rc;

use gtk::glib;
use gtk::prelude::*;
use sway_things_core::command::Color;
use sway_things_core::look::theme::Palette;
use sway_things_core::look::theme::scheme::{Contrast, Harmony, Recipe};

use crate::i18n::{Msg, msg, tr};
use crate::style;
use crate::widgets::bar::dialog::window;
use crate::widgets::bar::mimic::provider_for;
use crate::widgets::bar::preview::fresh_class;
use crate::widgets::dialog::{self, Width};

/// What the second color can be, in the order of [`Form::recipe`].
const HARMONIES: [Msg; 5] = [
    msg!("Same as the main color"),
    msg!("Related"),
    msg!("Lively"),
    msg!("Opposite"),
    msg!("Your own color"),
];
/// The colors in the strip below the preview.
const SHADES: [&str; 14] = [
    "background",
    "surface",
    "raised",
    "hover",
    "pressed",
    "line",
    "edge",
    "dim",
    "text",
    "accent",
    "second",
    "error",
    "warning",
    "success",
];

/// The dialog's controls.
struct Form {
    main: gtk::ColorDialogButton,
    harmony: gtk::DropDown,
    own: gtk::ColorDialogButton,
    style: gtk::DropDown,
    tint: gtk::Scale,
    contrast: gtk::DropDown,
    corners: gtk::Scale,
    provider: gtk::CssProvider,
    /// The class of the preview.
    class: String,
}

/// Opens the dialog over the window of `from`, starting with the colors of `current`. `done` gets
/// the new theme.
pub fn open(from: &gtk::Button, current: &Palette, done: impl Fn(Palette) + 'static) {
    let title = tr(msg!("Create a Theme"));
    let window = window(from.upcast_ref(), title, Width::ExtraLarge.pixels(), -1);
    window.add_css_class("st-theme-creator");
    let form = Rc::new(Form::new(&window, current));
    form.refresh();
    form.connect();

    let content = dialog::content();
    content.append(&dialog::heading(title));
    let columns = gtk::Box::new(gtk::Orientation::Horizontal, 24);
    columns.append(&form.controls());
    columns.append(&preview(&form.class));
    content.append(&columns);

    let cancel = gtk::Button::with_label(tr(msg!("Cancel")));
    cancel.connect_clicked(glib::clone!(
        #[weak]
        window,
        move |_| window.close()
    ));
    let create = gtk::Button::with_label(tr(msg!("Use Theme")));
    create.add_css_class("suggested-action");
    // The button keeps the form, and goes with the window.
    create.connect_clicked(glib::clone!(
        #[weak]
        window,
        #[strong]
        form,
        move |_| {
            done(form.recipe().palette());
            window.close();
        }
    ));
    let buttons = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    buttons.set_halign(gtk::Align::End);
    buttons.append(&cancel);
    buttons.append(&create);
    content.append(&buttons);
    window.set_child(Some(&content));
    window.set_default_widget(Some(&create));
    window.present();
}

impl Form {
    fn new(window: &gtk::Window, current: &Palette) -> Self {
        let choice = |labels: &[Msg]| {
            let labels: Vec<&str> = labels.iter().map(|label| tr(*label)).collect();
            gtk::DropDown::from_strings(&labels)
        };
        let scale = |most: f64, step: f64, value: f64| {
            let scale = gtk::Scale::with_range(gtk::Orientation::Horizontal, 0.0, most, step);
            scale.set_value(value);
            scale.set_width_request(150);
            scale
        };
        let same = current.second == current.accent;
        let form = Self {
            main: color_button(current.accent),
            harmony: choice(&HARMONIES),
            own: color_button(current.second),
            style: choice(&[msg!("Dark"), msg!("Light")]),
            tint: scale(100.0, 5.0, 40.0),
            contrast: choice(&[msg!("Soft"), msg!("Normal"), msg!("Strong")]),
            #[expect(
                clippy::cast_precision_loss,
                reason = "the radius is a small number of pixels"
            )]
            corners: scale(16.0, 1.0, current.corners as f64),
            provider: provider_for(window),
            class: fresh_class("st-theme-preview"),
        };
        form.harmony.set_selected(if same { 0 } else { 4 });
        form.style.set_selected(u32::from(!current.is_dark()));
        form.contrast.set_selected(1);
        form
    }

    /// What the controls say.
    fn recipe(&self) -> Recipe {
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "the scales go from 0 to 100 and to 16"
        )]
        let (tint, corners) = (
            self.tint.value().round() as u32,
            self.corners.value().round() as i64,
        );
        Recipe {
            main: color_of(&self.main),
            harmony: match self.harmony.selected() {
                1 => Harmony::Neighbor,
                2 => Harmony::Third,
                3 => Harmony::Opposite,
                4 => Harmony::Own(color_of(&self.own)),
                _ => Harmony::Same,
            },
            dark: self.style.selected() == 0,
            tint,
            contrast: match self.contrast.selected() {
                0 => Contrast::Soft,
                2 => Contrast::Strong,
                _ => Contrast::Normal,
            },
            corners,
        }
    }

    /// Follows the controls.
    fn connect(self: &Rc<Self>) {
        let refresh = {
            let form = Rc::downgrade(self);
            move || {
                if let Some(form) = form.upgrade() {
                    form.refresh();
                }
            }
        };
        for button in [&self.main, &self.own] {
            let refresh = refresh.clone();
            button.connect_rgba_notify(move |_| refresh());
        }
        for choice in [&self.harmony, &self.style, &self.contrast] {
            let refresh = refresh.clone();
            choice.connect_selected_notify(move |_| refresh());
        }
        for scale in [&self.tint, &self.corners] {
            let refresh = refresh.clone();
            scale.connect_value_changed(move |_| refresh());
        }
    }

    /// Shows the theme of the controls in the preview.
    fn refresh(&self) {
        self.own.set_visible(self.harmony.selected() == 4);
        self.provider
            .load_from_string(&self.recipe().palette().preview(&self.class));
    }

    /// The controls with their names.
    fn controls(&self) -> gtk::Grid {
        let grid = gtk::Grid::new();
        grid.set_row_spacing(12);
        grid.set_column_spacing(16);
        grid.set_valign(gtk::Align::Start);
        let second = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        second.append(&self.harmony);
        second.append(&self.own);
        name(&self.own, tr(msg!("Your own color")));
        let rows: [(Msg, &gtk::Widget, &gtk::Widget); 6] = [
            (
                msg!("Main color"),
                self.main.upcast_ref(),
                self.main.upcast_ref(),
            ),
            (
                msg!("Second color"),
                second.upcast_ref(),
                self.harmony.upcast_ref(),
            ),
            (
                msg!("Style"),
                self.style.upcast_ref(),
                self.style.upcast_ref(),
            ),
            (
                msg!("Tint of the windows"),
                self.tint.upcast_ref(),
                self.tint.upcast_ref(),
            ),
            (
                msg!("Contrast"),
                self.contrast.upcast_ref(),
                self.contrast.upcast_ref(),
            ),
            (
                msg!("Corners"),
                self.corners.upcast_ref(),
                self.corners.upcast_ref(),
            ),
        ];
        for ((title, placed, control), line) in rows.into_iter().zip(0..) {
            let label = gtk::Label::new(Some(tr(title)));
            label.set_xalign(0.0);
            label.set_mnemonic_widget(Some(control));
            name(control, tr(title));
            placed.set_halign(gtk::Align::Start);
            grid.attach(&label, 0, line, 1, 1);
            grid.attach(placed, 1, line, 1, 1);
        }
        grid
    }
}

/// Names `control` for screen readers.
fn name(control: &impl IsA<gtk::Widget>, name: &str) {
    control
        .as_ref()
        .update_property(&[gtk::accessible::Property::Label(name)]);
}

/// A button that picks an opaque color, showing `color`.
fn color_button(color: Color) -> gtk::ColorDialogButton {
    let dialog = gtk::ColorDialog::new();
    dialog.set_with_alpha(false);
    let button = gtk::ColorDialogButton::new(Some(dialog));
    let [red, green, blue] = color.channels().map(|channel| f32::from(channel) / 255.0);
    button.set_rgba(&gtk::gdk::RGBA::new(red, green, blue, 1.0));
    button
}

/// The color `button` shows.
fn color_of(button: &gtk::ColorDialogButton) -> Color {
    let rgba = button.rgba();
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "the channel is clamped to 0..=255 first"
    )]
    let byte = |channel: f32| (channel.clamp(0.0, 1.0) * 255.0).round() as u8;
    Color::rgb(byte(rgba.red()), byte(rgba.green()), byte(rgba.blue()))
}

/// A window in small with the widgets apps are made of, and the strip of shades. It only shows:
/// nothing in it takes the pointer or the keyboard.
fn preview(class: &str) -> gtk::Widget {
    let list = gtk::ListBox::new();
    for title in [msg!("Documents"), msg!("Music"), msg!("Pictures")] {
        let label = gtk::Label::new(Some(tr(title)));
        label.set_xalign(0.0);
        label.set_margin_start(8);
        label.set_margin_end(8);
        label.set_margin_top(6);
        label.set_margin_bottom(6);
        list.append(&label);
    }
    list.select_row(list.row_at_index(1).as_ref());
    list.set_width_request(110);

    let text = gtk::Label::new(Some(tr(msg!("Text in a window"))));
    text.set_xalign(0.0);
    let dim = gtk::Label::new(Some(tr(msg!("Less important text"))));
    dim.add_css_class("st-theme-dim");
    dim.set_xalign(0.0);
    let link = gtk::Label::new(Some(tr(msg!("A link"))));
    link.add_css_class("st-theme-link");
    link.set_xalign(0.0);
    let entry = gtk::Entry::new();
    entry.set_text(tr(msg!("A text field")));
    entry.set_width_chars(12);
    let toggles = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    let switch = gtk::Switch::new();
    switch.set_active(true);
    switch.set_valign(gtk::Align::Center);
    let check = gtk::CheckButton::new();
    check.set_active(true);
    let off = gtk::CheckButton::new();
    toggles.append(&switch);
    toggles.append(&check);
    toggles.append(&off);
    let slider = gtk::Scale::with_range(gtk::Orientation::Horizontal, 0.0, 1.0, 0.1);
    slider.set_value(0.6);
    let progress = gtk::ProgressBar::new();
    progress.set_fraction(0.4);
    let buttons = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    for (label, class) in [
        (msg!("Delete"), Some("destructive-action")),
        (msg!("Open"), None),
        (msg!("Save"), Some("suggested-action")),
    ] {
        let button = gtk::Button::with_label(tr(label));
        if let Some(class) = class {
            button.add_css_class(class);
        }
        buttons.append(&button);
    }
    let body = gtk::Box::new(gtk::Orientation::Vertical, 10);
    body.set_hexpand(true);
    for side in [
        gtk::Box::set_margin_top,
        gtk::Box::set_margin_bottom,
        gtk::Box::set_margin_start,
        gtk::Box::set_margin_end,
    ] {
        side(&body, 14);
    }
    for child in [
        text.upcast_ref::<gtk::Widget>(),
        dim.upcast_ref(),
        link.upcast_ref(),
        entry.upcast_ref(),
        toggles.upcast_ref(),
        slider.upcast_ref(),
        progress.upcast_ref(),
        buttons.upcast_ref(),
    ] {
        body.append(child);
    }
    let window = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    window.add_css_class("st-theme-window");
    window.set_overflow(gtk::Overflow::Hidden);
    window.append(&list);
    window.append(&body);

    let caption = gtk::Label::new(Some(tr(msg!("Every shade is calculated from your colors"))));
    crate::widgets::text::wrap(&caption);
    caption.add_css_class(style::DIM);
    caption.set_xalign(0.0);

    let root = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(12)
        .hexpand(true)
        .can_target(false)
        .can_focus(false)
        .accessible_role(gtk::AccessibleRole::Group)
        .build();
    name(&root, tr(msg!("Preview")));
    root.add_css_class(class);
    root.append(&window);
    root.append(&strip());
    root.append(&caption);
    root.upcast()
}

/// Every shade side by side.
fn strip() -> gtk::Box {
    let strip = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    strip.set_homogeneous(true);
    strip.add_css_class("st-theme-strip");
    strip.set_overflow(gtk::Overflow::Hidden);
    for shade in SHADES {
        let part = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        part.add_css_class(&format!("st-theme-{shade}"));
        part.set_size_request(-1, 28);
        strip.append(&part);
    }
    strip
}
