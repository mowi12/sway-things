// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! A color as people pick it: its hue, how colorful and how bright it is.

use gtk::gdk;
use sway_things_core::command::Color;

/// A color by hue (0 to 360), saturation and value (0 to 1).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Hsv {
    pub hue: f64,
    pub saturation: f64,
    pub value: f64,
}

impl Hsv {
    /// `color` without its alpha. Grey has no hue and black no saturation: those stay as in
    /// `before`, so the handles don't jump when a color passes through them.
    pub fn of(color: Color, before: Self) -> Self {
        let [red, green, blue] = color.channels().map(|channel| f64::from(channel) / 255.0);
        let most = red.max(green).max(blue);
        let range = most - red.min(green).min(blue);
        let hue = if range <= 0.0 {
            before.hue
        } else if most <= red {
            60.0 * ((green - blue) / range).rem_euclid(6.0)
        } else if most <= green {
            60.0 * ((blue - red) / range + 2.0)
        } else {
            60.0 * ((red - green) / range + 4.0)
        };
        Self {
            hue,
            saturation: if most <= 0.0 {
                before.saturation
            } else {
                range / most
            },
            value: most,
        }
    }

    /// The color with full saturation and value.
    pub fn pure(self) -> Self {
        Self {
            saturation: 1.0,
            value: 1.0,
            ..self
        }
    }

    /// The nearest color with whole channels.
    pub fn color(self) -> Color {
        let channel = |shift: f64| {
            let place = (shift + self.hue / 60.0).rem_euclid(6.0);
            let part = place.min(4.0 - place).clamp(0.0, 1.0);
            let light = self.value * (1.0 - self.saturation * part);
            #[expect(
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                reason = "clamped to 0 ..= 255"
            )]
            let channel = (light.clamp(0.0, 1.0) * 255.0).round() as u8;
            channel
        };
        Color::rgb(channel(5.0), channel(3.0), channel(1.0))
    }
}

/// `color` for GTK, with its alpha.
pub fn rgba(color: Color) -> gdk::RGBA {
    let part = |channel: u8| f32::from(channel) / 255.0;
    let [red, green, blue] = color.channels().map(part);
    gdk::RGBA::new(red, green, blue, color.alpha().map_or(1.0, part))
}

#[cfg(test)]
mod tests {
    use super::Hsv;
    use sway_things_core::command::Color;

    #[test]
    fn every_color_comes_back_as_it_was() {
        for red in (0..=255).step_by(15) {
            for green in (0..=255).step_by(5) {
                for blue in (0..=255).step_by(17) {
                    let color = Color::rgb(red, green, blue);
                    assert_eq!(Hsv::of(color, Hsv::default()).color(), color);
                }
            }
        }
    }

    #[test]
    fn grey_and_black_keep_what_they_dont_have() {
        let before = Hsv {
            hue: 200.0,
            saturation: 0.6,
            value: 0.7,
        };
        let grey = Hsv::of(Color::rgb(90, 90, 90), before);
        assert!((grey.hue - 200.0).abs() < 1e-9 && grey.saturation.abs() < 1e-9);
        let black = Hsv::of(Color::rgb(0, 0, 0), before);
        assert!((black.hue - 200.0).abs() < 1e-9 && (black.saturation - 0.6).abs() < 1e-9);
    }
}
