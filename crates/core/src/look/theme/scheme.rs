// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! A whole palette from one main color, by the rules of color harmony.
//!
//! The math is done in OKLCH: lightness, chroma (how strong a color is) and hue, made so that
//! equal steps look equal. Mixing in RGB or HSL doesn't have that: a yellow and a blue of the
//! same HSL lightness are far apart to the eye, and shades between two colors turn gray. Here the
//! hue of a color stays while its lightness changes, so a tinted window, its raised parts and its
//! text belong together ([`tone`]).
//!
//! A [`Recipe`] is what the dialog asks for; [`Recipe::palette`] makes the theme's few colors of
//! it, and [`Palette`](super::Palette) every shade of those.

use super::Palette;
use crate::command::Color;
use crate::theme::{Rgb, ratio, readable_on};

/// Below this a color has no hue to speak of.
const GRAY: f64 = 0.02;
/// The least contrast of the accent and the second color with the windows: what is selected has
/// to stand out, and WCAG asks as much of controls.
const VISIBLE: f64 = 3.0;
/// The contrast of white text on the accent, a little above what is asked: there white is the
/// better choice than black, which looks heavy on a strong color.
const WHITE_READS: f64 = 4.65;
/// From this lightness on a color is bright (yellow, lime, cyan, a pastel) and takes black text.
const BRIGHT: f64 = 0.74;
/// The strongest an accent gets: beyond, it flickers on a dark window and tires on a light one.
const STRONGEST: f64 = 0.2;
/// The hue of errors, and how far the second color stays away from it: a red link reads as a
/// mistake.
const ERROR: (f64, f64) = (27.0, 28.0);

/// A color in OKLCH.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Lch {
    /// The lightness, from 0 (black) to 1 (white).
    pub(super) lightness: f64,
    /// How strong the color is: 0 is gray, and sRGB ends somewhere below 0.33.
    pub(super) chroma: f64,
    /// The hue in degrees: red is near 29, yellow 110, green 142, blue 264.
    pub(super) hue: f64,
}

/// `vector` multiplied by the matrix `rows`.
fn times(rows: [[f64; 3]; 3], vector: [f64; 3]) -> [f64; 3] {
    rows.map(|row| {
        row.iter()
            .zip(vector)
            .map(|(factor, value)| factor * value)
            .sum()
    })
}

impl From<Rgb> for Lch {
    fn from(color: Rgb) -> Self {
        let linear = |channel: f64| {
            if channel <= 0.040_45 {
                channel / 12.92
            } else {
                ((channel + 0.055) / 1.055).powf(2.4)
            }
        };
        let cones = times(
            [
                [0.412_221_470_8, 0.536_332_536_3, 0.051_445_992_9],
                [0.211_903_498_2, 0.680_699_545_1, 0.107_396_956_6],
                [0.088_302_461_9, 0.281_718_837_6, 0.629_978_700_5],
            ],
            [color.r, color.g, color.b].map(linear),
        );
        let [lightness, a, b] = times(
            [
                [0.210_454_255_3, 0.793_617_785_0, -0.004_072_046_8],
                [1.977_998_495_1, -2.428_592_205_0, 0.450_593_709_9],
                [0.025_904_037_1, 0.782_771_766_2, -0.808_675_766_0],
            ],
            cones.map(f64::cbrt),
        );
        Self {
            lightness,
            chroma: a.hypot(b),
            hue: b.atan2(a).to_degrees().rem_euclid(360.0),
        }
    }
}

impl Lch {
    /// The color in sRGB: with less chroma where sRGB has no color that strong, so the lightness
    /// and the hue stay.
    pub(super) fn rgb(self) -> Rgb {
        let lightness = self.lightness.clamp(0.0, 1.0);
        let color = |chroma: f64| {
            Self {
                lightness,
                chroma,
                ..self
            }
            .channels()
        };
        let fits = |channels: [f64; 3]| {
            channels
                .iter()
                .all(|channel| (-0.000_1..=1.000_1).contains(channel))
        };
        let mut channels = color(self.chroma);
        if !fits(channels) {
            // The strongest that fits, to a thousandth of its chroma.
            let (mut low, mut high) = (0.0, self.chroma);
            for _ in 0..10 {
                let middle = f64::midpoint(low, high);
                if fits(color(middle)) {
                    low = middle;
                } else {
                    high = middle;
                }
            }
            channels = color(low);
        }
        let [r, g, b] = channels.map(|channel| channel.clamp(0.0, 1.0));
        Rgb { r, g, b }
    }

    /// The channels in sRGB, below 0 or above 1 where sRGB doesn't have the color.
    fn channels(self) -> [f64; 3] {
        let (sin, cos) = self.hue.to_radians().sin_cos();
        let cones = times(
            [
                [1.0, 0.396_337_777_4, 0.215_803_757_3],
                [1.0, -0.105_561_345_8, -0.063_854_172_8],
                [1.0, -0.089_484_177_5, -1.291_485_548_0],
            ],
            [self.lightness, self.chroma * cos, self.chroma * sin],
        );
        times(
            [
                [4.076_741_662_1, -3.307_711_591_3, 0.230_969_929_2],
                [-1.268_438_004_6, 2.609_757_401_1, -0.341_319_396_5],
                [-0.004_196_086_3, -0.703_418_614_7, 1.707_614_701_0],
            ],
            cones.map(|cone| cone.powi(3)),
        )
        .map(|channel| {
            if channel <= 0.003_130_8 {
                channel * 12.92
            } else {
                1.055 * channel.powf(1.0 / 2.4) - 0.055
            }
        })
    }

    /// The color with its hue turned by `degrees`.
    fn turned(self, degrees: f64) -> Self {
        Self {
            hue: (self.hue + degrees).rem_euclid(360.0),
            ..self
        }
    }
}

/// The way from the hue `from` to the hue `to` in degrees, the shorter one around.
fn way(from: f64, to: f64) -> f64 {
    (to - from + 180.0).rem_euclid(360.0) - 180.0
}

/// How much of a yellow the hue is, from 0 to 1.
fn yellowness(hue: f64) -> f64 {
    (1.0 - way(hue, 100.0).abs() / 40.0).max(0.0)
}

/// `color` with `lightness`. A yellow that gets darker turns to amber on the way, as paint and
/// light do: a dark yellow of the same hue is olive.
fn at_lightness(color: Lch, lightness: f64) -> Lch {
    let yellow = yellowness(color.hue);
    let darker = ((color.lightness - lightness) / 0.3).clamp(0.0, 1.0);
    Lch { lightness, ..color }.turned(-35.0 * yellow * darker)
}

/// The accent made of `main` on windows with `background`: as close to it as it can be read, with
/// white text on it, or black on a bright one in a dark theme.
fn accent(main: Lch, background: Rgb, dark: bool) -> Rgb {
    let main = Lch {
        chroma: main.chroma.min(STRONGEST),
        ..main
    };
    if dark && main.lightness >= BRIGHT {
        return at_lightness(main, main.lightness.min(0.9)).rgb();
    }
    let reads = |color: &Rgb| {
        ratio(Rgb::WHITE, *color) >= WHITE_READS && ratio(*color, background) >= VISIBLE
    };
    // Outwards from its own lightness, so the first that reads is the closest.
    (0..=100)
        .map(|step| f64::from(step) / 100.0)
        .flat_map(|off| [main.lightness - off, main.lightness + off])
        .filter(|lightness| (0.0..=1.0).contains(lightness))
        .map(|lightness| at_lightness(main, lightness).rgb())
        .find(reads)
        .unwrap_or_else(|| readable_on(main.rgb(), background, VISIBLE))
}

/// The second color, `degrees` around the color wheel from `main`: calmer than the accent, so it
/// goes with it instead of competing, as light as the style wants it, and no red that reads as an
/// error.
fn companion(main: Lch, degrees: f64, dark: bool) -> Rgb {
    let turned = main.turned(degrees);
    let (error, clear) = ERROR;
    let from_error = way(error, turned.hue);
    let hue = if from_error.abs() < clear {
        error + clear.copysign(from_error)
    } else {
        turned.hue
    };
    let (darkest, lightest) = if dark { (0.7, 0.82) } else { (0.5, 0.58) };
    Lch {
        lightness: main.lightness.clamp(darkest, lightest),
        chroma: (main.chroma * 0.8).min(0.14),
        hue: hue.rem_euclid(360.0),
    }
    .rgb()
}

/// `background` on the way to white by `part`, with less of its tint: where a light theme shows
/// its content.
pub(super) fn lifted(background: Rgb, part: f64) -> Rgb {
    let color = Lch::from(background);
    Lch {
        lightness: color.lightness + (1.0 - color.lightness) * part,
        chroma: color.chroma * (1.0 - part),
        ..color
    }
    .rgb()
}

/// `color` as a setting stores it.
pub(super) fn stored(color: Rgb) -> Color {
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "the channel is clamped to 0..=255 first"
    )]
    let byte = |channel: f64| (channel.clamp(0.0, 1.0) * 255.0).round() as u8;
    Color::rgb(byte(color.r), byte(color.g), byte(color.b))
}

/// The shade `part` of the way from `background` to `text`, in steps that look even. It keeps
/// the hue of whichever of the two has more of one.
pub(super) fn tone(background: Rgb, text: Rgb, part: f64) -> Rgb {
    let (from, to) = (Lch::from(background), Lch::from(text));
    let between = |from: f64, to: f64| from + (to - from) * part;
    Lch {
        lightness: between(from.lightness, to.lightness),
        chroma: between(from.chroma, to.chroma),
        hue: if from.chroma >= to.chroma {
            from.hue
        } else {
            to.hue
        },
    }
    .rgb()
}

/// The color that means something is wrong, needs care or went well, by its usual `hue`: turned a
/// little towards `accent`, so it belongs to the theme and is still told apart at a glance.
pub(super) fn meaning(hue: f64, accent: Rgb, dark: bool) -> Rgb {
    let accent = Lch::from(accent);
    let towards = if accent.chroma < GRAY {
        0.0
    } else {
        // At most 8 degrees of the way.
        (way(hue, accent.hue) * 0.1).clamp(-8.0, 8.0)
    };
    // Red fills the button that deletes: dark enough for white text in either style.
    let red = way(hue, ERROR.0).abs() < 1.0;
    Lch {
        lightness: if dark && !red { 0.68 } else { 0.55 },
        chroma: 0.17,
        hue,
    }
    .turned(towards)
    .rgb()
}

/// How the second color goes with the main one: where it is on the color wheel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Harmony {
    /// The main color again.
    Same,
    /// Next to it (analogous): calm.
    Neighbor,
    /// A third of the wheel away (triadic): lively.
    Third,
    /// Across from it (complementary): the strongest contrast.
    Opposite,
    /// A color of the user's choice.
    Own(Color),
}

/// How far text and windows are apart.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Contrast {
    /// Gray on gray, easy on the eyes.
    Soft,
    /// In between.
    Normal,
    /// Close to black and white.
    Strong,
}

/// What a theme is made from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Recipe {
    /// The main color, the accent.
    pub main: Color,
    /// How the second color is found.
    pub harmony: Harmony,
    /// Whether the windows are dark.
    pub dark: bool,
    /// How much of the main color is in the windows and the text, in percent.
    pub tint: u32,
    /// How far text and windows are apart.
    pub contrast: Contrast,
    /// The radius of the corners, in pixels.
    pub corners: i64,
}

/// The lightness of the windows and of the text.
fn lightness(dark: bool, contrast: Contrast) -> (f64, f64) {
    match (dark, contrast) {
        (true, Contrast::Soft) => (0.27, 0.88),
        (true, Contrast::Normal) => (0.205, 0.93),
        (true, Contrast::Strong) => (0.14, 0.98),
        (false, Contrast::Soft) => (0.925, 0.34),
        (false, Contrast::Normal) => (0.955, 0.25),
        (false, Contrast::Strong) => (0.985, 0.15),
    }
}

/// The chroma of the windows with all of the tint.
fn strongest_tint(hue: f64, dark: bool) -> f64 {
    if dark {
        // A dark yellow is mud: much less of it.
        let muddy = (1.0 - way(hue, 95.0).abs() / 60.0).max(0.0);
        0.06 * (1.0 - 0.65 * muddy)
    } else {
        0.04
    }
}

/// How much of a main color with `chroma` reaches the windows with all of the tint, from 0 to 1.
/// A gray one has no hue, and it isn't to bring one in.
fn carried(chroma: f64) -> f64 {
    (chroma / 0.1).min(1.0)
}

impl Recipe {
    /// The recipe closest to `palette`, to go on from a theme there is. Its colors are taken as
    /// they are: the accent as the main color and the second one as the user's own.
    pub fn of(palette: &Palette) -> Self {
        let background = Lch::from(Rgb::from(palette.background));
        let accent = Lch::from(Rgb::from(palette.accent));
        let dark = palette.is_dark();
        let off = |contrast: Contrast| (lightness(dark, contrast).0 - background.lightness).abs();
        let contrast = [Contrast::Soft, Contrast::Strong].into_iter().fold(
            Contrast::Normal,
            |best, contrast| {
                if off(contrast) < off(best) {
                    contrast
                } else {
                    best
                }
            },
        );
        let tint = if accent.chroma < GRAY {
            0.0
        } else {
            background.chroma / (strongest_tint(accent.hue, dark) * carried(accent.chroma))
        };
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "clamped to 0..=20 first"
        )]
        let tint = (tint * 20.0).round().clamp(0.0, 20.0) as u32 * 5;
        Self {
            main: palette.accent,
            harmony: if palette.second == palette.accent {
                Harmony::Same
            } else {
                Harmony::Own(palette.second)
            },
            dark,
            tint,
            contrast,
            corners: palette.corners,
        }
    }

    /// The theme's colors.
    pub fn palette(&self) -> Palette {
        let main = Lch::from(Rgb::from(self.main));
        let strength = f64::from(self.tint.min(100)) / 100.0 * carried(main.chroma);
        let (window, text) = lightness(self.dark, self.contrast);
        // A hint of yellow in gray looks green; of amber, warm.
        let warm = main.turned(-30.0 * yellowness(main.hue)).hue;
        let tinted = |lightness: f64, chroma: f64| {
            Lch {
                lightness,
                chroma: chroma * strength,
                hue: warm,
            }
            .rgb()
        };
        let background = tinted(window, strongest_tint(main.hue, self.dark));
        let accent = stored(accent(main, background, self.dark));
        let visible = |color: Rgb| stored(readable_on(color, background, VISIBLE));
        let turned = |degrees: f64| {
            if main.chroma < GRAY {
                accent
            } else {
                visible(companion(main, degrees, self.dark))
            }
        };
        Palette {
            background: stored(background),
            text: stored(tinted(text, 0.03)),
            accent,
            second: match self.harmony {
                Harmony::Same => accent,
                Harmony::Neighbor => turned(40.0),
                Harmony::Third => turned(120.0),
                Harmony::Opposite => turned(180.0),
                Harmony::Own(color) => visible(color.into()),
            },
            corners: self.corners,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::{NORMAL_TEXT, text_on};

    const MAINS: [Color; 7] = [
        Color::rgb(0xb1, 0x62, 0xd5),
        Color::rgb(0xff, 0xe0, 0x00),
        Color::rgb(0x00, 0x00, 0xff),
        Color::rgb(0x00, 0x80, 0x40),
        Color::rgb(0x80, 0x80, 0x80),
        Color::rgb(0, 0, 0),
        Color::rgb(0xff, 0xff, 0xff),
    ];

    fn recipe(main: Color) -> Recipe {
        Recipe {
            main,
            harmony: Harmony::Same,
            dark: true,
            tint: 50,
            contrast: Contrast::Normal,
            corners: 8,
        }
    }

    /// The degrees between two hues, the shorter way around.
    fn apart(a: f64, b: f64) -> f64 {
        ((a - b + 180.0).rem_euclid(360.0) - 180.0).abs()
    }

    #[test]
    fn oklch_matches_the_published_values_and_goes_back() {
        let red = Lch::from(Rgb::from_u8(255, 0, 0));
        assert!((red.lightness - 0.628).abs() < 0.001, "{red:?}");
        assert!((red.chroma - 0.258).abs() < 0.001, "{red:?}");
        assert!((red.hue - 29.23).abs() < 0.1, "{red:?}");
        for color in MAINS {
            assert_eq!(stored(Lch::from(Rgb::from(color)).rgb()), color);
        }
        // Too strong for sRGB: weaker, but as light and of the same hue.
        let strong = Lch {
            lightness: 0.7,
            chroma: 0.4,
            hue: 200.0,
        };
        let fitted = Lch::from(strong.rgb());
        assert!((fitted.lightness - 0.7).abs() < 0.01, "{fitted:?}");
        assert!(apart(fitted.hue, 200.0) < 2.0, "{fitted:?}");
    }

    #[test]
    fn the_second_color_is_where_the_harmony_puts_it() {
        let main = MAINS[0];
        let hue = |color: Color| Lch::from(Rgb::from(color)).hue;
        for (harmony, degrees) in [
            (Harmony::Same, 0.0),
            (Harmony::Neighbor, 40.0),
            (Harmony::Third, 120.0),
            (Harmony::Opposite, 180.0),
        ] {
            let palette = Recipe {
                harmony,
                ..recipe(main)
            }
            .palette();
            // As the main color, a little darker for white text.
            assert!(apart(hue(palette.accent), hue(main)) < 3.0);
            let found = apart(hue(palette.second), hue(main));
            assert!((found - degrees).abs() < 3.0, "{harmony:?}: {found}");
        }
        let own = Color::rgb(0x20, 0xc0, 0x90);
        let palette = Recipe {
            harmony: Harmony::Own(own),
            ..recipe(main)
        }
        .palette();
        assert_eq!(palette.second, own);
    }

    #[test]
    fn every_recipe_makes_a_readable_theme() {
        for main in MAINS {
            for dark in [true, false] {
                for contrast in [Contrast::Soft, Contrast::Normal, Contrast::Strong] {
                    for tint in [0, 50, 100] {
                        let recipe = Recipe {
                            dark,
                            contrast,
                            tint,
                            harmony: Harmony::Opposite,
                            ..recipe(main)
                        };
                        let palette = recipe.palette();
                        assert_eq!(palette.is_dark(), dark, "{recipe:?}");
                        palette.assert_readable();
                        let background = Rgb::from(palette.background);
                        assert!(ratio(palette.text.into(), background) >= NORMAL_TEXT);
                        for color in [palette.accent, palette.second] {
                            // A little less after rounding to whole channels.
                            assert!(
                                ratio(color.into(), background) >= VISIBLE - 0.05,
                                "{recipe:?}: {color}"
                            );
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn a_strong_accent_takes_white_text_and_a_bright_one_black() {
        let fill = |main: Color, dark: bool| {
            let palette = Recipe {
                dark,
                ..recipe(main)
            }
            .palette();
            let fill = Rgb::from(palette.accent);
            (text_on(fill), Lch::from(fill))
        };
        for main in [MAINS[0], MAINS[2], MAINS[3], Color::rgb(0xff, 0, 0)] {
            for dark in [true, false] {
                let (text, color) = fill(main, dark);
                assert_eq!(text, Rgb::WHITE, "{main}");
                assert!(color.chroma < STRONGEST + 0.01, "{main}: {color:?}");
            }
        }
        // Yellow stays yellow in a dark theme, and is amber, not olive, in a light one.
        let (text, color) = fill(MAINS[1], true);
        assert_eq!(text, Rgb::BLACK);
        assert!(apart(color.hue, 100.0) < 10.0, "{color:?}");
        let (text, color) = fill(MAINS[1], false);
        assert_eq!(text, Rgb::WHITE);
        assert!((50.0..80.0).contains(&color.hue), "{color:?}");
    }

    #[test]
    fn the_second_color_is_never_the_red_of_errors() {
        for degrees in 0..72 {
            let main = Lch {
                lightness: 0.6,
                chroma: 0.15,
                hue: f64::from(degrees) * 5.0,
            };
            for harmony in [Harmony::Neighbor, Harmony::Third, Harmony::Opposite] {
                for dark in [true, false] {
                    let palette = Recipe {
                        harmony,
                        dark,
                        ..recipe(stored(main.rgb()))
                    }
                    .palette();
                    let second = Lch::from(Rgb::from(palette.second));
                    assert!(apart(second.hue, ERROR.0) > 20.0, "{main:?}: {second:?}");
                }
            }
        }
    }

    #[test]
    fn a_theme_is_taken_up_where_it_is() {
        for main in [MAINS[0], MAINS[3]] {
            for dark in [true, false] {
                for contrast in [Contrast::Soft, Contrast::Normal, Contrast::Strong] {
                    let made = Recipe {
                        dark,
                        contrast,
                        tint: 60,
                        ..recipe(main)
                    };
                    let again = Recipe::of(&made.palette());
                    assert_eq!((again.dark, again.contrast), (dark, contrast));
                    assert_eq!(again.harmony, Harmony::Same);
                    // Almost white has no room for the tint asked for.
                    if dark || contrast != Contrast::Strong {
                        assert!(again.tint.abs_diff(60) <= 10, "{made:?}: {again:?}");
                    }
                }
            }
        }
    }

    #[test]
    fn a_muted_theme_keeps_its_tint_however_often_it_is_taken_up() {
        // A chroma of about 0.05, half of what brings all of the tint in.
        let muted = Color::rgb(0x70, 0x80, 0x98);
        for dark in [true, false] {
            let made = Recipe {
                dark,
                tint: 80,
                ..recipe(muted)
            }
            .palette();
            let mut palette = made;
            for _ in 0..5 {
                palette = Recipe::of(&palette).palette();
            }
            let chroma = |palette: &Palette| Lch::from(Rgb::from(palette.background)).chroma;
            assert!(
                (chroma(&palette) - chroma(&made)).abs() < 0.003,
                "{made:?}: {palette:?}"
            );
        }
    }

    #[test]
    fn the_tint_brings_the_main_color_into_the_windows() {
        let chroma = |tint: u32, main: Color| {
            let palette = Recipe {
                tint,
                ..recipe(main)
            }
            .palette();
            Lch::from(Rgb::from(palette.background)).chroma
        };
        assert!(chroma(0, MAINS[0]) < 0.004);
        assert!(chroma(50, MAINS[0]) > 0.02);
        assert!(chroma(100, MAINS[0]) > chroma(50, MAINS[0]));
        // Nothing to bring in.
        assert!(chroma(100, MAINS[4]) < 0.004);
    }

    #[test]
    fn the_steps_of_the_tones_look_even() {
        let palette = recipe(MAINS[0]).palette();
        let (background, text) = (palette.background.into(), palette.text.into());
        let light = |part: f64| Lch::from(tone(background, text, part)).lightness;
        let steps: Vec<f64> = (0..10)
            .map(|step| light(f64::from(step + 1) / 10.0) - light(f64::from(step) / 10.0))
            .collect();
        for step in &steps {
            assert!((step - steps[0]).abs() < 0.005, "{steps:?}");
        }
    }

    #[test]
    fn the_colors_with_a_meaning_stay_apart() {
        for main in MAINS {
            for dark in [true, false] {
                let [red, yellow, green] =
                    [27.0, 80.0, 148.0].map(|hue| Lch::from(meaning(hue, main.into(), dark)).hue);
                assert!(apart(red, yellow) > 30.0, "{main}: {red} {yellow}");
                assert!(apart(yellow, green) > 45.0, "{main}: {yellow} {green}");
            }
        }
    }
}
