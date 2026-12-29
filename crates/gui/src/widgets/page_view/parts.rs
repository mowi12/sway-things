// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! What a page adds to the rows built from the registry, page by page, in one place: the parts
//! before and after its rows, the choices a row of it offers and what the row follows, and the
//! widgets below a row. [`PageView::for_settings`](super::PageView::for_settings) asks here and
//! names no page itself.

use crate::widgets::Services;
use gtk::prelude::*;
use sway_things_core::outputs;
use sway_things_core::registry::{ConfigFile, Page, Scope, Setting};

use super::{
    Section, ShowDaemon, about_section, add_apps_parts, add_workspace_map, arrangement_section,
    backup_section, brightness_section, checkup_section, dnd_section, follow_daemon,
    generated_section, gestures_section, links_section, shortcuts_section, test_area_section,
    window_presets_section,
};
use crate::model::Model;
use crate::widgets::displays::{self, Arrangement};
use crate::widgets::{
    AppOpacity, SettingRow, WorkspaceGaps, accessibility, app_opacity, apps, automatic_style, bar,
    capture, cursor, environment, keyboard, look, night_light, notifications, shortcuts,
    workspace_gaps, workspace_keys,
};

/// What the parts above the rows hand to the rest of the page.
#[derive(Default)]
pub(super) struct Before {
    /// The arrangement of the displays, on the Displays page.
    pub arrangement: Option<Arrangement>,
    /// Where the Do Not Disturb section says which daemon the page is about, on the
    /// Notifications page.
    pub daemon: Option<ShowDaemon>,
    /// What stays in view while the page scrolls: the preview on the Bar page.
    pub pinned: Option<gtk::Widget>,
}

/// The parts of `page` above its rows: the system details and the generated files on About &
/// Maintenance, the list of bindings on Keyboard Shortcuts, the notes of Apps Look & Feel,
/// Accessibility and Environment, the arrangement of the displays, Do Not Disturb on
/// Notifications, the brightness on Brightness & Night Light, the color presets on Windows.
/// `first` says whether the next section is the first of the page; a part that is a section
/// takes it.
pub(super) fn before_rows(
    model: &Model,
    page: Page,
    services: &Services,
    body: &gtk::Box,
    sections: &mut Vec<Section>,
    first: &mut bool,
) -> Before {
    match page {
        Page::About => {
            sections.push(about_section(model, body, services));
            sections.push(checkup_section(model, body, services));
            sections.push(generated_section(model, body));
            sections.push(backup_section(model, body));
            *first = false;
            Before::default()
        }
        Page::KeyboardShortcuts => {
            sections.push(shortcuts_section(model, body, std::mem::take(first)));
            sections.push(gestures_section(model, body));
            Before::default()
        }
        Page::AppsLookFeel => {
            body.append(&look::note());
            body.append(&environment::note(model));
            Before::default()
        }
        Page::Accessibility => {
            body.append(&accessibility::note());
            Before::default()
        }
        Page::Environment => {
            body.append(&environment::note(model));
            Before::default()
        }
        Page::Displays => Before {
            arrangement: Some(arrangement_section(
                model,
                body,
                std::mem::take(first),
                sections,
            )),
            ..Before::default()
        },
        Page::Notifications => Before {
            daemon: Some(dnd_section(model, body, std::mem::take(first), sections)),
            ..Before::default()
        },
        Page::BrightnessNightLight => {
            sections.push(brightness_section(model, body, std::mem::take(first)));
            Before::default()
        }
        Page::Bar => Before {
            pinned: Some(bar::before(model, body)),
            ..Before::default()
        },
        Page::Windows => {
            sections.push(window_presets_section(model, body, std::mem::take(first)));
            Before::default()
        }
        Page::MouseTouchpad
        | Page::Keyboard
        | Page::CursorTablet
        | Page::Sound
        | Page::Bluetooth
        | Page::Network
        | Page::PrintersScanners
        | Page::Wallpaper
        | Page::WindowBehavior
        | Page::Workspaces
        | Page::AppsAutostart
        | Page::ScreenshotsClipboard
        | Page::PowerBattery
        | Page::LockScreen
        | Page::RegionTime
        | Page::HelperPrograms => Before::default(),
    }
}

/// The parts of `page` below its rows: the test area of Mouse & Touchpad, the map of the
/// displays on Workspaces, the note above the default apps and the list of what starts at login
/// on Apps & Autostart, the rows of the settings Accessibility points to; on Notifications, the
/// sections of mako and swaync follow the daemon the page is about (`daemon`, from
/// [`before_rows`]).
pub(super) fn after_rows(
    model: &Model,
    page: Page,
    body: &gtk::Box,
    sections: &mut Vec<Section>,
    daemon: Option<&ShowDaemon>,
) {
    match page {
        Page::MouseTouchpad => sections.push(test_area_section(model, body)),
        Page::Workspaces => add_workspace_map(model, sections),
        Page::AppsAutostart => add_apps_parts(model, sections),
        Page::Notifications => follow_daemon(sections, daemon),
        Page::Accessibility => sections.extend(links_section(model, page, body)),
        Page::Keyboard
        | Page::CursorTablet
        | Page::Displays
        | Page::Sound
        | Page::Bluetooth
        | Page::Network
        | Page::PrintersScanners
        | Page::Windows
        | Page::Wallpaper
        | Page::AppsLookFeel
        | Page::Bar
        | Page::WindowBehavior
        | Page::KeyboardShortcuts
        | Page::ScreenshotsClipboard
        | Page::PowerBattery
        | Page::LockScreen
        | Page::BrightnessNightLight
        | Page::RegionTime
        | Page::Environment
        | Page::HelperPrograms
        | Page::About => {}
    }
}

/// The widget of `setting`'s page in place of its row, above the rows of its section: the
/// Environment page's list of variables, the Windows page's list of apps with an opacity of their
/// own, the Workspaces page's names.
pub(super) fn instead(model: &Model, setting: &'static Setting) -> Option<gtk::Widget> {
    if setting.scope() == Scope::PerApp {
        return Some(AppOpacity::new(model).widget().clone().upcast());
    }
    if setting.key() == sway_things_core::outputs::names::NAME {
        return Some(
            super::super::WorkspaceNames::new(model)
                .widget()
                .clone()
                .upcast(),
        );
    }
    environment::instead(model, setting)
}

/// The row of `setting` on its page, for the whole session or input type: a drop-down where the
/// page offers choices of its own (the keyboard models, an output's modes, the cursor and GTK
/// themes, the screens, the installed apps), following what they depend on. A setting of Keyboard
/// Shortcuts or Apps & Autostart may have no row ([`shortcuts::has_row`], [`apps::has_row`]).
pub(super) fn row(model: &Model, setting: &'static Setting) -> Option<SettingRow> {
    // A setting of a workspace or an app has a row per workspace or app, in a list of its own.
    if matches!(setting.scope(), Scope::PerWorkspace | Scope::PerApp) {
        return None;
    }
    if !shortcuts::has_row(setting) || !apps::has_row(setting) || !environment::has_row(setting) {
        return None;
    }
    if setting.key() == outputs::MODE {
        return SettingRow::with_choices(model, setting, None, &displays::mode_choices(None));
    }
    let choices = keyboard::choices(setting)
        .or_else(|| cursor::choices(model, setting))
        .or_else(|| look::choices(setting))
        .or_else(|| apps::choices(setting))
        .or_else(|| environment::choices(model, setting));
    let row = match choices {
        Some(choices) => SettingRow::with_choices(model, setting, None, &choices),
        None => SettingRow::new(model, setting, None),
    }?;
    cursor::follow(model, &row);
    look::follow(&row);
    automatic_style::follow(model, &row);
    capture::follow(model, &row);
    apps::follow(&row);
    environment::follow(model, &row);
    Some(row)
}

/// Whether `page` shows `setting` in a way of its own instead of its row: the Bar page's
/// program (its card above the rows) and item lists (the lanes), and the buttons of swaync's panel
/// that fold out.
pub(super) fn is_hidden(page: Page, setting: &Setting) -> bool {
    match page {
        Page::Bar => bar::is_hidden(setting.key()),
        Page::Notifications => notifications::is_hidden(setting.key()),
        _ => false,
    }
}

/// The widgets that stand for the rows `page` doesn't show, by key, once the page is built with
/// `rows`.
pub(super) fn anchors(page: Page, rows: &[SettingRow]) -> Vec<(&'static str, gtk::Widget)> {
    match page {
        Page::Bar => bar::finish(),
        Page::Notifications => notifications::anchors(rows),
        _ => Vec::new(),
    }
}

/// What finds the rows of the bindings of other pages' settings on Keyboard Shortcuts, once it
/// is built.
pub(super) fn finder(page: Page) -> Option<crate::widgets::shortcuts::Finder> {
    (page == Page::KeyboardShortcuts)
        .then(crate::widgets::shortcuts::take_finder)
        .flatten()
}

/// The widgets of `page` above `row`, in the row's list: the Bar page's sizes and presets, and the
/// picture of swaync's panel on Notifications.
pub(super) fn above(model: &Model, page: Page, row: &SettingRow) -> Vec<gtk::Widget> {
    match page {
        Page::Bar => bar::above(model, row),
        Page::Notifications => notifications::above(model, row),
        _ => Vec::new(),
    }
}

/// The widgets of `page` below `row`, in the row's list: the Keyboard page's layout list and
/// option browser, what the keys of a media key switch replace on Keyboard Shortcuts, what the
/// keys of the terminal and the launcher do now on Apps & Autostart, the notes and the button of
/// the look of Qt apps on Apps Look & Feel, the notes of Screenshots & Clipboard, the lists of swaync's widgets and buttons on Notifications, the notes of the night
/// light, which line of another environment.d file replaces a variable of a setting; the Bar
/// page's status of the bar, displays, module chips and presets; the workspaces with gaps of
/// their own below the outer gaps of the Windows page, and the note below its
/// blur switch.
pub(super) fn below(model: &Model, page: Page, row: &SettingRow) -> Vec<gtk::Widget> {
    if page == Page::Bar {
        return bar::below(model, row);
    }
    let mut widgets = keyboard::below(model, row);
    widgets.extend(environment::below(model, row));
    widgets.extend(automatic_style::below(model, row));
    widgets.extend(look::below(model, row));
    widgets.extend(shortcuts::below(model, row));
    widgets.extend(apps::below(model, row));
    widgets.extend(capture::below(model, row));
    widgets.extend(night_light::below(model, row));
    widgets.extend(notifications::below(model, row));
    widgets.extend(displays::lid::below(model, row));
    widgets.extend(workspace_keys::below(model, row));
    widgets.extend(app_opacity::blur_note(model, row));
    if row.setting().map(Setting::key) == Some(workspace_gaps::BELOW) {
        widgets.push(WorkspaceGaps::new(model).widget().clone().upcast());
    }
    widgets
}

/// The generated files `page` writes to besides those of its sway directives, for its footer:
/// the bindings and hooks of Screenshots & Clipboard, the hook of the night light, the lid's
/// bindings of Displays, the bindings of Workspaces.
pub(super) fn files(page: Page) -> Vec<ConfigFile> {
    let mut files = capture::files(page);
    files.extend(night_light::files(page));
    files.extend(displays::lid::files(page));
    files.extend(workspace_keys::files(page));
    files
}
