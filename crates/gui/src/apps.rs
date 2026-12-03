// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The installed apps, for the Apps & Autostart page: the apps of the session's XDG directories
//! and the icon of each program they run. They are read once at startup, off the main context
//! ([`preload`]).

use std::collections::HashMap;
use std::future::Future;
use std::sync::OnceLock;

use gtk::{gio, glib};
use sway_things_core::apps::{App, installed};
use sway_things_core::paths::Dirs;

/// The apps [`preload`] read.
static APPS: OnceLock<Apps> = OnceLock::new();

/// The installed apps.
#[derive(Debug, Default)]
struct Apps {
    /// The apps.
    installed: Vec<App>,
    /// The icon of each program an app runs, by the program's file name (`foot`, `alacritty`).
    program_icons: HashMap<String, String>,
}

/// Starts reading the installed apps and the icons of the programs they run in
/// `gio::spawn_blocking`; the future keeps them for the functions below once read. The app awaits
/// it before it builds its window, so every page finds them; a test that builds a window awaits it
/// first too.
pub fn preload() -> impl Future<Output = ()> {
    let loading = gio::spawn_blocking(|| {
        let Some(dirs) = Dirs::from_env() else {
            return Apps::default();
        };
        let installed = installed::installed(&dirs);
        let program_icons = program_icons(&dirs, &installed);
        Apps {
            installed,
            program_icons,
        }
    });
    async move {
        let Ok(apps) = loading.await else {
            glib::g_warning!("sway-things", "Installed apps: reading them stopped");
            return;
        };
        // Read twice, the first ones stay.
        if APPS.set(apps).is_err() {
            glib::g_debug!("sway-things", "Installed apps: already read");
        }
    }
}

/// The icons of the programs `apps` run, by file name; the first app that runs a program gives
/// its icon.
fn program_icons(dirs: &Dirs, apps: &[App]) -> HashMap<String, String> {
    let mut icons = HashMap::new();
    for app in apps {
        let Some(icon) = &app.icon else {
            continue;
        };
        let Ok(args) = app.entry.command(&app.path, &dirs.languages) else {
            continue;
        };
        if let Some(program) = args.first().and_then(|program| program.rsplit('/').next()) {
            icons
                .entry(program.to_owned())
                .or_insert_with(|| icon.clone());
        }
    }
    icons
}

/// The apps [`preload`] read; none before.
fn apps() -> &'static Apps {
    static EMPTY: OnceLock<Apps> = OnceLock::new();
    APPS.get()
        .unwrap_or_else(|| EMPTY.get_or_init(Apps::default))
}

/// The installed apps.
pub fn installed() -> &'static [App] {
    &apps().installed
}

/// The icon of the app that runs the program of file name `program`, if one is installed.
pub fn program_icon(program: &str) -> Option<&'static str> {
    apps().program_icons.get(program).map(String::as_str)
}

/// The installed app whose windows have the `app_id` or `class` `id`, as far as its desktop file
/// ID tells: `org.gnome.Nautilus` and `nautilus` both find `org.gnome.Nautilus.desktop`, `foot`
/// finds `foot.desktop`. Case doesn't count, as apps spell their class as they like.
pub fn for_windows(id: &str) -> Option<&'static App> {
    let stem = |app: &'static App| app.id.strip_suffix(".desktop").unwrap_or(&app.id);
    let installed = installed();
    installed
        .iter()
        .find(|app| stem(app).eq_ignore_ascii_case(id))
        .or_else(|| {
            installed.iter().find(|app| {
                stem(app)
                    .rsplit('.')
                    .next()
                    .is_some_and(|last| last.eq_ignore_ascii_case(id))
            })
        })
}
