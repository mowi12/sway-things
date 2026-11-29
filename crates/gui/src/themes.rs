// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The installed themes, for the Cursor & Tablet and Apps Look & Feel pages and the rows and
//! indicators that name a theme: the cursor themes with the arrow of each, the GTK themes and the
//! icon themes. They are read once at startup, off the main context ([`preload`]).

use std::collections::BTreeMap;
use std::future::Future;
use std::sync::OnceLock;

use gtk::{gio, glib};
use sway_things_core::cursor::{self, CursorTheme, xcursor};
use sway_things_core::look::{self, Theme};

/// The size the cursor theme list draws the arrows at.
pub const PREVIEW_SIZE: i32 = 24;

/// The themes [`preload`] read.
static THEMES: OnceLock<Themes> = OnceLock::new();

/// The installed themes.
#[derive(Debug, Default)]
struct Themes {
    /// The cursor themes.
    cursor: Vec<CursorTheme>,
    /// The arrow of each cursor theme that has a readable one, at [`PREVIEW_SIZE`], by the
    /// theme's name.
    previews: BTreeMap<String, xcursor::Image>,
    /// The GTK themes.
    gtk: Vec<Theme>,
    /// The icon themes.
    icon: Vec<Theme>,
}

/// Starts reading the installed themes and the arrow of each cursor theme in
/// `gio::spawn_blocking`; the future keeps them for the functions below once read. The app awaits
/// it before it builds its window, so every page finds them; a test that builds a window awaits it
/// first too.
pub fn preload() -> impl Future<Output = ()> {
    let loading = gio::spawn_blocking(|| {
        let cursor = cursor::themes_on_disk();
        let previews = cursor
            .iter()
            .filter_map(|theme| {
                let image = theme.preview_on_disk(PREVIEW_SIZE.unsigned_abs()).ok()?;
                Some((theme.name.clone(), image))
            })
            .collect();
        Themes {
            cursor,
            previews,
            gtk: look::gtk_themes_on_disk(),
            icon: look::icon_themes_on_disk(),
        }
    });
    async move {
        let Ok(themes) = loading.await else {
            glib::g_warning!("sway-things", "Themes: reading them stopped");
            return;
        };
        // Read twice, the first ones stay.
        if THEMES.set(themes).is_err() {
            glib::g_debug!("sway-things", "Themes: already read");
        }
    }
}

/// The themes [`preload`] read; none before.
fn themes() -> &'static Themes {
    static EMPTY: OnceLock<Themes> = OnceLock::new();
    THEMES
        .get()
        .unwrap_or_else(|| EMPTY.get_or_init(Themes::default))
}

/// The installed cursor themes, sorted by title.
pub fn cursor() -> &'static [CursorTheme] {
    &themes().cursor
}

/// The arrow of the cursor theme called `name`, at [`PREVIEW_SIZE`], or `None` if it has no
/// readable one.
pub fn cursor_preview(name: &str) -> Option<&'static xcursor::Image> {
    themes().previews.get(name)
}

/// The installed GTK themes, sorted by title.
pub fn gtk() -> &'static [Theme] {
    &themes().gtk
}

/// The installed icon themes, sorted by title.
pub fn icon() -> &'static [Theme] {
    &themes().icon
}
