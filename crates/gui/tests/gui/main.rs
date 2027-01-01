// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! GUI tests: they need a display, so a plain `cargo test` skips them. scripts/check-integration.sh
//! runs them against the headless sway of the sway containers; scripts/gui-screenshots.sh runs
//! them on a private Broadway display.
//!
//! One module per area, each a group of checks that `main` runs in order:
//!
//! - `contrast_check`: every page, the welcome screen, the banners and the `gallery` of every
//!   message drawn in GTK's own theme, light and dark, reach WCAG AA, read from what GTK draws.
//! - `shell`: the sidebar from the keyboard, deep links, search, the page change, narrow mode.
//! - `rows`, `safety_net`, `reload`, `sections`, `indicators`, `devices`, `editor`: the rows built
//!   from the registry and what they do.
//! - `components`: the controls of `sway-things-ui` on a window of their own, with animations on and
//!   off, and its stylesheet.
//! - `generated`, `about`, `welcome`: the Generated Config window, About & Maintenance, the welcome
//!   screen and the read-only banner.
//! - `keyboard`, `shortcuts`, `displays` (with the Workspaces map), `look`, `bar`, `bluetooth`,
//!   `sound`, `network`, `printers`, `region`, `environment`, `helper programs`: the pages with parts of their own,
//!   the live ones against their stand-ins.
//! - `common`: the fixtures and helpers they share.
//! - `measured`: GTK's warnings that a layout gave a widget less than its minimum size; each group
//!   of checks fails on the ones it caused.
//! - `performance`: how long what a user does blocks the window, each step timed inside a
//!   dispatch, with a table of the steps.
//!
//! The window works on settings files in a temporary directory and a sway config in memory,
//! without a session or in the session of the stand-in for sway. It never saves by itself, and
//! the files of a reload are validated with `true`, so nothing runs sway.
//!
//! GTK runs on one thread, so this is a plain program (`harness = false`), not `#[test]`s: it runs
//! the groups of checks the arguments select ([`Filter`]), each under `catch_unwind`, and reports
//! every check at the end. With `SWAY_THINGS_SCREENSHOTS=<dir>` it also saves the window with each
//! page as a PNG there.

#![allow(
    clippy::wildcard_imports,
    reason = "the modules of this test program share its fixtures, helpers and imports, as one file did"
)]

mod about;
mod apps_autostart;
mod bar;
mod bluetooth;
mod brightness;
mod common;
mod components;
mod contrast_check;
mod devices;
mod displays;
mod editor;
mod environment;
mod gallery;
mod generated;
mod gestures;
mod helper_programs;
mod indicators;
mod keyboard;
mod look;
mod measured;
mod network;
mod notifications;
mod performance;
mod place;
mod power;
mod printers;
mod region;
mod reload;
mod rows;
mod safety_net;
mod scanners;
mod sections;
mod shell;
mod shortcuts;
mod sound;
mod stalls;
mod swayosd;
mod wallpaper;
mod welcome;
mod windows;

use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::{Duration, Instant};

use gtk::prelude::*;
use gtk::{glib, gsk};
use sway_things_core::apply::Applier;
use sway_things_core::bluetooth::stand_in::StandIn;
use sway_things_core::command::input::InputType;
use sway_things_core::generate::{Locations, SwayValidator};
use sway_things_core::gsettings::{GSettingsError, GSettingsStore, INTERFACE, MemoryGSettings};
use sway_things_core::include::IncludeStatus;
use sway_things_core::ipc::Compositor;
use sway_things_core::ipc::stand_in::{
    FakeSway, SWAY_1_10, obedient_with_inputs, with_bar, with_inputs, with_outputs,
};
use sway_things_core::network::stand_in::{self as nm_stand_in, StandIn as NmStandIn};
use sway_things_core::paths::Layer;
use sway_things_core::paths::Paths;
use sway_things_core::power::stand_in::{Daemon as PowerDaemon, StandIn as PowerStandIn};
use sway_things_core::power::{PowerProfiles, Profile};
use sway_things_core::printers::stand_in::{FakePrinter, StandIn as CupsStandIn};
use sway_things_core::region::Bus as RegionBus;
use sway_things_core::region::stand_in::StandIn as RegionStandIn;
use sway_things_core::registry::{ConfigFile, GSettingsKey, Link, Page, Registry, Value};
use sway_things_core::sound::stand_in::StandIn as SoundStandIn;
use sway_things_core::state::State;
use sway_things_core::sway_config::MemoryFiles;
use sway_things_core::version::{SwayFxVersion, SwayVersion};
use sway_things_core::view::Source;
use sway_things_gui::contrast::{self, TextSample};
use sway_things_gui::model::Model;
use sway_things_gui::style;
use sway_things_gui::theme;
use sway_things_gui::widgets::{
    Arrangement, BluetoothBus, BluetoothPage, DeviceSelector, Dragged, GdkKeymap, GestureDialog,
    GroupRow, LayoutList, LayoutPicture, ModeDialog, NetworkBus, NetworkPage, OptionBrowser,
    OutputPicker, PageView, PowerBatteryPage, PrintService, PrintersPage, RegionTimePage,
    RowLayout, ScanDialog, ScanService, SettingRow, ShortcutEditor, ShortcutSheet, SoundPage,
    SoundServer, TestArea,
};
use sway_things_gui::window::{NARROW_WIDTH, Window};
use sway_things_ui::Switch;

use self::about::*;
use self::apps_autostart::*;
use self::bar::*;
use self::bluetooth::*;
use self::brightness::*;
use self::common::*;
use self::contrast_check::*;
use self::devices::*;
use self::displays::*;
use self::editor::*;
use self::environment::*;
use self::generated::*;
use self::gestures::*;
use self::helper_programs::*;
use self::indicators::*;
use self::keyboard::*;
use self::look::*;
use self::network::*;
use self::notifications::*;
use self::performance::*;
use self::place::*;
use self::power::*;
use self::printers::*;
use self::region::*;
use self::reload::*;
use self::rows::*;
use self::safety_net::*;
use self::scanners::*;
use self::sections::*;
use self::shell::*;
use self::shortcuts::*;
use self::sound::*;
use self::swayosd::*;
use self::wallpaper::*;
use self::welcome::*;
use self::windows::*;

/// The tests are run by the name of their group: an argument that isn't a flag selects the
/// groups whose name contains it (all of them without one), `--exact` the group of exactly that
/// name, `--skip NAME` leaves out the groups that contain it. `--list` prints the groups as the
/// test harness prints tests, each as one test, and without a display all are ignored.
struct Filter {
    names: Vec<String>,
    skip: Vec<String>,
    exact: bool,
}

/// The flags of the test harness that take a value, which isn't a name then.
const FLAGS_WITH_VALUES: [&str; 5] = ["--format", "--color", "--test-threads", "--logfile", "-Z"];

impl Filter {
    fn parse(args: &[String]) -> Self {
        let mut filter = Self {
            names: Vec::new(),
            skip: Vec::new(),
            exact: false,
        };
        let mut args = args.iter().skip(1);
        while let Some(arg) = args.next() {
            if arg == "--skip" {
                filter.skip.extend(args.next().cloned());
            } else if arg == "--exact" {
                filter.exact = true;
            } else if FLAGS_WITH_VALUES.contains(&arg.as_str()) {
                args.next();
            } else if !arg.starts_with('-') {
                filter.names.push(arg.clone());
            }
        }
        filter
    }

    fn selects(&self, group: &str) -> bool {
        let matches = |name: &String| {
            if self.exact {
                group == name
            } else {
                group.contains(name.as_str())
            }
        };
        (self.names.is_empty() || self.names.iter().any(matches)) && !self.skip.iter().any(matches)
    }
}

/// The checks of one group, run only when the filter selects it.
type Group<'a> = (String, Box<dyn FnOnce() -> Vec<(String, Outcome)> + 'a>);

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().collect();
    let filter = Filter::parse(&args);
    if args.iter().any(|arg| arg == "--list") {
        for group in group_names() {
            if filter.selects(&group) {
                println!("{group}: test");
            }
        }
        return ExitCode::SUCCESS;
    }
    if !args
        .iter()
        .any(|arg| arg == "--ignored" || arg == "--include-ignored")
    {
        println!("GUI tests skipped: they need a display (run with `-- --ignored`)");
        return ExitCode::SUCCESS;
    }
    measured::watch();
    if let Err(error) = gtk::init() {
        eprintln!("error: can't initialize GTK: {error}");
        return ExitCode::FAILURE;
    }
    style::load();
    sway_things_gui::icons::register();
    glib::MainContext::default().block_on(sway_things_gui::xkb::preload());
    glib::MainContext::default().block_on(sway_things_gui::themes::preload());
    glib::MainContext::default().block_on(sway_things_gui::apps::preload());
    let Some(settings) = gtk::Settings::default() else {
        eprintln!("error: no GTK settings");
        return ExitCode::FAILURE;
    };
    settings.set_gtk_theme_name(Some(THEME));
    // Every screen is checked as it ends up: a banner sliding in needs a new layout each frame,
    // and GTK draws nothing of a window while its layout is due.
    settings.set_gtk_enable_animations(false);
    let screenshots = std::env::var_os("SWAY_THINGS_SCREENSHOTS").map(PathBuf::from);

    let mut results = check_schemes(&settings, &filter, screenshots.as_deref());
    set_dark(&settings, false);
    for (group, checks) in groups(&settings) {
        if filter.selects(&group) {
            results.extend(run(&group, checks));
        }
    }
    if results.is_empty() {
        println!("no group of GUI checks matches; `-- --list` lists them");
    }
    report(&results)
}

/// The groups of the contrast and the screens, light and dark, which come first.
fn scheme_groups() -> Vec<(bool, String, String)> {
    [false, true]
        .into_iter()
        .map(|dark| {
            let scheme = if dark { "dark" } else { "light" };
            (
                dark,
                format!("contrast ({scheme})"),
                format!("screens ({scheme})"),
            )
        })
        .collect()
}

/// The names of all groups, in the order they run.
fn group_names() -> Vec<String> {
    let mut names = Vec::new();
    for (_, contrast, screens) in scheme_groups() {
        names.push(contrast);
        names.push(screens);
    }
    // Building the groups runs no check: only their names are taken.
    names.extend(groups_without_settings().into_iter().map(|(name, _)| name));
    names.push(WELCOME.to_owned());
    names
}

const WELCOME: &str = "welcome";

/// The contrast of every page and the screens, light and dark, of the groups `filter` selects.
/// Their stand-ins and settings are set up once, and only if one of them runs.
fn check_schemes(
    settings: &gtk::Settings,
    filter: &Filter,
    screenshots: Option<&Path>,
) -> Vec<(String, Outcome)> {
    let schemes: Vec<_> = scheme_groups()
        .into_iter()
        .filter(|(_, contrast, screens)| filter.selects(contrast) || filter.selects(screens))
        .collect();
    if schemes.is_empty() {
        return Vec::new();
    }
    // The Bluetooth page shows the stand-in's devices; without python-dbusmock (screenshots on
    // a desktop) it shows Bluetooth as unavailable, never the machine's own.
    let bluetooth = bluetooth_stand_in();
    // Likewise the Network page and NetworkManager, and the Sound page and the sound server.
    let network = network_stand_in().map(|(stand_in, _)| stand_in);
    let sound = sound_stand_in();
    // Likewise Printers & Scanners with CUPS, and SANE with its test backend.
    let printers = printers_stand_in(true);
    let sane = SaneFixture::new("test\n");
    let fixture = match fixture(SWAYFX, &format!("{STORED}{DIRECTIVES}"), USERS, true) {
        Ok(fixture) => fixture,
        Err(error) => {
            return vec![(
                "contrast: the settings".to_owned(),
                Err(format!("  can't set up the settings: {error}")),
            )];
        }
    };
    let mut results = Vec::new();
    for (dark, contrast, screens) in schemes {
        set_dark(settings, dark);
        let scheme = if dark { "dark" } else { "light" };
        if filter.selects(&contrast) {
            let checks = || {
                let window = Window::with_model(&fixture.model);
                use_stand_in(&window, bluetooth.as_ref().ok());
                if let Ok(network) = &network {
                    window.use_network_bus(NetworkBus::Address(network.address().to_owned()));
                }
                if let Ok(sound) = &sound {
                    window.use_sound_server(SoundServer::Address(sound.server()));
                }
                if let Ok(printers) = &printers {
                    window.use_print_service(print_service(printers));
                }
                use_sane(&window, sane.as_ref().ok());
                window.present();
                let mut pages = Vec::new();
                for page in Page::ALL {
                    let outcome = check_page(&window, page, screenshots, scheme);
                    pages.push((format!("contrast: {} ({scheme})", page.id()), outcome));
                }
                window.destroy();
                pages
            };
            results.extend(run(&contrast, Box::new(checks)));
        }
        if filter.selects(&screens) {
            results.extend(run(
                &screens,
                Box::new(|| check_screens(screenshots, scheme)),
            ));
        }
    }
    results
}

/// Runs the checks of `group` and adds the checks of what they caused ([`measured::checked`]). A
/// check that panics fails the group with the panic's message, and the next group still runs. A
/// panic in a callback GTK calls still ends the program: it can't unwind through GTK.
fn run(
    group: &str,
    checks: Box<dyn FnOnce() -> Vec<(String, Outcome)> + '_>,
) -> Vec<(String, Outcome)> {
    let results =
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(checks)).unwrap_or_else(|payload| {
            let message = payload
                .downcast_ref::<&str>()
                .map(|message| (*message).to_owned())
                .or_else(|| payload.downcast_ref::<String>().cloned())
                .unwrap_or_else(|| "a panic without a message".to_owned());
            vec![(
                format!("{group}: its checks run to the end"),
                Err(format!(
                    "  a check panicked, so the group's later checks didn't run: {message}"
                )),
            )]
        });
    measured::checked(group, results)
}

/// Every group after the contrast and the screens, in the order they run.
fn groups(settings: &gtk::Settings) -> Vec<Group<'_>> {
    let mut groups = groups_without_settings();
    groups.push((
        WELCOME.to_owned(),
        Box::new(move || check_welcomes(settings)),
    ));
    groups
}

/// The groups of [`groups`] but the last, which needs GTK's settings.
fn groups_without_settings() -> Vec<Group<'static>> {
    fn group(
        name: &str,
        checks: impl FnOnce() -> Vec<(String, Outcome)> + 'static,
    ) -> Group<'static> {
        (name.to_owned(), Box::new(checks))
    }
    vec![
        group("keyboard navigation", || {
            vec![
                ("keyboard: sidebar".to_owned(), check_sidebar_keyboard()),
                ("keyboard: Esc goes back".to_owned(), check_escape()),
                (
                    "window: pages come in, and nothing moves once it rests".to_owned(),
                    check_window_rests(),
                ),
            ]
        }),
        group("components", components::check_components),
        group("links", check_links),
        group("searches", check_searches),
        group("narrow", check_narrow),
        group("setting rows", check_setting_rows),
        group("safety net", check_safety_net),
        group("reload", check_reload),
        group("generated", check_generated),
        group("about", || {
            vec![
                (
                    "about: the key rows and the project's links".to_owned(),
                    check_about(),
                ),
                (
                    "about: the System Details dialog and its copy".to_owned(),
                    check_system_details(),
                ),
                (
                    "about: the checkup, its fixes and its report".to_owned(),
                    check_checkup(),
                ),
                (
                    "about: the history, a restore behind the safety net, the export".to_owned(),
                    check_backup(),
                ),
            ]
        }),
        group("sections", check_sections),
        group("theme", || {
            vec![
                (
                    "theme: the accent follows sway's focus color".to_owned(),
                    check_accent(),
                ),
                (
                    "theme: light, dark and more contrast".to_owned(),
                    check_wishes(),
                ),
                (
                    "theme: the user's gtk.css paints nothing".to_owned(),
                    check_users_css(),
                ),
            ]
        }),
        group("devices", check_devices),
        group("displays", check_displays),
        group("wallpaper", check_wallpaper),
        group("bluetooth", check_bluetooth_pages),
        group("sound", check_sound_pages),
        group("network", check_network_pages),
        group("printers", check_printers_pages),
        group("region", check_region_pages),
        group("power", check_power_pages),
        group("brightness", check_brightness),
        group("keyboard", check_keyboard),
        group("windows", check_windows),
        group("indicators", check_indicators),
        group("look", check_look),
        group("performance", check_performance),
        group("shortcuts", check_shortcuts),
        group("gestures", check_gestures),
        group("places", check_places),
        group("swayosd", check_swayosd),
        group("apps", check_apps),
        group("environment", check_environment),
        group("helper programs", check_helper_programs),
        group("notifications", check_notifications),
        group("bar", check_bar_pages),
    ]
}

/// Prints each result as the test harness does and the summary; fails if one failed.
fn report(results: &[(String, Outcome)]) -> ExitCode {
    let mut failed = 0;
    for (name, outcome) in results {
        match outcome {
            Ok(()) => println!("test {name} ... ok"),
            Err(message) => {
                failed += 1;
                println!("test {name} ... FAILED\n{message}");
            }
        }
    }
    println!(
        "\nGUI test result: {} passed; {failed} failed",
        results.len() - failed
    );
    if failed == 0 {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}
