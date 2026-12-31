// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The colors, sizes and durations of the look, as CSS custom properties (`--st-…`).
//!
//! The stylesheet uses nothing else, so light, dark, high contrast and the accent change only
//! this block. Values reach CSS as numbers and [`Rgb`] colors, never as text from outside.

use std::time::Duration;

use sway_things_core::command::Color;
use sway_things_core::theme::{Accent, NORMAL_TEXT, Rgb, ratio, readable_on, text_on};

use crate::motion;

/// The contrast WCAG AAA asks of normal text, which high contrast keeps.
const ENHANCED_TEXT: f64 = 7.0;
/// The contrast WCAG AA asks of the parts of a control.
const PARTS: f64 = 3.0;

/// The app's own accent, for those who don't take the color of sway, and where that color isn't
/// known. It is opposite the orange of the logo, can't be mistaken for a warning, and white is
/// readable on it.
pub const OWN_ACCENT: Color = Color::rgb(0x2a, 0x6f, 0xc0);

/// How far the surfaces are apart from the card, compared to the shades of [`base`]. High contrast
/// keeps those as they are.
const DEPTH: f64 = 1.2;

/// The sizes of the look, in pixels.
const SIZES: [(&str, u32); 8] = [
    ("card-radius", 10),
    ("control-radius", 7),
    ("small-radius", 5),
    // The space above and below what is in a row, and beside the row.
    ("row-height", 11),
    ("row-margin", 16),
    ("control-height", 32),
    ("switch-height", 24),
    ("switch-width", 42),
];

/// What the desktop and the user ask of the look.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Wishes {
    /// Dark instead of light.
    pub dark: bool,
    /// More contrast than usual.
    pub high_contrast: bool,
    /// Nothing moves: changes show at once.
    pub still: bool,
    /// The accent.
    pub accent: Color,
}

/// The colors of the look.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Colors {
    /// Behind everything.
    pub window: Rgb,
    /// Behind the list of pages.
    pub sidebar: Rgb,
    /// Behind rows.
    pub card: Rgb,
    /// A control that rests on a card, such as a button.
    pub control: Rgb,
    /// The same under the pointer.
    pub hover: Rgb,
    /// The same while it is pressed.
    pub pressed: Rgb,
    /// Behind menus and dialogs.
    pub overlay: Rgb,
    /// Text.
    pub text: Rgb,
    /// Secondary text.
    pub dim: Rgb,
    /// A line that divides.
    pub line: Rgb,
    /// The edge of a control.
    pub edge: Rgb,
    /// What an accented control is filled with.
    pub fill: Rgb,
    /// The same under the pointer.
    pub fill_hover: Rgb,
    /// The same while it is pressed.
    pub fill_pressed: Rgb,
    /// Text and icons on [`Colors::fill`] and its shades.
    pub on_fill: Rgb,
    /// The accent on the surfaces: links, focus rings.
    pub ink: Rgb,
    /// What is selected, behind normal text.
    pub selected: Rgb,
    /// The trough of a switch that is off, and of a slider.
    pub track: Rgb,
    /// The trough under the pointer.
    pub track_hover: Rgb,
    /// The trough while it is pressed.
    pub track_pressed: Rgb,
    /// The knob of a switch that is off.
    pub knob: Rgb,
    /// The ring of a control that waits, on the track.
    pub ring: Rgb,
    /// Something that went wrong or removes, also as text.
    pub error: Rgb,
    /// The sign of what is worth knowing.
    pub info: Rgb,
    /// The sign of what worked.
    pub success: Rgb,
    /// The sign of what may not work.
    pub warning: Rgb,
    /// Text on [`Colors::ring`], where that fills a bar.
    pub ring_text: Rgb,
    /// Text on [`Colors::warning`], where that fills a bar.
    pub warning_text: Rgb,
    /// Text in quotes, in the text of a file.
    pub code_text: Rgb,
    /// Numbers and variables in it.
    pub code_number: Rgb,
    /// What a message is written on: of what is worth knowing, worked, may not work and failed.
    pub messages: [Rgb; 4],
}

/// The shades the look starts from: plain surfaces, told apart by their shade.
struct Base {
    window: Rgb,
    sidebar: Rgb,
    card: Rgb,
    control: Rgb,
    overlay: Rgb,
    text: Rgb,
}

fn base(dark: bool) -> Base {
    let rgb = Rgb::from_u8;
    if dark {
        Base {
            window: rgb(0x1a, 0x1a, 0x1c),
            sidebar: rgb(0x13, 0x13, 0x15),
            card: rgb(0x25, 0x25, 0x28),
            control: rgb(0x34, 0x34, 0x39),
            overlay: rgb(0x2c, 0x2c, 0x30),
            text: rgb(0xf1, 0xf1, 0xf4),
        }
    } else {
        Base {
            window: rgb(0xf4, 0xf4, 0xf6),
            sidebar: rgb(0xea, 0xea, 0xee),
            card: Rgb::WHITE,
            control: rgb(0xee, 0xee, 0xf1),
            overlay: Rgb::WHITE,
            text: rgb(0x1b, 0x1b, 0x1f),
        }
    }
}

/// `color` changed until it has `minimum` contrast on every one of `surfaces`.
fn readable(color: Rgb, surfaces: &[Rgb], minimum: f64) -> Rgb {
    // The surface it reads worst on decides; a second round settles what the first one shifted.
    (0..2).fold(color, |color, _| {
        surfaces.iter().fold(color, |color, surface| {
            // A hair more, as the color is rounded to 8 bits.
            if ratio(color, *surface) >= minimum {
                color
            } else {
                readable_on(color, *surface, minimum + 0.1)
            }
        })
    })
}

/// `surface` with up to `most` percent of `tint` over it: as much as leaves `text` readable, with some room for
/// secondary text.
fn tinted(surface: Rgb, tint: Rgb, most: u8, text: Rgb, minimum: f64) -> Rgb {
    (0..=most)
        .rev()
        .map(|percent| surface.under(tint, f64::from(percent) / 100.0))
        .find(|shade| ratio(text, *shade) >= minimum + 1.0)
        .unwrap_or(surface)
}

/// The accent `fill` a little changed, with `on_fill` still readable on it: toward the text, or
/// away from it where that takes too much contrast.
fn shaded(fill: Rgb, on_fill: Rgb, percent: u8) -> Rgb {
    let amount = f64::from(percent) / 100.0;
    let toward = fill.under(on_fill, amount);
    if ratio(on_fill, toward) >= NORMAL_TEXT + 0.1 {
        return toward;
    }
    let away = if on_fill == Rgb::WHITE {
        Rgb::BLACK
    } else {
        Rgb::WHITE
    };
    fill.under(away, amount)
}

/// `shade` as many times as far from `card` as `depth` says.
fn apart(shade: Rgb, card: Rgb, depth: f64) -> Rgb {
    let apart = |from: f64, to: f64| (from + (to - from) * depth).clamp(0.0, 1.0);
    Rgb {
        r: apart(card.r, shade.r),
        g: apart(card.g, shade.g),
        b: apart(card.b, shade.b),
    }
}

impl Colors {
    /// The colors as `wishes` ask for them.
    pub fn new(wishes: Wishes) -> Self {
        let Base {
            window,
            sidebar,
            card,
            control,
            overlay,
            mut text,
        } = base(wishes.dark);
        let high = wishes.high_contrast;
        let depth = if high { 1.0 } else { DEPTH };
        let [window, sidebar, control, overlay] =
            [window, sidebar, control, overlay].map(|shade| apart(shade, card, depth));
        if high {
            text = if wishes.dark { Rgb::WHITE } else { Rgb::BLACK };
        }
        let over = |surface: Rgb, amount: f64| surface.under(text, amount);
        let accent = Accent::new(wishes.accent, card);
        let minimum = if high { ENHANCED_TEXT } else { NORMAL_TEXT };
        let hover = tinted(control, text, 6, text, minimum);
        let pressed = tinted(control, text, 12, text, minimum);
        let selected = tinted(card, accent.fill, 18, text, minimum);
        let [green, amber, red] = [(0x2a, 0x9d, 0x5c), (0xe2, 0x96, 0x10), (0xd6, 0x2f, 0x3a)]
            .map(|(r, g, b)| Rgb::from_u8(r, g, b));
        let messages =
            [accent.fill, green, amber, red].map(|color| tinted(card, color, 14, text, minimum));
        let [on_info, on_success, on_warning, on_error] = messages;
        let surfaces = [
            window, sidebar, card, control, hover, overlay, selected, on_info, on_success,
            on_warning, on_error,
        ];
        let sign = |color: Rgb| readable(color, &surfaces, if high { minimum } else { PARTS });
        let track = over(card, if high { 0.10 } else { 0.14 });
        let track_hover = over(track, 0.07);
        let track_pressed = over(track, 0.14);
        let tracks = [track, track_hover, track_pressed];
        let parts = if high { minimum } else { PARTS };
        let ring = readable(accent.fill, &tracks, parts);
        // It also fills bars, on the track.
        let warning = readable(sign(amber), &tracks, parts);
        Self {
            window,
            sidebar,
            card,
            control,
            hover,
            pressed,
            overlay,
            text,
            dim: readable(
                over(card, if high { 0.85 } else { 0.66 }),
                &surfaces,
                // Room for thin strokes, which are drawn paler than their color.
                minimum + 0.5,
            ),
            line: over(card, if high { 0.60 } else { 0.10 }),
            edge: over(card, if high { 0.75 } else { 0.18 }),
            fill: accent.fill,
            fill_hover: shaded(accent.fill, accent.on_fill, 9),
            fill_pressed: shaded(accent.fill, accent.on_fill, 18),
            on_fill: accent.on_fill,
            ink: readable(accent.on_background, &surfaces, minimum),
            selected,
            track,
            track_hover,
            track_pressed,
            knob: readable(
                over(card, 0.62),
                &tracks,
                if high { minimum } else { PARTS },
            ),
            ring,
            ring_text: text_on(ring),
            error: readable(red, &surfaces, minimum),
            info: sign(accent.on_background),
            success: sign(green),
            warning,
            warning_text: text_on(warning),
            code_text: readable(green, &surfaces, minimum),
            code_number: readable(amber, &surfaces, minimum),
            messages,
        }
    }
}

/// The block of custom properties for the elements `selector` matches and what is in them.
pub fn css(wishes: Wishes, selector: &str) -> String {
    let colors = Colors::new(wishes);
    let mut css = format!("{selector} {{\n");
    // Writing to a string can't fail.
    let mut put = |name: &str, value: String| {
        css.push_str("  --st-");
        css.push_str(name);
        css.push_str(": ");
        css.push_str(&value);
        css.push_str(";\n");
    };
    for (name, color) in [
        ("window", colors.window),
        ("sidebar", colors.sidebar),
        ("card", colors.card),
        ("control", colors.control),
        ("hover", colors.hover),
        ("pressed", colors.pressed),
        ("overlay", colors.overlay),
        ("text", colors.text),
        ("dim", colors.dim),
        ("line", colors.line),
        ("edge", colors.edge),
        ("fill", colors.fill),
        ("fill-hover", colors.fill_hover),
        ("fill-pressed", colors.fill_pressed),
        ("on-fill", colors.on_fill),
        ("ink", colors.ink),
        ("selected", colors.selected),
        ("track", colors.track),
        ("track-hover", colors.track_hover),
        ("track-pressed", colors.track_pressed),
        ("knob", colors.knob),
        ("ring", colors.ring),
        ("error", colors.error),
        ("info", colors.info),
        ("success", colors.success),
        ("warning", colors.warning),
        ("ring-text", colors.ring_text),
        ("warning-text", colors.warning_text),
        ("code-text", colors.code_text),
        ("code-number", colors.code_number),
        ("on-info", colors.messages[0]),
        ("on-success", colors.messages[1]),
        ("on-warning", colors.messages[2]),
        ("on-error", colors.messages[3]),
    ] {
        put(name, color.to_string());
    }
    for (name, pixels) in SIZES {
        put(name, format!("{pixels}px"));
    }
    // An edge that only high contrast needs.
    put("border", format!("{}px", u32::from(wishes.high_contrast)));
    for (name, duration) in [
        ("press", motion::PRESS),
        ("state", motion::STATE),
        ("lead", motion::LEAD),
        ("move", motion::MOVE),
        ("found", motion::FOUND),
    ] {
        let duration = if wishes.still {
            Duration::ZERO
        } else {
            duration
        };
        put(name, milliseconds(duration));
    }
    css.push_str("}\n");
    css
}

fn milliseconds(duration: Duration) -> String {
    format!("{}ms", motion::milliseconds(duration))
}

#[cfg(test)]
mod tests {
    use sway_things_core::command::Color;
    use sway_things_core::theme::{NORMAL_TEXT, Rgb, ratio};

    use super::{Colors, ENHANCED_TEXT, PARTS, Wishes, css};

    /// sway's default, our own, the logo's orange, and focus colors that are hard to work with.
    const ACCENTS: [(u8, u8, u8); 10] = [
        (0x28, 0x55, 0x77),
        (0x2a, 0x6f, 0xc0),
        (0xff, 0x8a, 0x3d),
        (0x00, 0x00, 0x00),
        (0xff, 0xff, 0xff),
        (0x80, 0x80, 0x80),
        (0xff, 0xff, 0x00),
        (0xff, 0x00, 0xff),
        (0x00, 0x00, 0xff),
        (0x00, 0xff, 0x7f),
    ];

    fn every(mut check: impl FnMut(&str, bool, Colors)) {
        for (dark, high_contrast) in [(false, false), (false, true), (true, false), (true, true)] {
            for (r, g, b) in ACCENTS {
                let accent = Color::rgb(r, g, b);
                let wishes = Wishes {
                    dark,
                    high_contrast,
                    still: false,
                    accent,
                };
                let name = format!("dark={dark} high={high_contrast} {accent}");
                check(&name, high_contrast, Colors::new(wishes));
            }
        }
    }

    #[test]
    fn text_is_readable_on_every_surface_with_every_accent() {
        every(|name, high, colors| {
            let minimum = if high { ENHANCED_TEXT } else { NORMAL_TEXT };
            let [info, success, warning, error] = colors.messages;
            let surfaces: [(&str, Rgb); 11] = [
                ("window", colors.window),
                ("sidebar", colors.sidebar),
                ("card", colors.card),
                ("control", colors.control),
                ("hover", colors.hover),
                ("overlay", colors.overlay),
                ("selected", colors.selected),
                ("an info", info),
                ("a success", success),
                ("a warning", warning),
                ("an error", error),
            ];
            for (surface, background) in surfaces {
                for (text, color) in [
                    ("text", colors.text),
                    ("dim", colors.dim),
                    ("ink", colors.ink),
                    ("error", colors.error),
                    ("a quoted text", colors.code_text),
                    ("a number", colors.code_number),
                ] {
                    let found = ratio(color, background);
                    assert!(
                        found >= minimum,
                        "{name}: {text} on {surface} is {found:.2}"
                    );
                }
            }
            assert!(
                ratio(colors.text, colors.pressed) >= minimum,
                "{name}: pressed"
            );
            for fill in [colors.fill, colors.fill_hover, colors.fill_pressed] {
                let found = ratio(colors.on_fill, fill);
                assert!(found >= NORMAL_TEXT, "{name}: text on {fill} is {found:.2}");
            }
        });
    }

    #[test]
    fn the_sign_of_a_message_stands_out_with_every_accent() {
        every(|name, _, colors| {
            let signs = [colors.info, colors.success, colors.warning, colors.error];
            for (sign, message) in signs.into_iter().zip(colors.messages) {
                for surface in [message, colors.card, colors.window, colors.overlay] {
                    let found = ratio(sign, surface);
                    assert!(found >= PARTS, "{name}: {sign} on {surface} is {found:.2}");
                }
            }
        });
    }

    #[test]
    fn the_text_in_a_bar_is_readable_on_both_parts_with_every_accent() {
        every(|name, high, colors| {
            let minimum = if high { ENHANCED_TEXT } else { NORMAL_TEXT };
            let found = ratio(colors.text, colors.track);
            assert!(found >= minimum, "{name}: text on the track is {found:.2}");
            for (fill, text) in [
                (colors.ring, colors.ring_text),
                (colors.warning, colors.warning_text),
            ] {
                let found = ratio(text, fill);
                assert!(
                    found >= NORMAL_TEXT,
                    "{name}: {text} on {fill} is {found:.2}"
                );
                let found = ratio(fill, colors.track);
                assert!(found >= PARTS, "{name}: {fill} on the track is {found:.2}");
            }
        });
    }

    #[test]
    fn the_parts_of_a_switch_stand_out_with_every_accent() {
        every(|name, _, colors| {
            for (part, color) in [("knob", colors.knob), ("ring", colors.ring)] {
                for track in [colors.track, colors.track_hover, colors.track_pressed] {
                    let found = ratio(color, track);
                    assert!(found >= PARTS, "{name}: {part} on {track} is {found:.2}");
                }
            }
        });
    }

    #[test]
    fn the_block_holds_colors_sizes_and_durations() {
        let wishes = Wishes {
            dark: true,
            high_contrast: false,
            still: false,
            accent: Color::rgb(0x28, 0x55, 0x77),
        };
        let css = css(wishes, ".st-ui");
        assert!(css.starts_with(".st-ui {\n"), "{css}");
        for line in [
            "  --st-fill: #285577;\n",
            "  --st-on-fill: #ffffff;\n",
            "  --st-card-radius: 10px;\n",
            "  --st-state: 150ms;\n",
        ] {
            assert!(css.contains(line), "{line} in {css}");
        }
    }
}
