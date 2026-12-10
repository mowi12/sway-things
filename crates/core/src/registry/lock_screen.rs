// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Settings of the lock screen's look on the Lock Screen page: whether swaylock follows the
//! app's theme (the wallpaper of each display, the window colors and the accent) or looks as set
//! here, and the custom background, indicator and colors.
//!
//! None of them has a sway directive: swaylock reads them from Sway Things' own config, which
//! the idle hook writes before it locks ([`crate::power::lock_screen`]). The custom colors start
//! as swaylock's own, so _Custom_ looks like swaylock until something is changed.
//!
//! The keys are defined here and re-exported by [`crate::power::lock_screen`], so the registry
//! stays the bottom layer.

use super::{Choice, Page, Setting, Unit, ValueError, When};
use crate::command::Color;
use crate::msg;

/// The key of where the look comes from: `theme` or `custom`.
pub const LOOK: &str = "lock.look";
/// The key of the background color of the custom look.
pub const COLOR: &str = "lock.color";
/// The key of the picture of the custom look, with `~/` for the home folder; empty for none.
pub const IMAGE: &str = "lock.image";
/// The key of how the picture covers the screen.
pub const SCALING: &str = "lock.scaling";
/// The key of whether the indicator shows while typing.
pub const INDICATOR: &str = "lock.indicator";
/// The key of the indicator's radius, in pixels.
pub const INDICATOR_SIZE: &str = "lock.indicator_size";
/// The key of the ring's color.
pub const RING_COLOR: &str = "lock.ring_color";
/// The key of the color inside the ring.
pub const INSIDE_COLOR: &str = "lock.inside_color";
/// The key of the color of the line between the inside and the ring.
pub const LINE_COLOR: &str = "lock.line_color";
/// The key of the text's color.
pub const TEXT_COLOR: &str = "lock.text_color";
/// The key of the color of a key press on the ring.
pub const KEY_COLOR: &str = "lock.key_color";
/// The key of the ring's color for a wrong password.
pub const WRONG_COLOR: &str = "lock.wrong_color";
/// The key of the ring's color while the password is checked.
pub const VERIFYING_COLOR: &str = "lock.verifying_color";
/// The key of whether the background is blurred (swaylock-effects).
pub const BLUR: &str = "lock.blur";
/// The key of whether the time and date show in the indicator (swaylock-effects).
pub const CLOCK: &str = "lock.clock";

/// The smallest and largest radius of the indicator, in pixels.
pub const INDICATOR_SIZES: (i64, i64) = (25, 200);

const LOOKS: &[Choice] = &[
    Choice::new("theme", msg!("Follow the app's theme")),
    Choice::new("custom", msg!("Custom")),
];

const SCALINGS: &[Choice] = &[
    Choice::new("fill", msg!("Fill the display, cut off what doesn’t fit")),
    Choice::new("fit", msg!("Fit inside the display")),
    Choice::new("stretch", msg!("Stretch to the display")),
    Choice::new("center", msg!("Center at its own size")),
    Choice::new("tile", msg!("Tile at its own size")),
];

/// The check of the picture: empty, or a path from `/` or `~/` without a control character.
///
/// # Errors
///
/// [`ValueError::NotAPicture`].
pub fn check_image(text: &str) -> Result<(), ValueError> {
    let rooted = text.is_empty() || text.starts_with('/') || text.starts_with("~/");
    if rooted && !text.chars().any(char::is_control) {
        Ok(())
    } else {
        Err(ValueError::NotAPicture)
    }
}

/// The title of the section.
const SECTION: crate::i18n::Msg = msg!("Style");

pub(super) fn settings() -> Vec<Setting> {
    let mut settings = look();
    settings.extend(colors());
    settings.extend(effects());
    settings
}

/// The extras of swaylock-effects, for either look.
fn effects() -> Vec<Setting> {
    let page = Page::LockScreen;
    vec![
        Setting::toggle(BLUR, page, false)
            .section(SECTION)
            .title(msg!("Blur the background"))
            .subtitle(msg!(
                "Blurs the picture behind the indicator, with swaylock-effects"
            ))
            .requires_tools(&["swaylock"])
            .keywords(&[msg!("lock screen"), msg!("blur"), msg!("swaylock-effects")])
            .build(),
        Setting::toggle(CLOCK, page, false)
            .section(SECTION)
            .title(msg!("Show the clock"))
            .subtitle(msg!(
                "The time and date in the indicator, with swaylock-effects"
            ))
            .requires_tools(&["swaylock"])
            .keywords(&[
                msg!("lock screen"),
                msg!("clock"),
                msg!("time"),
                msg!("swaylock-effects"),
            ])
            .build(),
    ]
}

/// The look, the background and the indicator.
fn look() -> Vec<Setting> {
    let page = Page::LockScreen;
    let custom = When::OneOf(&["custom"]);
    vec![
        Setting::choice(LOOK, page, "theme", LOOKS)
            .section(SECTION)
            .title(msg!("Look"))
            .subtitle(msg!(
                "Following the app's theme, the lock screen shows each display's wallpaper with \
                 the window colors and the accent"
            ))
            .requires_tools(&["swaylock"])
            .keywords(&[
                msg!("lock screen"),
                msg!("swaylock"),
                msg!("appearance"),
                msg!("theme"),
            ])
            .build(),
        Setting::opaque_color(COLOR, page, Color::rgb(0xa3, 0xa3, 0xa3))
            .section(SECTION)
            .title(msg!("Background color"))
            .subtitle(msg!("Fills the display without a picture, and around one"))
            .requires_tools(&["swaylock"])
            .depends_on(LOOK, custom)
            .keywords(&[msg!("lock screen"), msg!("background")])
            .build(),
        Setting::text(IMAGE, page, "")
            .section(SECTION)
            .title(msg!("Picture"))
            .subtitle(msg!(
                "An absolute path, or one in your home folder (~/…), shown on every display"
            ))
            .placeholder(msg!("No picture"))
            .check_text(check_image)
            .requires_tools(&["swaylock"])
            .depends_on(LOOK, custom)
            .keywords(&[msg!("lock screen"), msg!("background"), msg!("image")])
            .build(),
        Setting::choice(SCALING, page, "fill", SCALINGS)
            .section(SECTION)
            .title(msg!("Fit"))
            .subtitle(msg!("How the picture covers the display"))
            .requires_tools(&["swaylock"])
            .depends_on(LOOK, custom)
            .keywords(&[msg!("lock screen"), msg!("scale")])
            .build(),
        Setting::toggle(INDICATOR, page, true)
            .section(SECTION)
            .title(msg!("Show the indicator"))
            .subtitle(msg!("The ring that answers each key press while you type"))
            .requires_tools(&["swaylock"])
            .depends_on(LOOK, custom)
            .keywords(&[msg!("lock screen"), msg!("indicator"), msg!("ring")])
            .build(),
        Setting::integer(
            INDICATOR_SIZE,
            page,
            50,
            INDICATOR_SIZES.0,
            INDICATOR_SIZES.1,
        )
        .section(SECTION)
        .title(msg!("Indicator size"))
        .subtitle(msg!("The ring's radius"))
        .slider(25.0, 200.0, 5.0)
        .unit(Unit::Pixels)
        .requires_tools(&["swaylock"])
        .depends_on(LOOK, custom)
        .keywords(&[msg!("lock screen"), msg!("indicator"), msg!("size")])
        .build(),
    ]
}

/// The colors of the indicator.
fn colors() -> Vec<Setting> {
    let page = Page::LockScreen;
    let custom = When::OneOf(&["custom"]);
    let color = |key: &'static str, default: Color| {
        Setting::color(key, page, default)
            .section(SECTION)
            .requires_tools(&["swaylock"])
            .depends_on(LOOK, custom)
    };
    vec![
        color(RING_COLOR, Color::rgb(0x33, 0x7d, 0x00))
            .title(msg!("Ring"))
            .keywords(&[msg!("lock screen"), msg!("color"), msg!("ring")])
            .build(),
        color(INSIDE_COLOR, Color::rgba(0x00, 0x00, 0x00, 0xc0))
            .title(msg!("Inside"))
            .subtitle(msg!("Inside the ring"))
            .keywords(&[msg!("lock screen"), msg!("color")])
            .build(),
        color(LINE_COLOR, Color::rgb(0x00, 0x00, 0x00))
            .title(msg!("Line"))
            .subtitle(msg!("Between the inside and the ring"))
            .keywords(&[msg!("lock screen"), msg!("color")])
            .build(),
        color(TEXT_COLOR, Color::rgb(0xe5, 0xa4, 0x45))
            .title(msg!("Text"))
            .keywords(&[msg!("lock screen"), msg!("color"), msg!("text")])
            .build(),
        color(KEY_COLOR, Color::rgb(0x33, 0xdb, 0x00))
            .title(msg!("Key press"))
            .subtitle(msg!("The part of the ring that lights up with each key"))
            .keywords(&[msg!("lock screen"), msg!("color"), msg!("key")])
            .build(),
        color(WRONG_COLOR, Color::rgb(0x7d, 0x33, 0x00))
            .title(msg!("Wrong password"))
            .subtitle(msg!("The ring and the text after a wrong password"))
            .keywords(&[msg!("lock screen"), msg!("color"), msg!("wrong")])
            .build(),
        color(VERIFYING_COLOR, Color::rgb(0x33, 0x00, 0xff))
            .title(msg!("Checking"))
            .subtitle(msg!("The ring and the text while the password is checked"))
            .keywords(&[msg!("lock screen"), msg!("color"), msg!("verifying")])
            .build(),
    ]
}

#[cfg(test)]
mod tests {
    use super::check_image;

    #[test]
    fn a_picture_is_a_path_from_the_root_or_home() {
        for good in ["", "/usr/share/backgrounds/a b.png", "~/Pictures/lake.jpg"] {
            assert_eq!(check_image(good), Ok(()), "{good}");
        }
        for bad in ["lake.jpg", "~", "/a\nb.png", "~user/a.png"] {
            assert!(check_image(bad).is_err(), "{bad}");
        }
    }
}
