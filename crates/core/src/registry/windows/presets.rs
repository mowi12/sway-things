// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-FileCopyrightText: 2021 Catppuccin
// SPDX-FileCopyrightText: 2016-present Sven Greb
// SPDX-FileCopyrightText: morhetz
// SPDX-FileCopyrightText: 2018 Dracula Theme
// SPDX-FileCopyrightText: 2011 Ethan Schoonover
// SPDX-License-Identifier: GPL-3.0-or-later AND MIT

//! Color presets for the windows: known palettes that set every color of the window states and
//! of the focused tab title at once. Only colors are taken from each palette, under its MIT
//! license ([`Source`]); the names are the palettes' own.
//!
//! A preset is in use while every one of its colors is the value in effect: changing a single
//! color afterwards makes them custom colors.

use super::{STATES, TAB_TITLE};
use crate::command::Color;
use crate::i18n::Msg;
use crate::msg;
use crate::registry::Value;

/// Where the colors of a preset come from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    /// the window colors of Catppuccin for i3 (`themes/catppuccin-<flavor>`), MIT, © 2021 Catppuccin: <https://github.com/catppuccin/i3>. It sets no focused tab title, so that one is the inactive window's, as sway draws it unset.
    Catppuccin,
    /// colors of the Nord palette, MIT, © 2016-present Sven Greb: <https://github.com/nordtheme/nord>; assigned here: nord8 focused, nord3 inactive, nord1 unfocused, nord11 urgent.
    Nord,
    /// colors of the gruvbox palette (medium contrast), MIT/X11, by morhetz: <https://github.com/morhetz/gruvbox>; assigned here: yellow focused, bg2 inactive, bg1 unfocused, red urgent.
    Gruvbox,
    /// the window colors of Dracula for i3 (`.config/i3/config`), MIT, © 2018 Dracula Theme: <https://github.com/dracula/i3>. It sets no focused tab title, so that one is the inactive window's.
    Dracula,
    /// colors of the Solarized palette, MIT, © 2011 Ethan Schoonover: <https://github.com/altercation/solarized>; assigned here: blue focused, base02/base2 inactive, base03/base3 unfocused, red urgent.
    Solarized,
}

impl Source {
    /// The palette's home.
    pub const fn url(self) -> &'static str {
        match self {
            Self::Catppuccin => "https://github.com/catppuccin/i3",
            Self::Nord => "https://github.com/nordtheme/nord",
            Self::Gruvbox => "https://github.com/morhetz/gruvbox",
            Self::Dracula => "https://github.com/dracula/i3",
            Self::Solarized => "https://github.com/altercation/solarized",
        }
    }
}

/// A palette for the windows.
#[derive(Debug)]
pub struct Preset {
    /// Its stable identifier.
    pub id: &'static str,
    /// Its name, the palette's own.
    pub title: Msg,
    /// Where its colors come from.
    pub source: Source,
    /// The five colors of each window state, in the order of the page (focused, inactive,
    /// unfocused, urgent): title bar border, background and text, split indicator, border.
    states: [[Color; 5]; 4],
    /// The title bar border, background and text of the focused tab title.
    tab_title: [Color; 3],
}

impl Preset {
    /// Every color of the preset by its setting.
    pub fn values(&self) -> Vec<(&'static str, Value)> {
        settings(&self.states, self.tab_title)
    }

    /// The colors that show what the preset looks like ([`swatches`]).
    pub fn swatches(&self) -> [Color; 4] {
        swatches(&self.states)
    }

    /// Whether every color of the preset is `value` of its setting.
    pub fn is_in_use(&self, value: impl Fn(&'static str) -> Option<Value>) -> bool {
        self.values()
            .into_iter()
            .all(|(key, color)| value(key) == Some(color))
    }
}

/// The colors that show what `states` look like: the focused window's border, title bar background
/// and text, and the unfocused window's title bar background.
pub(crate) fn swatches(states: &[[Color; 5]; 4]) -> [Color; 4] {
    let [focused, _, unfocused, _] = states;
    [focused[4], focused[1], focused[2], unfocused[1]]
}

/// The colors `states` of the window states, each in the order of [`Preset`], and the ones of the
/// focused tab title by their settings.
pub(crate) fn settings(
    states: &[[Color; 5]; 4],
    tab_title: [Color; 3],
) -> Vec<(&'static str, Value)> {
    STATES
        .iter()
        .zip(states)
        .flat_map(|(state, colors)| state.keys.into_iter().zip(*colors))
        .chain(TAB_TITLE.into_iter().zip(tab_title))
        .map(|(key, color)| (key, Value::Color(color)))
        .collect()
}

/// The settings a preset sets: the colors of every window state and of the focused tab title.
pub fn keys() -> impl Iterator<Item = &'static str> {
    STATES.iter().flat_map(|state| state.keys).chain(TAB_TITLE)
}

/// The preset in use, if every color of one is `value` of its setting.
pub fn in_use(value: impl Fn(&'static str) -> Option<Value>) -> Option<&'static Preset> {
    PRESETS.iter().find(|preset| preset.is_in_use(&value))
}

/// The presets, in the order of the page.
pub static PRESETS: [Preset; 10] = [
    Preset {
        id: "catppuccin-latte",
        title: msg!("Catppuccin Latte"),
        source: Source::Catppuccin,
        states: [
            [
                Color::rgb(0x72, 0x87, 0xfd),
                Color::rgb(0xef, 0xf1, 0xf5),
                Color::rgb(0x4c, 0x4f, 0x69),
                Color::rgb(0xdc, 0x8a, 0x78),
                Color::rgb(0x72, 0x87, 0xfd),
            ],
            [
                Color::rgb(0x9c, 0xa0, 0xb0),
                Color::rgb(0xef, 0xf1, 0xf5),
                Color::rgb(0x4c, 0x4f, 0x69),
                Color::rgb(0xdc, 0x8a, 0x78),
                Color::rgb(0x9c, 0xa0, 0xb0),
            ],
            [
                Color::rgb(0x9c, 0xa0, 0xb0),
                Color::rgb(0xef, 0xf1, 0xf5),
                Color::rgb(0x4c, 0x4f, 0x69),
                Color::rgb(0xdc, 0x8a, 0x78),
                Color::rgb(0x9c, 0xa0, 0xb0),
            ],
            [
                Color::rgb(0xfe, 0x64, 0x0b),
                Color::rgb(0xef, 0xf1, 0xf5),
                Color::rgb(0xfe, 0x64, 0x0b),
                Color::rgb(0x9c, 0xa0, 0xb0),
                Color::rgb(0xfe, 0x64, 0x0b),
            ],
        ],
        tab_title: [
            Color::rgb(0x9c, 0xa0, 0xb0),
            Color::rgb(0xef, 0xf1, 0xf5),
            Color::rgb(0x4c, 0x4f, 0x69),
        ],
    },
    Preset {
        id: "catppuccin-frappe",
        title: msg!("Catppuccin Frappé"),
        source: Source::Catppuccin,
        states: [
            [
                Color::rgb(0xba, 0xbb, 0xf1),
                Color::rgb(0x30, 0x34, 0x46),
                Color::rgb(0xc6, 0xd0, 0xf5),
                Color::rgb(0xf2, 0xd5, 0xcf),
                Color::rgb(0xba, 0xbb, 0xf1),
            ],
            [
                Color::rgb(0x73, 0x79, 0x94),
                Color::rgb(0x30, 0x34, 0x46),
                Color::rgb(0xc6, 0xd0, 0xf5),
                Color::rgb(0xf2, 0xd5, 0xcf),
                Color::rgb(0x73, 0x79, 0x94),
            ],
            [
                Color::rgb(0x73, 0x79, 0x94),
                Color::rgb(0x30, 0x34, 0x46),
                Color::rgb(0xc6, 0xd0, 0xf5),
                Color::rgb(0xf2, 0xd5, 0xcf),
                Color::rgb(0x73, 0x79, 0x94),
            ],
            [
                Color::rgb(0xef, 0x9f, 0x76),
                Color::rgb(0x30, 0x34, 0x46),
                Color::rgb(0xef, 0x9f, 0x76),
                Color::rgb(0x73, 0x79, 0x94),
                Color::rgb(0xef, 0x9f, 0x76),
            ],
        ],
        tab_title: [
            Color::rgb(0x73, 0x79, 0x94),
            Color::rgb(0x30, 0x34, 0x46),
            Color::rgb(0xc6, 0xd0, 0xf5),
        ],
    },
    Preset {
        id: "catppuccin-macchiato",
        title: msg!("Catppuccin Macchiato"),
        source: Source::Catppuccin,
        states: [
            [
                Color::rgb(0xb7, 0xbd, 0xf8),
                Color::rgb(0x24, 0x27, 0x3a),
                Color::rgb(0xca, 0xd3, 0xf5),
                Color::rgb(0xf4, 0xdb, 0xd6),
                Color::rgb(0xb7, 0xbd, 0xf8),
            ],
            [
                Color::rgb(0x6e, 0x73, 0x8d),
                Color::rgb(0x24, 0x27, 0x3a),
                Color::rgb(0xca, 0xd3, 0xf5),
                Color::rgb(0xf4, 0xdb, 0xd6),
                Color::rgb(0x6e, 0x73, 0x8d),
            ],
            [
                Color::rgb(0x6e, 0x73, 0x8d),
                Color::rgb(0x24, 0x27, 0x3a),
                Color::rgb(0xca, 0xd3, 0xf5),
                Color::rgb(0xf4, 0xdb, 0xd6),
                Color::rgb(0x6e, 0x73, 0x8d),
            ],
            [
                Color::rgb(0xf5, 0xa9, 0x7f),
                Color::rgb(0x24, 0x27, 0x3a),
                Color::rgb(0xf5, 0xa9, 0x7f),
                Color::rgb(0x6e, 0x73, 0x8d),
                Color::rgb(0xf5, 0xa9, 0x7f),
            ],
        ],
        tab_title: [
            Color::rgb(0x6e, 0x73, 0x8d),
            Color::rgb(0x24, 0x27, 0x3a),
            Color::rgb(0xca, 0xd3, 0xf5),
        ],
    },
    Preset {
        id: "catppuccin-mocha",
        title: msg!("Catppuccin Mocha"),
        source: Source::Catppuccin,
        states: [
            [
                Color::rgb(0xb4, 0xbe, 0xfe),
                Color::rgb(0x1e, 0x1e, 0x2e),
                Color::rgb(0xcd, 0xd6, 0xf4),
                Color::rgb(0xf5, 0xe0, 0xdc),
                Color::rgb(0xb4, 0xbe, 0xfe),
            ],
            [
                Color::rgb(0x6c, 0x70, 0x86),
                Color::rgb(0x1e, 0x1e, 0x2e),
                Color::rgb(0xcd, 0xd6, 0xf4),
                Color::rgb(0xf5, 0xe0, 0xdc),
                Color::rgb(0x6c, 0x70, 0x86),
            ],
            [
                Color::rgb(0x6c, 0x70, 0x86),
                Color::rgb(0x1e, 0x1e, 0x2e),
                Color::rgb(0xcd, 0xd6, 0xf4),
                Color::rgb(0xf5, 0xe0, 0xdc),
                Color::rgb(0x6c, 0x70, 0x86),
            ],
            [
                Color::rgb(0xfa, 0xb3, 0x87),
                Color::rgb(0x1e, 0x1e, 0x2e),
                Color::rgb(0xfa, 0xb3, 0x87),
                Color::rgb(0x6c, 0x70, 0x86),
                Color::rgb(0xfa, 0xb3, 0x87),
            ],
        ],
        tab_title: [
            Color::rgb(0x6c, 0x70, 0x86),
            Color::rgb(0x1e, 0x1e, 0x2e),
            Color::rgb(0xcd, 0xd6, 0xf4),
        ],
    },
    Preset {
        id: "nord",
        title: msg!("Nord"),
        source: Source::Nord,
        states: [
            [
                Color::rgb(0x88, 0xc0, 0xd0),
                Color::rgb(0x88, 0xc0, 0xd0),
                Color::rgb(0x2e, 0x34, 0x40),
                Color::rgb(0x5e, 0x81, 0xac),
                Color::rgb(0x88, 0xc0, 0xd0),
            ],
            [
                Color::rgb(0x4c, 0x56, 0x6a),
                Color::rgb(0x4c, 0x56, 0x6a),
                Color::rgb(0xec, 0xef, 0xf4),
                Color::rgb(0x4c, 0x56, 0x6a),
                Color::rgb(0x4c, 0x56, 0x6a),
            ],
            [
                Color::rgb(0x3b, 0x42, 0x52),
                Color::rgb(0x3b, 0x42, 0x52),
                Color::rgb(0xd8, 0xde, 0xe9),
                Color::rgb(0x3b, 0x42, 0x52),
                Color::rgb(0x3b, 0x42, 0x52),
            ],
            [
                Color::rgb(0xbf, 0x61, 0x6a),
                Color::rgb(0xbf, 0x61, 0x6a),
                Color::rgb(0xec, 0xef, 0xf4),
                Color::rgb(0xbf, 0x61, 0x6a),
                Color::rgb(0xbf, 0x61, 0x6a),
            ],
        ],
        tab_title: [
            Color::rgb(0x4c, 0x56, 0x6a),
            Color::rgb(0x4c, 0x56, 0x6a),
            Color::rgb(0xec, 0xef, 0xf4),
        ],
    },
    Preset {
        id: "gruvbox-dark",
        title: msg!("Gruvbox dark"),
        source: Source::Gruvbox,
        states: [
            [
                Color::rgb(0xfa, 0xbd, 0x2f),
                Color::rgb(0xfa, 0xbd, 0x2f),
                Color::rgb(0x28, 0x28, 0x28),
                Color::rgb(0xfe, 0x80, 0x19),
                Color::rgb(0xfa, 0xbd, 0x2f),
            ],
            [
                Color::rgb(0x50, 0x49, 0x45),
                Color::rgb(0x50, 0x49, 0x45),
                Color::rgb(0xeb, 0xdb, 0xb2),
                Color::rgb(0x50, 0x49, 0x45),
                Color::rgb(0x50, 0x49, 0x45),
            ],
            [
                Color::rgb(0x3c, 0x38, 0x36),
                Color::rgb(0x3c, 0x38, 0x36),
                Color::rgb(0xa8, 0x99, 0x84),
                Color::rgb(0x3c, 0x38, 0x36),
                Color::rgb(0x3c, 0x38, 0x36),
            ],
            [
                Color::rgb(0xfb, 0x49, 0x34),
                Color::rgb(0xfb, 0x49, 0x34),
                Color::rgb(0x28, 0x28, 0x28),
                Color::rgb(0xfb, 0x49, 0x34),
                Color::rgb(0xfb, 0x49, 0x34),
            ],
        ],
        tab_title: [
            Color::rgb(0x50, 0x49, 0x45),
            Color::rgb(0x50, 0x49, 0x45),
            Color::rgb(0xeb, 0xdb, 0xb2),
        ],
    },
    Preset {
        id: "gruvbox-light",
        title: msg!("Gruvbox light"),
        source: Source::Gruvbox,
        states: [
            [
                Color::rgb(0xb5, 0x76, 0x14),
                Color::rgb(0xb5, 0x76, 0x14),
                Color::rgb(0xfb, 0xf1, 0xc7),
                Color::rgb(0xaf, 0x3a, 0x03),
                Color::rgb(0xb5, 0x76, 0x14),
            ],
            [
                Color::rgb(0xd5, 0xc4, 0xa1),
                Color::rgb(0xd5, 0xc4, 0xa1),
                Color::rgb(0x3c, 0x38, 0x36),
                Color::rgb(0xd5, 0xc4, 0xa1),
                Color::rgb(0xd5, 0xc4, 0xa1),
            ],
            [
                Color::rgb(0xeb, 0xdb, 0xb2),
                Color::rgb(0xeb, 0xdb, 0xb2),
                Color::rgb(0x7c, 0x6f, 0x64),
                Color::rgb(0xeb, 0xdb, 0xb2),
                Color::rgb(0xeb, 0xdb, 0xb2),
            ],
            [
                Color::rgb(0x9d, 0x00, 0x06),
                Color::rgb(0x9d, 0x00, 0x06),
                Color::rgb(0xfb, 0xf1, 0xc7),
                Color::rgb(0x9d, 0x00, 0x06),
                Color::rgb(0x9d, 0x00, 0x06),
            ],
        ],
        tab_title: [
            Color::rgb(0xd5, 0xc4, 0xa1),
            Color::rgb(0xd5, 0xc4, 0xa1),
            Color::rgb(0x3c, 0x38, 0x36),
        ],
    },
    Preset {
        id: "dracula",
        title: msg!("Dracula"),
        source: Source::Dracula,
        states: [
            [
                Color::rgb(0x62, 0x72, 0xa4),
                Color::rgb(0x62, 0x72, 0xa4),
                Color::rgb(0xf8, 0xf8, 0xf2),
                Color::rgb(0x62, 0x72, 0xa4),
                Color::rgb(0x62, 0x72, 0xa4),
            ],
            [
                Color::rgb(0x44, 0x47, 0x5a),
                Color::rgb(0x44, 0x47, 0x5a),
                Color::rgb(0xf8, 0xf8, 0xf2),
                Color::rgb(0x44, 0x47, 0x5a),
                Color::rgb(0x44, 0x47, 0x5a),
            ],
            [
                Color::rgb(0x28, 0x2a, 0x36),
                Color::rgb(0x28, 0x2a, 0x36),
                Color::rgb(0xbf, 0xbf, 0xbf),
                Color::rgb(0x28, 0x2a, 0x36),
                Color::rgb(0x28, 0x2a, 0x36),
            ],
            [
                Color::rgb(0x44, 0x47, 0x5a),
                Color::rgb(0xff, 0x55, 0x55),
                Color::rgb(0xf8, 0xf8, 0xf2),
                Color::rgb(0xff, 0x55, 0x55),
                Color::rgb(0xff, 0x55, 0x55),
            ],
        ],
        tab_title: [
            Color::rgb(0x44, 0x47, 0x5a),
            Color::rgb(0x44, 0x47, 0x5a),
            Color::rgb(0xf8, 0xf8, 0xf2),
        ],
    },
    Preset {
        id: "solarized-dark",
        title: msg!("Solarized dark"),
        source: Source::Solarized,
        states: [
            [
                Color::rgb(0x26, 0x8b, 0xd2),
                Color::rgb(0x26, 0x8b, 0xd2),
                Color::rgb(0xfd, 0xf6, 0xe3),
                Color::rgb(0x2a, 0xa1, 0x98),
                Color::rgb(0x26, 0x8b, 0xd2),
            ],
            [
                Color::rgb(0x07, 0x36, 0x42),
                Color::rgb(0x07, 0x36, 0x42),
                Color::rgb(0x93, 0xa1, 0xa1),
                Color::rgb(0x07, 0x36, 0x42),
                Color::rgb(0x07, 0x36, 0x42),
            ],
            [
                Color::rgb(0x00, 0x2b, 0x36),
                Color::rgb(0x00, 0x2b, 0x36),
                Color::rgb(0x58, 0x6e, 0x75),
                Color::rgb(0x00, 0x2b, 0x36),
                Color::rgb(0x00, 0x2b, 0x36),
            ],
            [
                Color::rgb(0xdc, 0x32, 0x2f),
                Color::rgb(0xdc, 0x32, 0x2f),
                Color::rgb(0xfd, 0xf6, 0xe3),
                Color::rgb(0xdc, 0x32, 0x2f),
                Color::rgb(0xdc, 0x32, 0x2f),
            ],
        ],
        tab_title: [
            Color::rgb(0x07, 0x36, 0x42),
            Color::rgb(0x07, 0x36, 0x42),
            Color::rgb(0x93, 0xa1, 0xa1),
        ],
    },
    Preset {
        id: "solarized-light",
        title: msg!("Solarized light"),
        source: Source::Solarized,
        states: [
            [
                Color::rgb(0x26, 0x8b, 0xd2),
                Color::rgb(0x26, 0x8b, 0xd2),
                Color::rgb(0xfd, 0xf6, 0xe3),
                Color::rgb(0x2a, 0xa1, 0x98),
                Color::rgb(0x26, 0x8b, 0xd2),
            ],
            [
                Color::rgb(0xee, 0xe8, 0xd5),
                Color::rgb(0xee, 0xe8, 0xd5),
                Color::rgb(0x58, 0x6e, 0x75),
                Color::rgb(0xee, 0xe8, 0xd5),
                Color::rgb(0xee, 0xe8, 0xd5),
            ],
            [
                Color::rgb(0xfd, 0xf6, 0xe3),
                Color::rgb(0xfd, 0xf6, 0xe3),
                Color::rgb(0x93, 0xa1, 0xa1),
                Color::rgb(0xfd, 0xf6, 0xe3),
                Color::rgb(0xfd, 0xf6, 0xe3),
            ],
            [
                Color::rgb(0xdc, 0x32, 0x2f),
                Color::rgb(0xdc, 0x32, 0x2f),
                Color::rgb(0xfd, 0xf6, 0xe3),
                Color::rgb(0xdc, 0x32, 0x2f),
                Color::rgb(0xdc, 0x32, 0x2f),
            ],
        ],
        tab_title: [
            Color::rgb(0xee, 0xe8, 0xd5),
            Color::rgb(0xee, 0xe8, 0xd5),
            Color::rgb(0x58, 0x6e, 0x75),
        ],
    },
];

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;
    use crate::registry::{Registry, Setting};

    #[test]
    fn every_preset_sets_every_color_of_the_windows() {
        let keys: Vec<&str> = keys().collect();
        assert_eq!(keys.len(), 23);
        for preset in &PRESETS {
            let values = preset.values();
            let set: Vec<&str> = values.iter().map(|(key, _)| *key).collect();
            assert_eq!(set, keys, "{}", preset.id);
            for (key, value) in values {
                let setting = Registry::builtin().get(key);
                assert!(setting.is_some(), "{key} isn't a setting");
                assert!(
                    matches!(value, Value::Color(color) if color.alpha().is_none()),
                    "{}: {key} isn't an opaque color",
                    preset.id
                );
            }
        }
    }

    #[test]
    fn presets_have_their_own_ids_and_colors() {
        let ids: BTreeSet<&str> = PRESETS.iter().map(|preset| preset.id).collect();
        assert_eq!(ids.len(), PRESETS.len());
        let colors: BTreeSet<String> = PRESETS
            .iter()
            .map(|preset| format!("{:?}", preset.values()))
            .collect();
        assert_eq!(colors.len(), PRESETS.len());
    }

    #[test]
    fn a_preset_is_in_use_until_one_color_changes() {
        let mocha = &PRESETS[3];
        let mut values: std::collections::BTreeMap<&str, Value> =
            mocha.values().into_iter().collect();
        let in_use_now = |values: &std::collections::BTreeMap<&str, Value>| {
            in_use(|key| values.get(key).cloned()).map(|preset| preset.id)
        };
        assert_eq!(in_use_now(&values), Some("catppuccin-mocha"));
        values.insert(TAB_TITLE[2], Value::Color(Color::rgb(0, 0, 0)));
        assert_eq!(in_use_now(&values), None);
        assert_eq!(in_use(|_| None).map(|preset| preset.id), None);
    }

    #[test]
    fn sways_defaults_are_no_preset() {
        let default = |key: &str| Registry::builtin().get(key).map(Setting::default_value);
        assert!(in_use(default).is_none());
    }
}
