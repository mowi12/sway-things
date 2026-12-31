// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The icon fonts the bar needs: the glyphs of icon fonts in the module definitions (the
//! stored ones and waybar's defaults, used or not) and an icon font the bar's font names, each
//! checked against the installed fonts with fontconfig (`fc-list`).
//!
//! A glyph is an icon font's when it is in one of Unicode's private use areas. Font Awesome's
//! icons are at U+F000–U+F8FF (the Nerd Fonts copy those of Font Awesome 4 there); the other
//! icons of the Nerd Fonts (Material Design at U+F0001 and up, Powerline, Devicons, …) only come
//! with a Nerd Font. A glyph is missing when no installed icon font covers it: a patched Nerd Font
//! covers what Symbols Nerd Font does, but a text font with signs of its own in the same place
//! (Andika, Awami Nastaliq) doesn't.
//!
//! Because of those text fonts, waybar's stylesheet names an icon font after the font of the text
//! ([`Families`]): left to itself, fontconfig takes any font that has the code point.

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::process::Command;
use std::time::Duration;

use serde_json::Value;

use super::Modules;
use crate::child::output_within_blocking;
use crate::i18n::Text;
use crate::msg;
use crate::packages::{self, Package};

/// An icon font the bar can need.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum IconFont {
    /// The icons of the Nerd Fonts: Symbols Nerd Font, or any patched Nerd Font.
    NerdFont,
    /// Font Awesome, or a Nerd Font, which carries the icons of Font Awesome 4.
    FontAwesome,
}

impl IconFont {
    /// What installs it. Of the Nerd Fonts that is the font with only the symbols.
    pub const fn package(self) -> &'static Package {
        match self {
            Self::NerdFont => &packages::NERD_FONT,
            Self::FontAwesome => &packages::FONT_AWESOME,
        }
    }

    /// Its name, to show.
    pub const fn name(self) -> &'static str {
        self.package().name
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
    /// Font`, `Cascadia Code NF`, `Font Awesome 6 Free`), if it names one.
    pub fn named(family: &str) -> Option<Self> {
        // The short names of the patched fonts, and what Cascadia calls its own.
        let patched = family
            .split_whitespace()
            .any(|word| matches!(word, "NF" | "NFM" | "NFP"));
        let family = family.to_lowercase();
        if patched || family.contains("nerd font") {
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
    /// What the bar shows without the font.
    pub fn describe(&self) -> Text {
        let font = self.font.name();
        match (self.items.is_empty(), &self.family) {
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
        }
    }
}

/// What fonts are installed.
pub trait Fonts {
    /// The families of the installed fonts that have `glyph`; `None` if that can't be told.
    fn covering(&self, glyph: char) -> Option<Vec<String>>;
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
        let own = path.is_none().then(|| std::env::var_os("PATH")).flatten();
        Self {
            program: crate::delegate::find_program("fc-list", path.or(own.as_deref())),
        }
    }

    /// The families `fc-list` lists for `pattern`, each once, every name of a font on its own.
    ///
    /// # Blocking
    ///
    /// Runs `fc-list` and waits for it.
    fn lists(&self, pattern: &str) -> Option<Vec<String>> {
        let program = self.program.as_deref()?;
        let mut fc_list = Command::new(program);
        fc_list.args(["--format", "%{family}\n", pattern]);
        // It may have to read every font first.
        let output = output_within_blocking(fc_list, Duration::from_secs(30)).ok()?;
        if !output.status.success() {
            return None;
        }
        let families: BTreeSet<String> = String::from_utf8_lossy(&output.stdout)
            .lines()
            .flat_map(|line| line.split(','))
            .map(str::trim)
            .filter(|family| !family.is_empty())
            .map(ToOwned::to_owned)
            .collect();
        Some(families.into_iter().collect())
    }
}

impl Fonts for FcList {
    /// # Blocking
    ///
    /// Runs `fc-list` and waits for it.
    fn covering(&self, glyph: char) -> Option<Vec<String>> {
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
        self.lists(&escaped).map(|families| !families.is_empty())
    }
}

/// A glyph only the Nerd Fonts have, and one Font Awesome has too: which icon fonts there are.
const NERD_FONT_GLYPH: char = '\u{f0079}';
/// The battery of Font Awesome 4 and newer.
const FONT_AWESOME_GLYPH: char = '\u{f240}';

/// The font families waybar's stylesheet names, so its icons come from an icon font.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Families {
    /// The family of the desktop's interface font, which the bar has without a font of its own:
    /// a list of families has to begin with it. `None` where it isn't known.
    pub interface: Option<String>,
    /// The installed icon font to take the icons from, if there is one.
    pub icons: Option<String>,
}

impl Families {
    /// The families of this computer: the interface font GSettings has, and the icon font
    /// `fc-list` lists.
    ///
    /// # Blocking
    ///
    /// Reads GSettings and runs `fc-list`.
    pub fn read() -> Self {
        use crate::gsettings::{GSettingsStore as _, Gio, INTERFACE};
        use crate::registry::{GSettingsKey, Value as Setting};
        let key = GSettingsKey {
            schema: INTERFACE,
            key: "font-name",
        };
        let interface = match Gio.value(key) {
            Some(Setting::Text(font)) => super::style::css_font(&font).map(|font| font.family),
            _ => None,
        };
        Self {
            interface: interface.filter(|family| !family.is_empty()),
            icons: Self::icons_of(&FcList::new(None)),
        }
    }

    /// The icon font of `fonts` to take the icons from: a Nerd Font, which has them all, else
    /// Font Awesome. Of the Nerd Fonts the one with only the symbols, else a patched one, best
    /// one whose icons are as wide as they are drawn.
    ///
    /// # Blocking
    ///
    /// Waits for what tells the installed fonts (`fc-list`).
    fn icons_of(fonts: &dyn Fonts) -> Option<String> {
        let rank = |family: &String| match family.as_str() {
            "Symbols Nerd Font" => 0,
            "Symbols Nerd Font Mono" => 1,
            name if name.ends_with("Nerd Font Propo") => 2,
            name if name.ends_with("Nerd Font") => 3,
            name if name.contains("Nerd Font") => 4,
            _ => 5,
        };
        [
            (NERD_FONT_GLYPH, IconFont::NerdFont),
            (FONT_AWESOME_GLYPH, IconFont::FontAwesome),
        ]
        .into_iter()
        .find_map(|(glyph, font)| {
            fonts
                .covering(glyph)?
                .into_iter()
                .filter(|family| IconFont::named(family) == Some(font))
                .min_by_key(rank)
        })
    }

    /// The families for text in the families `text` (comma-separated; empty for the interface
    /// font), followed by the icon font; empty where there is nothing to add to them.
    pub fn after(&self, text: &str) -> String {
        let text = match text.trim() {
            "" => self.interface.as_deref().unwrap_or("sans-serif"),
            text => text,
        };
        match &self.icons {
            Some(icons) if !text.split(',').any(|family| family.trim() == icons) => {
                format!("{text}, {icons}")
            }
            _ => String::new(),
        }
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
/// # Blocking
///
/// Asks `fonts` once per glyph and family; [`FcList`] runs `fc-list` for each.
pub fn missing(modules: &Modules, font: Option<&str>, fonts: &dyn Fonts) -> Vec<Missing> {
    let mut found: BTreeMap<IconFont, Missing> = BTreeMap::new();
    let mut known: BTreeMap<char, bool> = BTreeMap::new();
    let families = font
        .and_then(super::style::css_font)
        .map(|font| font.family)
        .unwrap_or_default();
    // The bar's own font counts whatever its name: it may be one the user patched.
    let has_icons = |family: &String| {
        IconFont::named(family).is_some() || families.split(',').any(|own| own.trim() == family)
    };
    for (name, definition) in modules.all_definitions() {
        let mut used = BTreeSet::new();
        glyphs(&Value::Object(definition), &mut used);
        for glyph in used {
            let covered = if let Some(covered) = known.get(&glyph) {
                *covered
            } else {
                let Some(covering) = fonts.covering(glyph) else {
                    return Vec::new();
                };
                let covered = covering.iter().any(has_icons);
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
        fn covering(&self, glyph: char) -> Option<Vec<String>> {
            let covered = self.glyphs.contains(&glyph);
            Some(if covered {
                vec!["Some Text Font".to_owned(), "Patched Nerd Font".to_owned()]
            } else {
                // A text font with a sign of its own there.
                vec!["Andika".to_owned()]
            })
        }
        fn has_family(&self, family: &str) -> Option<bool> {
            Some(self.families.contains(&family))
        }
    }

    /// Fonts that can't be told.
    struct Unknown;

    impl Fonts for Unknown {
        fn covering(&self, _: char) -> Option<Vec<String>> {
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
        assert_eq!(
            IconFont::named("Cascadia Code NF"),
            Some(IconFont::NerdFont)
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
                .covering(NERD)
                .is_none()
        );
    }

    /// Fonts of these families, each with the glyphs given.
    struct Installed(Vec<(&'static str, Vec<char>)>);

    impl Fonts for Installed {
        fn covering(&self, glyph: char) -> Option<Vec<String>> {
            let covering = self.0.iter().filter(|(_, glyphs)| glyphs.contains(&glyph));
            Some(covering.map(|(name, _)| (*name).to_owned()).collect())
        }
        fn has_family(&self, family: &str) -> Option<bool> {
            Some(self.0.iter().any(|(name, _)| *name == family))
        }
    }

    #[test]
    fn without_a_path_the_one_of_the_program_is_searched() {
        let path = std::env::var_os("PATH");
        assert_eq!(
            FcList::new(None).program,
            FcList::new(path.as_deref()).program
        );
        assert_eq!(
            FcList::new(None).program.is_some(),
            crate::delegate::find_program("fc-list", path.as_deref()).is_some()
        );
    }

    #[test]
    fn the_icons_come_from_an_icon_font() {
        let both = vec![NERD_FONT_GLYPH, FONT_AWESOME_GLYPH];
        let icons = |installed: &[&'static str]| {
            Families::icons_of(&Installed(
                installed.iter().map(|name| (*name, both.clone())).collect(),
            ))
        };
        assert_eq!(
            icons(&[
                "Andika",
                "Cascadia Code NF",
                "Hack Nerd Font",
                "Hack Nerd Font Propo"
            ]),
            Some("Hack Nerd Font Propo".to_owned())
        );
        assert_eq!(
            icons(&["Hack Nerd Font Propo", "Symbols Nerd Font"]),
            Some("Symbols Nerd Font".to_owned())
        );
        // Text fonts with signs of their own at the same code points.
        assert_eq!(icons(&["Andika", "Awami Nastaliq"]), None);
        let awesome = Installed(vec![
            ("Andika", vec![FONT_AWESOME_GLYPH]),
            ("Font Awesome 6 Free", vec![FONT_AWESOME_GLYPH]),
        ]);
        assert_eq!(
            Families::icons_of(&awesome),
            Some("Font Awesome 6 Free".to_owned())
        );
        assert_eq!(Families::icons_of(&Unknown), None);
    }

    #[test]
    fn the_icon_font_comes_after_the_font_of_the_text() {
        let families = Families {
            interface: Some("Inter".to_owned()),
            icons: Some("Symbols Nerd Font".to_owned()),
        };
        assert_eq!(families.after(""), "Inter, Symbols Nerd Font");
        assert_eq!(families.after("Noto Sans"), "Noto Sans, Symbols Nerd Font");
        assert_eq!(families.after("Noto Sans, Symbols Nerd Font"), "");
        assert_eq!(Families::default().after("Noto Sans"), "");
    }
}
