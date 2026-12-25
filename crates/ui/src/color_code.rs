// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! How a color is written: as sway and the web write it, by its channels, or by its hue.

use sway_things_core::command::Color;

/// A way to write a color.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Format {
    /// `#2f74d0`, or `#2f74d080` with an alpha.
    #[default]
    Hex,
    /// `rgb(47, 116, 208)`, or `rgba(47, 116, 208, 0.5)`.
    Rgb,
    /// `hsl(214, 63%, 50%)`, or `hsla(214, 63%, 50%, 0.5)`.
    Hsl,
}

impl Format {
    /// All of them, in the order in which they are offered.
    pub const ALL: [Self; 3] = [Self::Hex, Self::Rgb, Self::Hsl];

    /// Its name, which is the same in every language.
    pub fn name(self) -> &'static str {
        match self {
            Self::Hex => "Hex",
            Self::Rgb => "RGB",
            Self::Hsl => "HSL",
        }
    }

    /// `color` written like this.
    pub fn write(self, color: Color) -> String {
        let [red, green, blue] = color.channels();
        let (name, parts) = match self {
            Self::Hex => return color.to_string(),
            Self::Rgb => ("rgb", format!("{red}, {green}, {blue}")),
            Self::Hsl => {
                let [hue, saturation, lightness] = hsl(color);
                (
                    "hsl",
                    format!("{hue:.0}, {saturation:.0}%, {lightness:.0}%"),
                )
            }
        };
        match color.alpha() {
            // Two places tell too few of the 256 steps apart.
            Some(alpha) => {
                let alpha = format!("{:.3}", f64::from(alpha) / 255.0);
                let alpha = alpha.trim_end_matches('0').trim_end_matches('.');
                format!("{name}a({parts}, {alpha})")
            }
            None => format!("{name}({parts})"),
        }
    }

    /// The color `text` names, in whichever way it is written. Numbers without a name are read as
    /// this format writes them.
    pub fn read(self, text: &str) -> Option<Color> {
        let text = text.trim().to_ascii_lowercase();
        let (name, inside) = match text.split_once('(') {
            Some((name, rest)) => (name.trim_end(), rest.strip_suffix(')')?),
            None => ("", text.as_str()),
        };
        let parts: Vec<&str> = inside
            .split(|sign: char| sign == ',' || sign == '/' || sign.is_whitespace())
            .filter(|part| !part.is_empty())
            .collect();
        let format = match name {
            "rgb" | "rgba" => Self::Rgb,
            "hsl" | "hsla" => Self::Hsl,
            "" if parts.len() == 1 => return hex(inside),
            "" => self,
            _ => return None,
        };
        let (colors, alpha) = match parts.as_slice() {
            [one, two, three] => ([*one, *two, *three], None),
            [one, two, three, alpha] => ([*one, *two, *three], Some(part(alpha, 1.0)?)),
            _ => return None,
        };
        let color = if format == Self::Hsl {
            let [hue, saturation, lightness] = colors;
            let hue: f64 = hue.trim_end_matches("deg").parse().ok()?;
            from_hsl(
                Some(hue).filter(|hue| hue.is_finite())?,
                part(saturation.trim_end_matches('%'), 100.0)?,
                part(lightness.trim_end_matches('%'), 100.0)?,
            )
        } else {
            let [red, green, blue] = colors.map(|channel| part(channel, 255.0));
            [red?, green?, blue?]
        };
        let [red, green, blue] = color.map(channel);
        Some(match alpha {
            Some(alpha) => Color::rgba(red, green, blue, channel(alpha)),
            None => Color::rgb(red, green, blue),
        })
    }
}

/// `text` as a part of `whole`, or in percent, from 0 to 1.
fn part(text: &str, whole: f64) -> Option<f64> {
    let (text, whole) = match text.strip_suffix('%') {
        Some(percent) => (percent, 100.0),
        None => (text, whole),
    };
    let number: f64 = text.parse().ok()?;
    let part = number / whole;
    (0.0..=1.0).contains(&part).then_some(part)
}

fn channel(part: f64) -> u8 {
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "clamped to 0 ..= 255"
    )]
    let channel = (part.clamp(0.0, 1.0) * 255.0).round() as u8;
    channel
}

/// Reads `text` also without its `#`, or with one digit a channel.
fn hex(text: &str) -> Option<Color> {
    let digits = text.trim_start_matches('#');
    let full = if matches!(digits.len(), 3 | 4) {
        digits.chars().flat_map(|digit| [digit, digit]).collect()
    } else {
        digits.to_owned()
    };
    format!("#{full}").parse().ok()
}

/// The hue in degrees, and the saturation and the lightness in percent.
fn hsl(color: Color) -> [f64; 3] {
    let hsv = crate::hsv::Hsv::of(color, crate::hsv::Hsv::default());
    let lightness = hsv.value * (1.0 - hsv.saturation / 2.0);
    let room = lightness.min(1.0 - lightness);
    let saturation = if room <= 0.0 {
        0.0
    } else {
        (hsv.value - lightness) / room
    };
    // Rounded, 360 is 0 again.
    let hue = hsv.hue.round().rem_euclid(360.0);
    [hue, saturation * 100.0, lightness * 100.0]
}

fn from_hsl(hue: f64, saturation: f64, lightness: f64) -> [f64; 3] {
    [0.0, 8.0, 4.0].map(|shift: f64| {
        let place = (shift + hue / 30.0).rem_euclid(12.0);
        let range = saturation * lightness.min(1.0 - lightness);
        lightness - range * (place - 3.0).min(9.0 - place).clamp(-1.0, 1.0)
    })
}

#[cfg(test)]
mod tests {
    use super::Format;
    use sway_things_core::command::Color;

    const BLUE: Color = Color::rgb(47, 116, 208);
    const CLEAR: Color = Color::rgba(47, 116, 208, 128);

    #[test]
    fn a_color_is_written_in_every_format() {
        let [hex, rgb, hsl] = Format::ALL.map(|format| format.write(BLUE));
        assert_eq!(hex, "#2f74d0");
        assert_eq!(rgb, "rgb(47, 116, 208)");
        assert_eq!(hsl, "hsl(214, 63%, 50%)");
        assert_eq!(Format::Hex.write(CLEAR), "#2f74d080");
        assert_eq!(Format::Rgb.write(CLEAR), "rgba(47, 116, 208, 0.502)");
        assert_eq!(
            Format::Hsl.write(Color::rgba(0, 0, 0, 0)),
            "hsla(0, 0%, 0%, 0)"
        );
        assert_eq!(
            Format::Rgb.write(Color::rgba(0, 0, 0, 255)),
            "rgba(0, 0, 0, 1)"
        );
    }

    #[test]
    fn what_is_written_exactly_comes_back() {
        for channel in 0..=255 {
            let color = Color::rgba(channel, 255 - channel, channel / 2, channel);
            for format in [Format::Hex, Format::Rgb] {
                assert_eq!(format.read(&format.write(color)), Some(color));
            }
        }
    }

    #[test]
    fn a_hue_comes_back_almost() {
        for red in (0..=255).step_by(15) {
            for green in (0..=255).step_by(15) {
                for blue in (0..=255).step_by(15) {
                    let color = Color::rgb(red, green, blue);
                    let text = Format::Hsl.write(color);
                    let read = Format::Hsl.read(&text).map(Color::channels);
                    let near = read.is_some_and(|read| {
                        read.iter()
                            .zip(color.channels())
                            .all(|(read, channel)| read.abs_diff(channel) <= 4)
                    });
                    assert!(near, "{color} is {text}, which is {read:?}");
                }
            }
        }
    }

    #[test]
    fn a_code_is_read_as_people_write_it() {
        for text in [
            "#2f74d0",
            "2F74D0",
            " rgb(47 116 208) ",
            "47, 116, 208",
            "RGB(47,116,208)",
        ] {
            assert_eq!(Format::Hex.read(text), Some(BLUE), "{text}");
        }
        assert_eq!(Format::Hex.read("36f"), Some(Color::rgb(0x33, 0x66, 0xff)));
        assert_eq!(Format::Hex.read("rgb(47 116 208 / 50%)"), Some(CLEAR));
        let green = Some(Color::rgb(0, 255, 0));
        assert_eq!(Format::Hsl.read("120, 100%, 50%"), green);
        assert_eq!(Format::Hex.read("hsl(120deg 100% 50%)"), green);
        for text in [
            "",
            "#",
            "#36",
            "3366f",
            "blue",
            "ééé",
            "rgb(1, 2)",
            "rgb(1, 2, 300)",
            "rgb(1, 2, 3",
            "hsl(nan, 1%, 1%)",
            "1 2 3 4 5",
            "cmyk(1, 2, 3)",
        ] {
            assert_eq!(Format::Hex.read(text), None, "{text}");
        }
    }
}
