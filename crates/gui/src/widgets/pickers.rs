// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The pickers of the UI library with their names, and with the colors that are ready to pick.

use std::time::Duration;

use gtk::prelude::*;
use gtk::{gdk, gio, glib, pango};
use gtk4_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};
use sway_things_core::capture::shot::{self, Target};
use sway_things_core::command::Color;
use sway_things_ui::color_picker::{FromScreen, color_button};
use sway_things_ui::font_picker::font_button;
use sway_things_ui::loupe::{self, Picture, Screen};
use sway_things_ui::{
    ColorPicker, DatePicker, FontPicker, color_picker, date, font_picker, number,
};

use crate::i18n::{Msg, msg, tr};

/// The colors that are ready to pick, with their names.
const READY: [(Msg, Color); 16] = [
    (msg!("Red"), Color::rgb(0xd9, 0x3a, 0x3a)),
    (msg!("Orange"), Color::rgb(0xe8, 0x7a, 0x25)),
    (msg!("Yellow"), Color::rgb(0xe3, 0xb5, 0x2c)),
    (msg!("Green"), Color::rgb(0x3f, 0x9e, 0x57)),
    (msg!("Teal"), Color::rgb(0x21, 0x96, 0x92)),
    (msg!("Blue"), Color::rgb(0x2f, 0x74, 0xd0)),
    (msg!("Violet"), Color::rgb(0x7b, 0x57, 0xc9)),
    (msg!("Pink"), Color::rgb(0xcf, 0x4b, 0x8f)),
    (msg!("White"), Color::rgb(0xff, 0xff, 0xff)),
    (msg!("Light gray"), Color::rgb(0xd5, 0xd7, 0xdb)),
    (msg!("Gray"), Color::rgb(0x8d, 0x92, 0x9b)),
    (msg!("Dark gray"), Color::rgb(0x4a, 0x4f, 0x59)),
    (msg!("Night"), Color::rgb(0x1f, 0x24, 0x30)),
    (msg!("Black"), Color::rgb(0x00, 0x00, 0x00)),
    (msg!("Sand"), Color::rgb(0xd8, 0xc3, 0xa5)),
    (msg!("Brown"), Color::rgb(0x7a, 0x55, 0x3a)),
];

/// How long a popover takes to be gone from the screen, so that it isn't in the picture of it.
const GONE: Duration = Duration::from_millis(180);

/// A button with a color, which opens the picker below it.
#[derive(Debug, Clone)]
pub struct ColorPick {
    /// What to show.
    pub button: gtk::MenuButton,
    picker: ColorPicker,
}

impl ColorPick {
    /// A button named `name`, for a color that can be see-through if `has_alpha`.
    pub fn new(name: &str, has_alpha: bool) -> Self {
        let picker = color_picker(has_alpha);
        let button = color_button(&picker, name);
        button.set_valign(gtk::Align::Center);
        Self { button, picker }
    }

    /// A button that says `label` in place of a color, and opens the picker at what `now` says.
    pub fn labeled(label: &str, now: impl Fn() -> Option<Color> + 'static) -> Self {
        let picker = color_picker(false);
        let popover = gtk::Popover::builder()
            .child(&picker)
            .has_arrow(false)
            .build();
        sway_things_ui::appear(&popover);
        let button = gtk::MenuButton::builder()
            .label(label)
            .popover(&popover)
            .build();
        popover.connect_show(glib::clone!(
            #[weak]
            picker,
            move |_| {
                if let Some(color) = now() {
                    picker.set_color(color);
                }
            }
        ));
        Self { button, picker }
    }

    /// The color it shows.
    pub fn color(&self) -> Color {
        plain(self.picker.color())
    }

    /// Shows `color`, which is set.
    pub fn show(&self, color: Color) {
        // The same one again would lose where in the picker it was picked: every hue has a black.
        if self.color() != plain(color) {
            self.picker.set_color(color);
        }
    }

    /// Calls `picked` with each color the user picks, also while the pointer is still down.
    pub fn connect_picked(&self, picked: impl Fn(Color) + 'static) {
        self.picker
            .connect_changed(move |color| picked(plain(color)));
    }
}

/// `color` without an alpha that says nothing.
fn plain(color: Color) -> Color {
    if color.alpha() == Some(u8::MAX) {
        color.opaque()
    } else {
        color
    }
}

fn color_picker(has_alpha: bool) -> ColorPicker {
    let names = color_picker::Names {
        shade: tr(msg!("Shade")),
        hue: tr(msg!("Hue")),
        opacity: tr(msg!("Opacity")),
        code: tr(msg!("Code of the color")),
        before: tr(msg!("Back to the color from before")),
        copy: tr(msg!("Copy")),
        copied: tr(msg!("Copied")),
        format: tr(msg!("Format")),
        screen: tr(msg!("Pick from the screen")),
    };
    let ready = READY.map(|(name, color)| (tr(name), color));
    let first = if has_alpha {
        Color::rgba(0, 0, 0, u8::MAX)
    } else {
        Color::rgb(0, 0, 0)
    };
    let picker = ColorPicker::new(names, &ready, first);
    picker.set_from_screen(from_screen);
    picker
}

/// Shows a magnifying glass over pictures of all screens, and says which color was picked.
fn from_screen(done: FromScreen) {
    glib::spawn_future_local(async move {
        glib::timeout_future(GONE).await;
        match screens().await {
            Ok(screens) => {
                let names = loupe::Names {
                    zoom: tr(msg!("Zoom")),
                    hint: tr(msg!("Scroll to zoom")),
                    cancel: tr(msg!("Cancel")),
                };
                loupe::pick(screens, names, |color| done(Ok(color)));
            }
            Err(why) => done(Err(why)),
        }
    });
}

/// A window over each screen, with the picture of it that grim takes. It stays in memory.
async fn screens() -> Result<Vec<Screen>, String> {
    let display = gdk::Display::default().filter(|display| display.backend().is_wayland());
    let Some(display) = display.filter(|_| gtk4_layer_shell::is_supported()) else {
        return Err(tr(msg!("Nothing can be shown over the whole screen here")).to_owned());
    };
    let monitors = display.monitors();
    // All at once, so that they are of the same moment.
    let pictures: Vec<_> = (0..monitors.n_items())
        .filter_map(|index| monitors.item(index).and_downcast::<gdk::Monitor>())
        .filter_map(|monitor| {
            let name = monitor.connector()?.to_string();
            let picture = gio::spawn_blocking(move || {
                shot::grim(&Target::Output(name), "ppm")
                    .map(|bytes| Picture::from_ppm(&bytes))
                    .map_err(|error| error.text().translated())
            });
            Some((monitor, picture))
        })
        .collect();
    let mut screens = Vec::new();
    for (monitor, picture) in pictures {
        let picture = match picture.await {
            Ok(Ok(Some(picture))) => picture,
            Ok(Err(why)) => return Err(why),
            Ok(Ok(None)) | Err(_) => {
                return Err(tr(msg!("The picture of the screen can't be read")).to_owned());
            }
        };
        let window = gtk::Window::new();
        window.init_layer_shell();
        window.set_layer(Layer::Overlay);
        window.set_namespace(Some("sway-things-loupe"));
        window.set_keyboard_mode(KeyboardMode::Exclusive);
        window.set_monitor(Some(&monitor));
        // Over the bar too.
        window.set_exclusive_zone(-1);
        for edge in [Edge::Left, Edge::Right, Edge::Top, Edge::Bottom] {
            window.set_anchor(edge, true);
        }
        screens.push(Screen { window, picture });
    }
    Ok(screens)
}

/// A button with a font, which opens the picker below it.
#[derive(Debug, Clone)]
pub struct FontPick {
    /// What to show.
    pub button: gtk::MenuButton,
    picker: FontPicker,
}

impl FontPick {
    /// A button named `name`, for any font or only those whose letters are all as wide.
    pub fn new(name: &str, monospace: bool) -> Self {
        let names = font_picker::Names {
            search: tr(msg!("Search fonts")),
            clear: tr(msg!("Clear the search")),
            fonts: tr(msg!("Fonts")),
            style: tr(msg!("Style")),
            size: tr(msg!("Size")),
            steps: number::Names {
                less: tr(msg!("Smaller")),
                more: tr(msg!("Larger")),
            },
            // TRANSLATORS: Shows a font: a sentence with as many different letters as possible.
            sample: tr(msg!("The quick brown fox jumps over the lazy dog")),
            nothing: tr(msg!("No font has this name")),
        };
        let picker = FontPicker::new(names, &pango::FontDescription::new(), monospace);
        let button = font_button(&picker, name);
        button.set_valign(gtk::Align::Center);
        Self { button, picker }
    }

    /// Shows the font `text`, such as `Inter Bold 11`, which is set.
    pub fn show(&self, text: &str) {
        let font = pango::FontDescription::from_string(text);
        if self.picker.font() != font {
            self.picker.set_font(&font);
        }
    }

    /// Calls `picked` with each font the user picks, written as in `show`.
    pub fn connect_picked(&self, picked: impl Fn(&str) + 'static) {
        self.picker
            .connect_changed(move |font| picked(font.to_str().as_str()));
    }
}

/// A calendar.
pub fn date_picker() -> DatePicker {
    DatePicker::new(date::Names {
        previous: tr(msg!("Before")),
        next: tr(msg!("After")),
        months: tr(msg!("Pick a month")),
        years: tr(msg!("Pick a year")),
    })
}

/// A time of the day.
pub fn time(hour: u8, minute: u8) -> date::Time {
    date::time(
        hour,
        minute,
        date::TimeNames {
            hour: tr(msg!("Hour")),
            minute: tr(msg!("Minute")),
            later: tr(msg!("Later")),
            earlier: tr(msg!("Earlier")),
        },
    )
}
