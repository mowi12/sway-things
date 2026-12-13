// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Settings of the Apps Look & Feel page: what GTK apps, libadwaita apps and the browsers read
//! from GSettings (`org.gnome.desktop.interface`) instead of asking sway, and the colors of Sway
//! Things' own theme ([`crate::look::theme`]). None of them has a sway directive: each but those
//! colors is copied to its GSettings key ([`crate::gsettings`]), and a row without a
//! stored value shows what GSettings has now.
//!
//! The defaults are those of the schema in `gsettings-desktop-schemas` 48 (Debian 13), shown
//! only where GSettings can't be read.

use super::{Choice, Font, Page, Setting, SettingBuilder, ValueError, When};
use crate::command::Color;
use crate::msg;

/// The schema of the keys GTK apps read for their look: cursor, theme, icons, fonts, style.
pub const INTERFACE: &str = "org.gnome.desktop.interface";

/// The longest theme name or font description taken; GSettings itself has no limit.
const MAX_LENGTH: usize = 255;

/// The GTK theme.
pub const GTK_THEME: &str = "look.gtk_theme";
/// The directory name of Sway Things' own GTK theme ([`crate::look::theme`]).
pub const SWAY_THINGS_THEME: &str = "Sway-Things";
/// Where Sway Things' theme takes its colors from.
pub const THEME_COLORS: &str = "look.theme.colors";
/// The window background of Sway Things' theme, for colors of its own.
pub const THEME_BACKGROUND: &str = "look.theme.background";
/// The text of Sway Things' theme.
pub const THEME_TEXT: &str = "look.theme.text";
/// The accent of Sway Things' theme.
pub const THEME_ACCENT: &str = "look.theme.accent";
/// The second color of Sway Things' theme.
pub const THEME_SECOND: &str = "look.theme.second";
/// The radius of the corners in Sway Things' theme.
pub const THEME_CORNERS: &str = "look.theme.corners";
/// Whether libadwaita apps get the colors of Sway Things' theme.
pub const THEME_LIBADWAITA: &str = "look.theme.libadwaita";
/// The icon theme.
pub const ICON_THEME: &str = "look.icon_theme";
/// Whether apps look light or dark.
pub const STYLE: &str = "look.style";
const ANTIALIASING: &str = "look.antialiasing";
/// The text size.
pub const TEXT_SCALE: &str = "look.text_scale";

const STYLES: &[Choice] = &[
    // TRANSLATORS: No light or dark style asked for: apps choose, most of them light.
    Choice::new("default", msg!("No preference")),
    Choice::new("prefer-light", msg!("Light")),
    Choice::new("prefer-dark", msg!("Dark")),
];

const ANTIALIASING_MODES: &[Choice] = &[
    Choice::new("grayscale", msg!("Standard (grayscale)")),
    Choice::new("rgba", msg!("Subpixel (for LCD displays)")),
    Choice::new("none", msg!("None")),
];

const HINTING_MODES: &[Choice] = &[
    Choice::new("slight", msg!("Slight")),
    Choice::new("medium", msg!("Medium")),
    Choice::new("full", msg!("Full")),
    Choice::new("none", msg!("None")),
];

const SUBPIXEL_ORDERS: &[Choice] = &[
    Choice::new("rgb", msg!("RGB")),
    Choice::new("bgr", msg!("BGR")),
    Choice::new("vrgb", msg!("Vertical RGB")),
    Choice::new("vbgr", msg!("Vertical BGR")),
];

const THEME_COLOR_CHOICES: &[Choice] = &[
    Choice::new("own", msg!("Its own colors")),
    Choice::new("windows", msg!("The colors of the windows")),
];

/// A setting of Sway Things' theme, which only matters while that theme is picked.
fn theme_setting(builder: SettingBuilder) -> SettingBuilder {
    builder
        .section(msg!("Theme of Sway Things"))
        .depends_on(GTK_THEME, When::OneOf(&[SWAY_THINGS_THEME]))
}

/// A color of Sway Things' theme, while it has its own.
fn theme_color(key: &'static str, default: Color) -> SettingBuilder {
    Setting::opaque_color(key, Page::AppsLookFeel, default)
        .section(msg!("Theme of Sway Things"))
        .depends_on(THEME_COLORS, When::OneOf(&["own"]))
}

/// The settings of Sway Things' theme ([`crate::look::theme`]).
fn theme_settings() -> Vec<Setting> {
    vec![
        theme_setting(Setting::choice(
            THEME_COLORS,
            Page::AppsLookFeel,
            "own",
            THEME_COLOR_CHOICES,
        ))
        .title(msg!("Colors"))
        .subtitle(msg!("Every other shade is calculated from four colors"))
        .keywords(&[msg!("theme"), msg!("palette"), msg!("color scheme")])
        .build(),
        theme_color(THEME_BACKGROUND, Color::rgb(0x15, 0x15, 0x1a))
            .title(msg!("Background"))
            .subtitle(msg!("The background of the apps’ windows"))
            .keywords(&[msg!("theme"), msg!("color")])
            .build(),
        theme_color(THEME_TEXT, Color::rgb(0xe8, 0xe8, 0xed))
            .title(msg!("Text"))
            .keywords(&[msg!("theme"), msg!("color")])
            .build(),
        theme_color(THEME_ACCENT, Color::rgb(0xb1, 0x62, 0xd5))
            .title(msg!("Accent"))
            .subtitle(msg!("What is selected or switched on"))
            .keywords(&[msg!("theme"), msg!("color"), msg!("highlight")])
            .build(),
        theme_color(THEME_SECOND, Color::rgb(0xb1, 0x62, 0xd5))
            .title(msg!("Second color"))
            .subtitle(msg!("Links, sliders and progress bars"))
            .keywords(&[msg!("theme"), msg!("color"), msg!("highlight")])
            .build(),
        theme_setting(Setting::integer(
            THEME_CORNERS,
            Page::AppsLookFeel,
            8,
            0,
            16,
        ))
        .title(msg!("Corners"))
        .subtitle(msg!("How round buttons and fields are, in pixels"))
        .slider(0.0, 16.0, 1.0)
        .keywords(&[msg!("theme"), msg!("rounded"), msg!("radius")])
        .build(),
        theme_setting(Setting::toggle(THEME_LIBADWAITA, Page::AppsLookFeel, true))
            .title(msg!("Also in libadwaita apps"))
            .subtitle(msg!(
                "Most GNOME apps take no theme, but they take the colors when they start"
            ))
            .keywords(&[msg!("theme"), msg!("gnome"), msg!("gtk")])
            .build(),
    ]
}

/// A theme name GSettings can take and GTK looks up as a directory name.
fn check_theme(name: &str) -> Result<(), ValueError> {
    if name.is_empty()
        || name.len() > MAX_LENGTH
        || name.contains('/')
        || name.chars().any(char::is_control)
    {
        return Err(ValueError::NotAThemeName);
    }
    Ok(())
}

/// A Pango font description GSettings can take; Pango reads anything, so only the form is
/// checked.
fn check_font(font: &str) -> Result<(), ValueError> {
    if font.trim().is_empty() || font.len() > MAX_LENGTH || font.chars().any(char::is_control) {
        return Err(ValueError::NotAFont);
    }
    Ok(())
}

#[expect(
    clippy::too_many_lines,
    reason = "one builder per setting, read best as a list"
)]
pub(super) fn settings() -> Vec<Setting> {
    let mut settings = vec![
        Setting::choice(STYLE, Page::AppsLookFeel, "default", STYLES)
            .section(msg!("Style"))
            .title(msg!("Style"))
            .subtitle(msg!("Light or dark, for the apps that follow it"))
            .keywords(&[
                msg!("dark mode"),
                msg!("light mode"),
                msg!("dark theme"),
                msg!("night"),
                msg!("color scheme"),
                msg!("prefer dark"),
            ])
            .gsettings(INTERFACE, "color-scheme")
            .build(),
        Setting::text(GTK_THEME, Page::AppsLookFeel, "Adwaita")
            .section(msg!("Style"))
            .title(msg!("GTK theme"))
            .subtitle(msg!(
                "For GTK apps without libadwaita, which don't follow the style. Pick a dark theme \
                 for them too."
            ))
            .keywords(&[
                msg!("theme"),
                msg!("gtk"),
                msg!("look"),
                msg!("skin"),
                msg!("widgets"),
            ])
            .check_text(check_theme)
            .gsettings(INTERFACE, "gtk-theme")
            .build(),
        Setting::text(ICON_THEME, Page::AppsLookFeel, "Adwaita")
            .section(msg!("Style"))
            .title(msg!("Icons"))
            .subtitle(msg!("The icons of apps, folders and files"))
            .keywords(&[msg!("icon theme"), msg!("icons"), msg!("symbols")])
            .check_text(check_theme)
            .gsettings(INTERFACE, "icon-theme")
            .build(),
    ];
    settings.extend(theme_settings());
    settings.extend([
        Setting::text("look.font", Page::AppsLookFeel, "Adwaita Sans 11")
            .section(msg!("Fonts"))
            .title(msg!("Interface"))
            .subtitle(msg!("Menus, buttons and labels"))
            .keywords(&[
                msg!("font"),
                msg!("typeface"),
                msg!("text"),
                msg!("interface font"),
            ])
            .font(Font::Any)
            .check_text(check_font)
            .gsettings(INTERFACE, "font-name")
            .build(),
        Setting::text("look.document_font", Page::AppsLookFeel, "Adwaita Sans 12")
            .section(msg!("Fonts"))
            .title(msg!("Documents"))
            .subtitle(msg!("Text you read and write in apps"))
            .keywords(&[
                msg!("font"),
                msg!("typeface"),
                msg!("document font"),
                msg!("reading"),
            ])
            .font(Font::Any)
            .check_text(check_font)
            .gsettings(INTERFACE, "document-font-name")
            .build(),
        Setting::text("look.monospace_font", Page::AppsLookFeel, "Adwaita Mono 11")
            .section(msg!("Fonts"))
            .title(msg!("Monospace"))
            .subtitle(msg!("Terminals and code"))
            .keywords(&[
                msg!("font"),
                msg!("typeface"),
                msg!("monospace font"),
                msg!("fixed width"),
                msg!("terminal"),
                msg!("code"),
            ])
            .font(Font::Monospace)
            .check_text(check_font)
            .gsettings(INTERFACE, "monospace-font-name")
            .build(),
        Setting::decimal(TEXT_SCALE, Page::AppsLookFeel, 1.0, 0.5, 3.0)
            .section(msg!("Fonts"))
            .title(msg!("Text size"))
            .subtitle(msg!("1 is the normal size, 1.25 a quarter larger"))
            .slider(0.5, 3.0, 0.05)
            .keywords(&[
                msg!("larger text"),
                msg!("large text"),
                msg!("text scaling"),
                msg!("font size"),
                msg!("bigger"),
                msg!("zoom"),
                msg!("accessibility"),
            ])
            .gsettings(INTERFACE, "text-scaling-factor")
            .build(),
        Setting::choice(
            ANTIALIASING,
            Page::AppsLookFeel,
            "grayscale",
            ANTIALIASING_MODES,
        )
        .section(msg!("Font Rendering"))
        .title(msg!("Smoothing"))
        .subtitle(msg!("How the edges of letters are smoothed"))
        .keywords(&[
            msg!("antialiasing"),
            msg!("font rendering"),
            msg!("subpixel"),
            msg!("cleartype"),
            msg!("blurry"),
        ])
        .gsettings(INTERFACE, "font-antialiasing")
        .build(),
        Setting::choice("look.hinting", Page::AppsLookFeel, "slight", HINTING_MODES)
            .section(msg!("Font Rendering"))
            .title(msg!("Hinting"))
            .subtitle(msg!(
                "Fits letters to the pixel grid, which makes them sharper but less true to their \
                 shape"
            ))
            .keywords(&[msg!("font rendering"), msg!("sharp"), msg!("crisp")])
            .gsettings(INTERFACE, "font-hinting")
            .build(),
        Setting::choice(
            "look.subpixel_order",
            Page::AppsLookFeel,
            "rgb",
            SUBPIXEL_ORDERS,
        )
        .section(msg!("Font Rendering"))
        .title(msg!("Subpixel order"))
        .subtitle(msg!(
            "The order of the color stripes in a pixel of your display. Most are RGB."
        ))
        .keywords(&[
            msg!("font rendering"),
            msg!("rgb"),
            msg!("bgr"),
            msg!("lcd"),
        ])
        .depends_on(ANTIALIASING, When::OneOf(&["rgba"]))
        .gsettings(INTERFACE, "font-rgba-order")
        .build(),
    ]);
    settings
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn theme_names_are_directory_names() {
        assert_eq!(check_theme("Adwaita-dark"), Ok(()));
        assert_eq!(check_theme("Mint-Y Dark Aqua"), Ok(()));
        for bad in ["", "../etc", "a/b", "line\nbreak", &"x".repeat(256)] {
            assert_eq!(check_theme(bad), Err(ValueError::NotAThemeName), "{bad:?}");
        }
    }

    #[test]
    fn fonts_are_one_line() {
        assert_eq!(check_font("Adwaita Sans 11"), Ok(()));
        assert_eq!(check_font("Noto Sans Bold Italic 10.5"), Ok(()));
        for bad in ["", "  ", "Sans\t11", &"x".repeat(256)] {
            assert_eq!(check_font(bad), Err(ValueError::NotAFont), "{bad:?}");
        }
    }
}
