// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The dialog of _Create Theme…_: one main color and a few finished themes made from it, to pick
//! one with a click ([`SUGGESTIONS`]). Below, how the second color goes with the main one, and
//! four choices about the windows, to go on from there. Beside them, real widgets and every shade
//! show the theme as it will be ([`Recipe`]). The windows around the apps get its colors too,
//! unless that is switched off. Nothing changes before _Use Theme_.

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
    msg!("The same"),
    msg!("Related"),
    msg!("Lively"),
    msg!("Opposite"),
    msg!("Your own"),
];
/// A finished theme to pick: what it is called, and everything about it but the main color.
struct Suggestion {
    name: Msg,
    harmony: Harmony,
    dark: bool,
    tint: u32,
    contrast: Contrast,
    corners: i64,
}

impl Suggestion {
    /// The theme made from `main`.
    fn recipe(&self, main: Color) -> Recipe {
        Recipe {
            main,
            harmony: self.harmony,
            dark: self.dark,
            tint: self.tint,
            contrast: self.contrast,
            corners: self.corners,
        }
    }
}

/// The finished themes: four dark ones and two light ones, each with a character of its own.
const SUGGESTIONS: [Suggestion; 6] = [
    Suggestion {
        name: msg!("Calm"),
        harmony: Harmony::Neighbor,
        dark: true,
        tint: 30,
        contrast: Contrast::Normal,
        corners: 8,
    },
    Suggestion {
        name: msg!("Midnight"),
        harmony: Harmony::Same,
        dark: true,
        tint: 60,
        contrast: Contrast::Strong,
        corners: 10,
    },
    Suggestion {
        name: msg!("Dusk"),
        harmony: Harmony::Neighbor,
        dark: true,
        tint: 70,
        contrast: Contrast::Soft,
        corners: 12,
    },
    Suggestion {
        name: msg!("Vivid"),
        harmony: Harmony::Third,
        dark: true,
        tint: 10,
        contrast: Contrast::Normal,
        corners: 6,
    },
    Suggestion {
        name: msg!("Paper"),
        harmony: Harmony::Neighbor,
        dark: false,
        tint: 40,
        contrast: Contrast::Normal,
        corners: 8,
    },
    Suggestion {
        name: msg!("Fresh"),
        harmony: Harmony::Opposite,
        dark: false,
        tint: 20,
        contrast: Contrast::Strong,
        corners: 12,
    },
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
    /// Whether the title bars and borders of the windows get the colors too.
    windows: gtk::CheckButton,
    provider: gtk::CssProvider,
    /// The class of the preview.
    class: String,
    /// The cards of [`SUGGESTIONS`] with the class of each.
    cards: Vec<(gtk::Button, String)>,
}

/// Opens the dialog over the window of `from`, starting with the colors of `current`. `done` gets
/// the new theme, and whether the windows get its colors too, which is only asked with `windows`.
pub fn open(
    from: &gtk::Button,
    current: &Palette,
    windows: bool,
    done: impl Fn(Palette, bool) + 'static,
) {
    let title = tr(msg!("Create a Theme"));
    let window = window(from.upcast_ref(), title, Width::ExtraLarge.pixels(), -1);
    window.add_css_class("st-theme-creator");
    let form = Rc::new(Form::new(&window, current));
    form.windows.set_active(windows);
    form.windows.set_visible(windows);
    form.refresh();
    form.connect();

    let content = dialog::content();
    content.append(&dialog::heading(title));
    content.append(&form.top());
    let columns = gtk::Box::new(gtk::Orientation::Horizontal, 24);
    columns.append(&form.controls());
    columns.append(&preview(&form.class, &form.windows));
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
            done(form.recipe().palette(), form.windows.is_active());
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
        let start = Recipe::of(current);
        let form = Self {
            main: color_button(current.accent),
            harmony: choice(&HARMONIES),
            own: color_button(current.second),
            style: choice(&[msg!("Dark"), msg!("Light")]),
            tint: scale(100.0, 5.0, f64::from(start.tint)),
            contrast: choice(&[msg!("Soft"), msg!("Normal"), msg!("Strong")]),
            #[expect(
                clippy::cast_precision_loss,
                reason = "the radius is a small number of pixels"
            )]
            corners: scale(16.0, 1.0, current.corners as f64),
            windows: gtk::CheckButton::with_label(tr(msg!("Also color the window borders"))),
            provider: provider_for(window),
            class: fresh_class("st-theme-preview"),
            cards: SUGGESTIONS.iter().map(card).collect(),
        };
        form.show(&start);
        form
    }

    /// Sets every control but the main color to `recipe`.
    fn show(&self, recipe: &Recipe) {
        self.harmony.set_selected(match recipe.harmony {
            Harmony::Same => 0,
            Harmony::Neighbor => 1,
            Harmony::Third => 2,
            Harmony::Opposite => 3,
            Harmony::Own(_) => 4,
        });
        self.style.set_selected(u32::from(!recipe.dark));
        self.tint.set_value(f64::from(recipe.tint));
        self.contrast.set_selected(match recipe.contrast {
            Contrast::Soft => 0,
            Contrast::Normal => 1,
            Contrast::Strong => 2,
        });
        #[expect(
            clippy::cast_precision_loss,
            reason = "the radius is a small number of pixels"
        )]
        self.corners.set_value(recipe.corners as f64);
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
        for ((card, _), suggestion) in self.cards.iter().zip(&SUGGESTIONS) {
            let form = Rc::downgrade(self);
            card.connect_clicked(move |_| {
                if let Some(form) = form.upgrade() {
                    form.show(&suggestion.recipe(color_of(&form.main)));
                }
            });
        }
    }

    /// Shows the theme of the controls in the preview.
    fn refresh(&self) {
        self.own.set_visible(self.harmony.selected() == 4);
        let mut css = self.recipe().palette().preview(&self.class);
        let main = color_of(&self.main);
        for ((_, class), suggestion) in self.cards.iter().zip(&SUGGESTIONS) {
            css.push_str(&suggestion.recipe(main).palette().swatches(class));
        }
        self.provider.load_from_string(&css);
    }

    /// The main color, and the finished themes made from it.
    fn top(&self) -> gtk::Box {
        let label = gtk::Label::new(Some(tr(msg!("Main color"))));
        label.set_mnemonic_widget(Some(&self.main));
        name(&self.main, tr(msg!("Main color")));
        let hint = gtk::Label::new(Some(tr(msg!("Pick a color, then a theme made from it"))));
        hint.add_css_class(style::DIM);
        let color = gtk::Box::new(gtk::Orientation::Horizontal, 12);
        color.append(&label);
        color.append(&self.main);
        color.append(&hint);
        let cards = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        cards.set_homogeneous(true);
        for (card, _) in &self.cards {
            cards.append(card);
        }
        let top = gtk::Box::new(gtk::Orientation::Vertical, 12);
        top.set_margin_bottom(8);
        top.append(&color);
        top.append(&cards);
        top
    }

    /// The controls with their names.
    fn controls(&self) -> gtk::Grid {
        let grid = gtk::Grid::new();
        grid.set_row_spacing(12);
        grid.set_column_spacing(16);
        grid.set_valign(gtk::Align::Start);
        // As wide as with any choice, so the preview doesn't move.
        grid.set_size_request(316, -1);
        let second = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        second.append(&self.harmony);
        second.append(&self.own);
        name(&self.own, tr(msg!("Your own color")));
        let rows: [(Msg, &gtk::Widget, &gtk::Widget); 5] = [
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
        grid.attach(&self.windows, 0, 5, 2, 1);
        grid
    }
}

/// The card of `suggestion`, a window in a few strokes over its name, and the class of its colors.
fn card(suggestion: &Suggestion) -> (gtk::Button, String) {
    let class = fresh_class("st-theme-card");
    let block = |color: &str, width: i32| {
        let block = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        block.add_css_class(&format!("st-theme-{color}"));
        block.add_css_class("st-theme-block");
        block.set_size_request(width, 10);
        block
    };
    let letters = gtk::Label::new(Some("Aa"));
    letters.add_css_class("st-theme-text");
    letters.set_xalign(0.0);
    let colors = gtk::Box::new(gtk::Orientation::Horizontal, 4);
    colors.append(&block("accent", 30));
    colors.append(&block("second", 14));
    colors.append(&block("pressed", 14));
    let sheet = gtk::Box::new(gtk::Orientation::Vertical, 8);
    sheet.add_css_class("st-theme-background");
    sheet.add_css_class("st-theme-sheet");
    sheet.append(&letters);
    sheet.append(&colors);
    let theme = gtk::Box::new(gtk::Orientation::Vertical, 0);
    theme.add_css_class(&class);
    theme.append(&sheet);
    let title = tr(suggestion.name);
    let content = gtk::Box::new(gtk::Orientation::Vertical, 4);
    content.append(&theme);
    content.append(&gtk::Label::new(Some(title)));
    let button = gtk::Button::new();
    button.add_css_class("flat");
    button.add_css_class("st-theme-suggestion");
    button.set_child(Some(&content));
    name(&button, title);
    (button, class)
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

/// A window in small with the widgets apps are made of, and the strip of shades. Its title bar and
/// one of another window show while `windows` is checked. It only shows: nothing in it takes the
/// pointer or the keyboard.
fn preview(class: &str, windows: &gtk::CheckButton) -> gtk::Widget {
    let list = places();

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
    let columns = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    columns.append(&list);
    columns.append(&body);
    let titles = titles();
    windows
        .bind_property("active", &titles, "visible")
        .sync_create()
        .build();
    let window = gtk::Box::new(gtk::Orientation::Vertical, 0);
    window.add_css_class("st-theme-window");
    window.set_overflow(gtk::Overflow::Hidden);
    window.append(&titles);
    window.append(&columns);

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

/// The list at the side of the window in small.
fn places() -> gtk::ListBox {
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
    list
}

/// The title bars of the focused window and of another one.
fn titles() -> gtk::Box {
    let titles = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    titles.set_homogeneous(true);
    for (title, bar, text) in [
        (msg!("Focused window"), "accent", "on_accent"),
        (msg!("Other window"), "raised", "dim"),
    ] {
        let label = gtk::Label::new(Some(tr(title)));
        label.add_css_class(&format!("st-theme-{text}"));
        label.set_hexpand(true);
        label.set_margin_top(4);
        label.set_margin_bottom(4);
        let part = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        part.add_css_class(&format!("st-theme-{bar}"));
        part.append(&label);
        titles.append(&part);
    }
    titles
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
