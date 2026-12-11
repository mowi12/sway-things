// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The icon fonts the bar needs: the glyphs of icon fonts in the module definitions (the
//! stored ones and waybar's defaults, used or not) and an icon font the bar's font names, each
//! checked against the installed fonts with fontconfig (`fc-list`).
//!
//! A glyph is an icon font's when it is in one of Unicode's private use areas. Font Awesome's
//! icons are at U+F000–U+F8FF (the Nerd Fonts copy those of Font Awesome 4 there); the other
//! icons of the Nerd Fonts (Material Design at U+F0001 and up, Powerline, Devicons, …) only come
//! with a Nerd Font. A glyph is missing when no installed font covers it, whichever font that is:
//! a patched Nerd Font covers what Symbols Nerd Font does.

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::process::Command;

use serde_json::Value;

use super::Modules;
use crate::i18n::Text;
use crate::msg;
use crate::packages::Manager;

/// An icon font the bar can need.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum IconFont {
    /// The icons of the Nerd Fonts: Symbols Nerd Font, or any patched Nerd Font.
    NerdFont,
    /// Font Awesome, or a Nerd Font, which carries the icons of Font Awesome 4.
    FontAwesome,
}

impl IconFont {
    /// Its name, to show.
    pub const fn name(self) -> &'static str {
        match self {
            Self::NerdFont => "Symbols Nerd Font",
            Self::FontAwesome => "Font Awesome",
        }
    }

    /// Its home, where to get it where no package has it.
    pub const fn home(self) -> &'static str {
        match self {
            Self::NerdFont => "https://www.nerdfonts.com",
            Self::FontAwesome => "https://fontawesome.com",
        }
    }

    /// The package of the distribution of `manager` that installs it, where one does: Debian 13
    /// and Ubuntu 26.04 have no Nerd Font, Fedora has only patched ones.
    pub const fn package(self, manager: Manager) -> Option<&'static str> {
        match (self, manager) {
            (Self::NerdFont, Manager::Pacman) => Some("ttf-nerd-fonts-symbols"),
            (Self::NerdFont, Manager::Zypper) => Some("nerdfonts-symbolsonly-fonts"),
            (Self::NerdFont, Manager::Apt | Manager::Dnf) => None,
            (Self::FontAwesome, Manager::Pacman) => Some("otf-font-awesome"),
            (Self::FontAwesome, Manager::Zypper) => Some("fontawesome-fonts"),
            (Self::FontAwesome, Manager::Dnf) => Some("fontawesome-fonts-all"),
            (Self::FontAwesome, Manager::Apt) => Some("fonts-font-awesome"),
        }
    }

    /// The icon font `glyph` belongs to, if it is one's.
    pub fn of(glyph: char) -> Option<Self> {
        match u32::from(glyph) {
            0xF000..=0xF8FF => Some(Self::FontAwesome),
            0xE000..=0xEFFF | 0xF_0000..=0x10_FFFD => Some(Self::NerdFont),
            _ => None,
        }
    }

    /// The icon font a family of a font description names (`Symbols Nerd Font`, `FiraCode Nerd
    /// Font`, `Font Awesome 6 Free`), if it names one.
    pub fn named(family: &str) -> Option<Self> {
        let family = family.to_lowercase();
        if family.contains("nerd font") {
            Some(Self::NerdFont)
        } else if family.contains("font awesome") || family.contains("fontawesome") {
            Some(Self::FontAwesome)
        } else {
            None
        }
    }
}

/// An icon font that isn't installed, and what needs it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Missing {
    /// The font.
    pub font: IconFont,
    /// The modules whose definitions show its glyphs, by name.
    pub items: Vec<String>,
    /// The family of the bar's font that names it, if it does.
    pub family: Option<String>,
}

impl Missing {
    /// What the bar shows without the font, and how to install it on the distribution of
    /// `manager`: its package, else where to get it.
    pub fn describe(&self, manager: Option<Manager>) -> (Text, Text) {
        let font = self.font.name();
        let message = match (self.items.is_empty(), &self.family) {
            (false, _) => Text::new(msg!(
                "The bar shows icons of {font}, which isn't installed, so {items} show boxes."
            ))
            .arg("font", font)
            .text("items", Text::data(self.items.join(", "))),
            (true, Some(family)) => Text::new(msg!(
                "The bar's font names {family}, which isn't installed, so its icons show as boxes."
            ))
            .text("family", Text::data(family.clone())),
            (true, None) => {
                Text::new(msg!("The bar needs {font}, which isn't installed.")).arg("font", font)
            }
        };
        let package = manager.and_then(|manager| Some((manager, self.font.package(manager)?)));
        let hint = match (package, self.font) {
            (Some((manager, package)), _) => Text::new(msg!("Install it: {command}"))
                .arg("command", manager.install_command(&[package])),
            (None, IconFont::FontAwesome) => {
                Text::new(msg!("Install Font Awesome from {home}, or a Nerd Font."))
                    .arg("home", self.font.home())
            }
            (None, IconFont::NerdFont) => Text::new(msg!("Install {font} from {home}."))
                .arg("font", font)
                .arg("home", self.font.home()),
        };
        (message, hint)
    }
}

/// What fonts are installed.
pub trait Fonts {
    /// Whether an installed font has `glyph`; `None` if that can't be told.
    fn covers(&self, glyph: char) -> Option<bool>;
    /// Whether a font of `family` is installed; `None` if that can't be told.
    fn has_family(&self, family: &str) -> Option<bool>;
}

/// The installed fonts as fontconfig's `fc-list` lists them.
#[derive(Debug, Clone)]
pub struct FcList {
    program: Option<PathBuf>,
}

impl FcList {
    /// `fc-list` from `path` (`$PATH` when `None`); without it nothing can be told.
    pub fn new(path: Option<&std::ffi::OsStr>) -> Self {
        Self {
            program: crate::delegate::find_program("fc-list", path),
        }
    }

    /// Whether `fc-list` lists a font for `pattern`.
    ///
    /// # Blocking
    ///
    /// Runs `fc-list` and waits for it.
    fn lists(&self, pattern: &str) -> Option<bool> {
        let program = self.program.as_deref()?;
        let output = Command::new(program)
            .args(["--format", "%{family}\n", pattern])
            .output()
            .ok()?;
        output
            .status
            .success()
            .then(|| !output.stdout.trim_ascii().is_empty())
    }
}

impl Fonts for FcList {
    /// # Blocking
    ///
    /// Runs `fc-list` and waits for it.
    fn covers(&self, glyph: char) -> Option<bool> {
        self.lists(&format!(":charset={:x}", u32::from(glyph)))
    }

    /// # Blocking
    ///
    /// Runs `fc-list` and waits for it.
    fn has_family(&self, family: &str) -> Option<bool> {
        // A pattern's special characters are escaped with a backslash.
        let mut escaped = String::new();
        for char in family.chars() {
            if matches!(char, '\\' | '-' | ':' | ',') {
                escaped.push('\\');
            }
            escaped.push(char);
        }
        self.lists(&escaped)
    }
}

/// The glyphs of icon fonts in every text of `value`.
fn glyphs(value: &Value, found: &mut BTreeSet<char>) {
    match value {
        Value::String(text) => {
            found.extend(text.chars().filter(|char| IconFont::of(*char).is_some()));
        }
        Value::Array(values) => values.iter().for_each(|value| glyphs(value, found)),
        Value::Object(map) => map.values().for_each(|value| glyphs(value, found)),
        Value::Null | Value::Bool(_) | Value::Number(_) => {}
    }
}

/// The icon fonts the bar needs that aren't installed: for the glyphs of every module
/// definition of `modules` and of waybar's defaults, and for the families of the bar's `font`
/// (a font description such as `Noto Sans, Symbols Nerd Font 12px`) that name an icon font.
/// Nothing where `fonts` can't tell.
///
/// Asks `fonts` once per glyph and family; [`FcList`] runs `fc-list` for each, so call it with
/// that off the main context and out of an `async fn`.
pub fn missing(modules: &Modules, font: Option<&str>, fonts: &dyn Fonts) -> Vec<Missing> {
    let mut found: BTreeMap<IconFont, Missing> = BTreeMap::new();
    let mut known: BTreeMap<char, bool> = BTreeMap::new();
    for (name, definition) in modules.all_definitions() {
        let mut used = BTreeSet::new();
        glyphs(&Value::Object(definition), &mut used);
        for glyph in used {
            let covered = if let Some(covered) = known.get(&glyph) {
                *covered
            } else {
                let Some(covered) = fonts.covers(glyph) else {
                    return Vec::new();
                };
                known.insert(glyph, covered);
                covered
            };
            let Some(icon_font) = IconFont::of(glyph).filter(|_| !covered) else {
                continue;
            };
            let entry = found.entry(icon_font).or_insert_with(|| Missing {
                font: icon_font,
                items: Vec::new(),
                family: None,
            });
            if !entry.items.contains(&name) {
                entry.items.push(name.clone());
            }
        }
    }
    let families = font
        .and_then(super::style::css_font)
        .map(|font| font.family)
        .unwrap_or_default();
    for family in families.split(',').map(str::trim) {
        let Some(icon_font) = IconFont::named(family) else {
            continue;
        };
        if fonts.has_family(family) == Some(false) {
            found
                .entry(icon_font)
                .or_insert_with(|| Missing {
                    font: icon_font,
                    items: Vec::new(),
                    family: None,
                })
                .family = Some(family.to_owned());
        }
    }
    found.into_values().collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Fonts that cover the glyphs and families given.
    struct Fake {
        glyphs: Vec<char>,
        families: Vec<&'static str>,
    }

    impl Fonts for Fake {
        fn covers(&self, glyph: char) -> Option<bool> {
            Some(self.glyphs.contains(&glyph))
        }
        fn has_family(&self, family: &str) -> Option<bool> {
            Some(self.families.contains(&family))
        }
    }

    /// Fonts that can't be told.
    struct Unknown;

    impl Fonts for Unknown {
        fn covers(&self, _: char) -> Option<bool> {
            None
        }
        fn has_family(&self, _: &str) -> Option<bool> {
            None
        }
    }

    fn modules(text: &str) -> Modules {
        let mut modules = Modules::default();
        let Ok(Value::Object(definitions)) = serde_json::from_str::<Value>(text) else {
            panic!("not an object: {text}");
        };
        for (name, definition) in definitions {
            let Value::Object(definition) = definition else {
                panic!("not an object: {name}");
            };
            modules.set(&name, definition);
        }
        modules
    }

    const NERD: char = '\u{f0150}';
    const AWESOME: char = '\u{f017}';

    #[test]
    fn glyphs_belong_to_their_icon_font() {
        assert_eq!(IconFont::of(NERD), Some(IconFont::NerdFont));
        assert_eq!(IconFont::of('\u{e0b0}'), Some(IconFont::NerdFont));
        assert_eq!(IconFont::of(AWESOME), Some(IconFont::FontAwesome));
        assert_eq!(IconFont::of('a'), None);
        assert_eq!(IconFont::of('♪'), None);
        assert_eq!(
            IconFont::named("FiraCode Nerd Font"),
            Some(IconFont::NerdFont)
        );
        assert_eq!(
            IconFont::named("Font Awesome 6 Free"),
            Some(IconFont::FontAwesome)
        );
        assert_eq!(IconFont::named("Noto Sans"), None);
    }

    #[test]
    fn a_missing_font_names_the_items_that_need_it() {
        let modules = modules(&format!(
            r#"{{"custom/a": {{"format": "{NERD} {{}}"}},
                "custom/b": {{"format-icons": ["{NERD}", "x"]}},
                "custom/c": {{"format": "{AWESOME}"}},
                "custom/plain": {{"format": "{{}} %"}}}}"#
        ));
        // Font Awesome is there: only the Nerd Font's glyph is missing. waybar's defaults use
        // Font Awesome's too, which the fake covers when asked.
        let defaults: Vec<char> = Modules::default()
            .all_definitions()
            .into_iter()
            .flat_map(|(_, definition)| {
                let mut found = BTreeSet::new();
                glyphs(&Value::Object(definition), &mut found);
                found
            })
            .collect();
        let mut covered = defaults;
        covered.push(AWESOME);
        covered.retain(|glyph| *glyph != NERD);
        let fonts = Fake {
            glyphs: covered,
            families: vec![],
        };
        let missing = missing(&modules, None, &fonts);
        assert_eq!(
            missing,
            [Missing {
                font: IconFont::NerdFont,
                items: vec!["custom/a".to_owned(), "custom/b".to_owned()],
                family: None,
            }]
        );
    }

    #[test]
    fn nothing_is_missing_where_every_glyph_has_a_font() {
        let modules = modules(&format!(r#"{{"custom/a": {{"format": "{NERD}"}}}}"#));
        let all = Fake {
            glyphs: (0xE000..=0xF8FF)
                .chain(0xF_0000..=0xF_FFFF)
                .filter_map(char::from_u32)
                .collect(),
            families: vec!["Symbols Nerd Font"],
        };
        assert_eq!(
            missing(&modules, Some("Noto Sans, Symbols Nerd Font 12px"), &all),
            []
        );
    }

    #[test]
    fn a_look_names_a_family_that_isnt_installed() {
        let all = Fake {
            glyphs: (0xE000..=0xF8FF)
                .chain(0xF_0000..=0xF_FFFF)
                .filter_map(char::from_u32)
                .collect(),
            families: vec!["Noto Sans"],
        };
        let missing = missing(
            &Modules::default(),
            Some("Noto Sans, Symbols Nerd Font 12px"),
            &all,
        );
        assert_eq!(
            missing,
            [Missing {
                font: IconFont::NerdFont,
                items: vec![],
                family: Some("Symbols Nerd Font".to_owned()),
            }]
        );
    }

    #[test]
    fn nothing_is_said_when_fonts_cant_be_told() {
        let modules = modules(&format!(r#"{{"custom/a": {{"format": "{NERD}"}}}}"#));
        assert_eq!(
            missing(&modules, Some("Symbols Nerd Font 12px"), &Unknown),
            []
        );
        assert!(
            FcList::new(Some(std::ffi::OsStr::new("")))
                .covers(NERD)
                .is_none()
        );
    }

    #[test]
    fn every_distribution_has_font_awesome_but_not_every_one_a_nerd_font() {
        for manager in Manager::ALL {
            assert!(IconFont::FontAwesome.package(manager).is_some());
        }
        assert_eq!(IconFont::NerdFont.package(Manager::Apt), None);
        assert_eq!(
            IconFont::NerdFont.package(Manager::Pacman),
            Some("ttf-nerd-fonts-symbols")
        );
    }
}
