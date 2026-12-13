// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The colors of the windows that go with a theme, so title bars and borders look like the apps
//! inside them.

use super::Palette;
use super::scheme::stored;
use crate::command::Color;
use crate::registry::Value;
use crate::registry::windows::presets;
use crate::theme::{NORMAL_TEXT, Rgb, readable_on};

impl Palette {
    /// The colors of every window state and of the focused tab title, by their settings: the
    /// accent around the focused window, the theme's grays around the others, its red around an
    /// urgent one.
    pub fn windows(&self) -> Vec<(&'static str, Value)> {
        let states = self.window_states();
        let [_, [border, background, text, ..], ..] = states;
        presets::settings(&states, [border, background, text])
    }

    /// The colors that show what [`Palette::windows`] looks like, as
    /// [`Preset::swatches`](presets::Preset::swatches) gives them.
    pub fn window_swatches(&self) -> [Color; 4] {
        presets::swatches(&self.window_states())
    }

    /// The five colors of each window state, in the order of the Windows page.
    fn window_states(&self) -> [[Color; 5]; 4] {
        let shades = self.shades();
        let state = |fill: Rgb, text: Rgb, split: Rgb| {
            let fill = stored(fill);
            let text = stored(readable_on(text, fill.into(), NORMAL_TEXT));
            [fill, fill, text, stored(split), fill]
        };
        [
            state(shades.accent, shades.on_accent, shades.second),
            state(shades.pressed, shades.text, shades.pressed),
            state(shades.raised, shades.dim, shades.raised),
            state(shades.error.fill, shades.error.on_fill, shades.error.fill),
        ]
    }
}
