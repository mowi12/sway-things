// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Settings of the Apps Look & Feel page: what GTK apps, libadwaita apps and the browsers read
//! from GSettings (`org.gnome.desktop.interface`) instead of asking sway. None of them has a sway
//! directive: each is copied to its GSettings key ([`crate::gsettings`]), and a row without a
//! stored value shows what GSettings has now.
//!
//! The defaults are those of the schema in `gsettings-desktop-schemas` 48 (Debian 13), shown
//! only where GSettings can't be read.
//!
//! Qt apps read no GSettings: the look of Qt apps ([`QT_THEME`]) is the platform theme and the
//! style they are told in Sway Things' environment.d file ([`crate::environment`]).

use super::environment::Variable;
use super::night_light::check_time;
use super::{Apply, Choice, Font, Page, Setting, Value, ValueError, When};
use crate::msg;

/// The schema of the keys GTK apps read for their look: cursor, theme, icons, fonts, style.
pub const INTERFACE: &str = "org.gnome.desktop.interface";

/// The longest theme name or font description taken; GSettings itself has no limit.
const MAX_LENGTH: usize = 255;

/// The GTK theme.
pub const GTK_THEME: &str = "look.gtk_theme";
/// The icon theme.
pub const ICON_THEME: &str = "look.icon_theme";
/// Light, dark, or both in turn ([`AUTOMATIC`]).
pub const STYLE: &str = "look.style";
/// The choice of [`STYLE`] that follows the time of day. GSettings doesn't know it: it gets light
/// or dark, whichever it is time for ([`crate::look::schedule`]).
pub const AUTOMATIC: &str = "auto";
/// The choice of [`STYLE`] for light, as GSettings calls it.
pub const LIGHT: &str = "prefer-light";
/// The choice of [`STYLE`] for dark, as GSettings calls it.
pub const DARK: &str = "prefer-dark";
/// What the automatic style goes by: `sunset` or `times`.
pub const SCHEDULE: &str = "look.schedule";
/// When it turns dark with fixed times, `HH:MM`.
pub const DARK_FROM: &str = "look.dark_from";
/// When it turns light again with fixed times, `HH:MM`.
pub const DARK_TO: &str = "look.dark_to";
/// The GTK theme of the automatic style while it is light.
pub const GTK_THEME_LIGHT: &str = "look.gtk_theme_light";
/// The GTK theme of the automatic style while it is dark.
pub const GTK_THEME_DARK: &str = "look.gtk_theme_dark";
const ANTIALIASING: &str = "look.antialiasing";
/// The text size.
pub const TEXT_SCALE: &str = "look.text_scale";
/// The look of Qt apps: the platform theme, and the style for Kvantum.
pub const QT_THEME: &str = "look.qt_theme";

/// The variable that names the platform theme Qt loads.
pub const PLATFORM_THEME: &str = "QT_QPA_PLATFORMTHEME";
/// The variable that names the style every Qt app uses.
pub const STYLE_OVERRIDE: &str = "QT_STYLE_OVERRIDE";

/// The choices of [`QT_THEME`]; `default` writes nothing, so Qt picks by itself.
pub const QT_THEMES: &[Choice] = &[
    // TRANSLATORS: Qt apps look as Qt makes them without a theme set.
    Choice::new("default", msg!("Qt's own")),
    Choice::new("portal", msg!("Follow the style")),
    Choice::new("gtk", msg!("Like GTK apps")),
    Choice::new("qtct", msg!("qt5ct and qt6ct")),
    Choice::new("kvantum", msg!("Kvantum")),
];

const STYLES: &[Choice] = &[
    // TRANSLATORS: No light or dark style asked for: apps choose, most of them light.
    Choice::new("default", msg!("No preference")),
    Choice::new(LIGHT, msg!("Light")),
    Choice::new(DARK, msg!("Dark")),
    // TRANSLATORS: The style that is light by day and dark at night.
    Choice::new(AUTOMATIC, msg!("Automatic")),
];

const SCHEDULES: &[Choice] = &[
    Choice::new("sunset", msg!("Sunset to sunrise")),
    Choice::new("times", msg!("Fixed times")),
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

/// The variables of the choice in `value`:
///
/// - `portal`: `xdgdesktopportal`, which takes the light or dark style from the Settings portal
///   (Qt 6) and opens the portal's file dialogs;
/// - `gtk`: `gtk3`, the colors of the GTK theme (Qt 6.5 and later) and GTK's dialogs;
/// - `qtct`: `qt5ct`, which qt5ct (Qt 5) and qt6ct (Qt 6) both answer to;
/// - `kvantum`: the style `kvantum` with the portal's platform theme. The theme chosen in Kvantum
///   Manager decides whether it is dark.
fn qt_theme(value: &Value) -> Vec<Variable> {
    let Value::Choice(id) = value else {
        return Vec::new();
    };
    let theme = |name: &str| Variable::literal(PLATFORM_THEME, name);
    match id.as_str() {
        "portal" => vec![theme("xdgdesktopportal")],
        "gtk" => vec![theme("gtk3")],
        "qtct" => vec![theme("qt5ct")],
        "kvantum" => vec![
            theme("xdgdesktopportal"),
            Variable::literal(STYLE_OVERRIDE, "kvantum"),
        ],
        _ => Vec::new(),
    }
}

/// Whether GSettings gets the value of `key` from the time of day instead of the settings, with
/// `style` stored for [`STYLE`].
pub fn follows_the_time(key: &str, style: Option<&Value>) -> bool {
    (key == STYLE || key == GTK_THEME)
        && matches!(style, Some(Value::Choice(id)) if id == AUTOMATIC)
}

pub(super) fn settings() -> Vec<Setting> {
    let mut settings = style();
    settings.extend(themes());
    settings.extend(fonts());
    settings
}

/// The style, and what the automatic one goes by.
fn style() -> Vec<Setting> {
    let page = Page::AppsLookFeel;
    let automatic = When::OneOf(&[AUTOMATIC]);
    let times = When::OneOf(&["times"]);
    vec![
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
                msg!("automatic"),
                msg!("sunset"),
                msg!("darkman"),
            ])
            .gsettings(INTERFACE, "color-scheme")
            .build(),
        Setting::choice(SCHEDULE, page, "sunset", SCHEDULES)
            .section(msg!("Style"))
            .title(msg!("Schedule"))
            .subtitle(msg!("When the style is dark"))
            .depends_on(STYLE, automatic)
            .keywords(&[
                msg!("schedule"),
                msg!("sunset"),
                msg!("sunrise"),
                msg!("time"),
            ])
            .build(),
        Setting::text(DARK_FROM, page, "20:00")
            .section(msg!("Style"))
            .title(msg!("From"))
            .subtitle(msg!("When it turns dark, as HH:MM"))
            .check_text(check_time)
            .depends_on(SCHEDULE, times)
            .keywords(&[msg!("time"), msg!("evening")])
            .build(),
        Setting::text(DARK_TO, page, "07:00")
            .section(msg!("Style"))
            .title(msg!("To"))
            .subtitle(msg!("When it turns light again, as HH:MM"))
            .check_text(check_time)
            .depends_on(SCHEDULE, times)
            .keywords(&[msg!("time"), msg!("morning")])
            .build(),
        Setting::text(GTK_THEME_LIGHT, page, "Adwaita")
            .section(msg!("Style"))
            .title(msg!("Light GTK theme"))
            .subtitle(msg!(
                "By day, for GTK apps that don\u{2019}t follow the style"
            ))
            .keywords(&[msg!("theme"), msg!("gtk")])
            .check_text(check_theme)
            .depends_on(STYLE, automatic)
            .build(),
        Setting::text(GTK_THEME_DARK, page, "Adwaita-dark")
            .section(msg!("Style"))
            .title(msg!("Dark GTK theme"))
            .subtitle(msg!(
                "At night, for GTK apps that don\u{2019}t follow the style"
            ))
            .keywords(&[msg!("theme"), msg!("gtk"), msg!("dark theme")])
            .check_text(check_theme)
            .depends_on(STYLE, automatic)
            .build(),
    ]
}

/// The themes of GTK and Qt apps, and the icons.
fn themes() -> Vec<Setting> {
    vec![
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
            .depends_on(STYLE, When::NoneOf(&[AUTOMATIC]))
            .gsettings(INTERFACE, "gtk-theme")
            .build(),
        Setting::choice(QT_THEME, Page::AppsLookFeel, "default", QT_THEMES)
            .section(msg!("Style"))
            .title(msg!("Qt apps"))
            .subtitle(msg!(
                "Sets QT_QPA_PLATFORMTHEME. \u{201c}Follow the style\u{201d} turns Qt 6 apps dark \
                 with the style."
            ))
            .apply(Apply::Relogin)
            .environment(&[PLATFORM_THEME, STYLE_OVERRIDE], qt_theme)
            .keywords(&[
                msg!("QT_QPA_PLATFORMTHEME"),
                msg!("QT_STYLE_OVERRIDE"),
                msg!("Qt"),
                msg!("KDE apps"),
                msg!("qt5ct"),
                msg!("qt6ct"),
                msg!("Kvantum"),
                msg!("dark mode"),
                msg!("theme"),
            ])
            .build(),
        Setting::text(ICON_THEME, Page::AppsLookFeel, "Adwaita")
            .section(msg!("Style"))
            .title(msg!("Icons"))
            .subtitle(msg!("The icons of apps, folders and files"))
            .keywords(&[msg!("icon theme"), msg!("icons"), msg!("symbols")])
            .check_text(check_theme)
            .gsettings(INTERFACE, "icon-theme")
            .build(),
    ]
}

/// The fonts and how they are drawn.
#[expect(
    clippy::too_many_lines,
    reason = "one builder per setting, read best as a list"
)]
fn fonts() -> Vec<Setting> {
    vec![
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
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_qt_theme_names_its_plugin() {
        let variables = |id: &str| -> Vec<(String, String)> {
            qt_theme(&Value::Choice(id.to_owned()))
                .into_iter()
                .map(|variable| (variable.name, variable.value))
                .collect()
        };
        let theme = |name: &str| (PLATFORM_THEME.to_owned(), name.to_owned());
        assert_eq!(variables("default"), []);
        assert_eq!(variables("portal"), [theme("xdgdesktopportal")]);
        assert_eq!(variables("gtk"), [theme("gtk3")]);
        assert_eq!(variables("qtct"), [theme("qt5ct")]);
        assert_eq!(
            variables("kvantum"),
            [
                theme("xdgdesktopportal"),
                (STYLE_OVERRIDE.to_owned(), "kvantum".to_owned())
            ]
        );
        assert_eq!(variables("unknown"), []);
    }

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
        assert_eq!(check_font(&"x".repeat(255)), Ok(()));
        for bad in ["", "  ", "Sans\t11", &"x".repeat(256)] {
            assert_eq!(check_font(bad), Err(ValueError::NotAFont), "{bad:?}");
        }
    }
}
