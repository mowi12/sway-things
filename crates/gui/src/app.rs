// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The `GtkApplication` of Sway Things.
//!
//! The application is unique on the session bus: starting `sway-things-gui` again hands its
//! command line to the running instance, which opens the link and presents its window. The link
//! is the only argument, a page id or the key of a setting (`sway-things-gui keyboard`,
//! `sway-things-gui input.keyboard.repeat_rate`). The action `app.open` opens a link too, e.g.
//! `gapplication action io.github.mowi12.SwayThings open "'keyboard'"`; an empty link only
//! presents the window. `Ctrl+Q` quits with `app.quit` and `Ctrl+W` closes the window with GTK's
//! own `window.close`. A window that a link opened directly at a page is closed by Esc too
//! ([`Window::escape`]).

use std::cell::{Cell, RefCell};
use std::ops::ControlFlow;
use std::rc::Rc;

use gtk::prelude::*;
use gtk::{gio, glib};
use sway_things_core::hook_program::HookProgram;
use sway_things_core::registry::{Link, Registry};

use crate::args;
use crate::i18n::{msg, tr, trf};
use crate::icons;
use crate::model::Model;
use crate::style;
use crate::theme;
use crate::window::Window;

/// The application id: the D-Bus name and the sway `app_id` of the window, so users can match it in
/// `for_window` rules.
pub const APP_ID: &str = "io.github.mowi12.SwayThings";

/// The exit status for wrong arguments, as the CLI uses it.
const USAGE: u8 = 2;

/// The window while it loads: the link to open once it is there.
#[derive(Debug, Default)]
struct Loading {
    /// Whether the window is being built.
    started: Cell<bool>,
    /// The link asked for last while the window loads.
    link: RefCell<Option<Link<'static>>>,
}

/// Builds the application: loads the style sheet and follows the light/dark preference on
/// startup, and opens the window, at a link if one is given, on activation, on a command line and
/// with the action `app.open`.
pub fn build() -> gtk::Application {
    let app = gtk::Application::builder()
        .application_id(APP_ID)
        .flags(gio::ApplicationFlags::HANDLES_COMMAND_LINE)
        .build();
    app.add_main_option(
        "version",
        glib::Char::from(b'\0'),
        glib::OptionFlags::NONE,
        glib::OptionArg::None,
        // GLib translates the words of its help around it; the man page keeps the English text.
        tr(msg!("Print the versions of Sway Things and GTK")),
        None,
    );
    // Before the application registers on the bus: no running instance, no display needed.
    app.connect_handle_local_options(|_, options| {
        if options.contains("version") {
            print!("{}", version_text());
            ControlFlow::Break(glib::ExitCode::SUCCESS)
        } else {
            ControlFlow::Continue(())
        }
    });
    let loading = Rc::new(Loading::default());
    app.connect_startup(glib::clone!(
        #[strong]
        loading,
        move |app| {
            crate::stalls::watch();
            style::load();
            icons::register();
            theme::follow_portal();
            let open = gio::ActionEntry::builder("open")
                .parameter_type(Some(&String::static_variant_type()))
                .activate(glib::clone!(
                    #[strong]
                    loading,
                    move |app: &gtk::Application, _, parameter| {
                        let text = parameter.and_then(String::from_variant).unwrap_or_default();
                        if text.is_empty() {
                            present(app, &loading, None);
                            return;
                        }
                        match Link::parse(&text, Registry::builtin()) {
                            Ok(link) => present(app, &loading, Some(link)),
                            Err(error) => eprintln!("sway-things-gui: {error}"),
                        }
                    }
                ))
                .build();
            app.add_action_entries([open]);
            add_shortcuts(app);
        }
    ));
    app.connect_activate(glib::clone!(
        #[strong]
        loading,
        move |app| present(app, &loading, None)
    ));
    app.connect_command_line(|app, command_line| {
        let arguments = command_line.arguments();
        let links: Vec<String> = arguments
            .iter()
            .skip(1)
            .map(|argument| argument.to_string_lossy().into_owned())
            .collect();
        match args::link_argument(&links) {
            Ok(None) => {
                app.activate();
                glib::ExitCode::SUCCESS
            }
            Ok(Some(link)) => {
                app.activate_action("open", Some(&args::link_text(&link).to_variant()));
                glib::ExitCode::SUCCESS
            }
            Err(error) => {
                let message = trf(
                    msg!("error: {message}"),
                    &[("message", &error.text().translated())],
                );
                command_line.printerr_literal(&format!("{message}\n"));
                glib::ExitCode::new(USAGE)
            }
        }
    });
    app
}

/// Adds `app.quit` on `Ctrl+Q` and puts GTK's `window.close` on `Ctrl+W`. Both close the windows
/// of `app` through their close request, so a risky change that waits is reverted before the app
/// quits. The dialogs belong to no application, so they keep their own keys.
pub fn add_shortcuts(app: &gtk::Application) {
    let quit = gio::ActionEntry::builder("quit")
        .activate(|app: &gtk::Application, _, _| {
            for window in app.windows() {
                window.close();
            }
        })
        .build();
    app.add_action_entries([quit]);
    app.set_accels_for_action("app.quit", &["<Control>q"]);
    app.set_accels_for_action("window.close", &["<Control>w"]);
}

/// What `--version` prints: the version of Sway Things, then the version of GTK it runs with,
/// which `sway-things doctor` reads.
pub fn version_text() -> String {
    format!(
        "sway-things-gui {}\nGTK {}\n",
        env!("CARGO_PKG_VERSION"),
        crate::widgets::gtk_version()
    )
}

/// Presents the window of `app` at `link`, if one is given. The first time, it builds the window
/// once the settings are loaded; a link asked for meanwhile is opened when it is there.
fn present(app: &gtk::Application, loading: &Rc<Loading>, link: Option<Link<'static>>) {
    if let Some(window) = app
        .windows()
        .into_iter()
        .find_map(|window| window.downcast::<Window>().ok())
    {
        window.stay();
        if let Some(link) = link {
            window.open_from_outside(&link, false);
        }
        window.present();
        return;
    }
    if link.is_some() {
        loading.link.replace(link);
    }
    if loading.started.replace(true) {
        return;
    }
    // Loading connects to sway; the application stays up until the window is there.
    let hold = app.hold();
    glib::spawn_future_local(glib::clone!(
        #[strong]
        app,
        #[strong]
        loading,
        async move {
            let rules = crate::xkb::preload();
            let themes = crate::themes::preload();
            let apps = crate::apps::preload();
            // The pages ask for it as they are built; read once, it is kept.
            let installer = gio::spawn_blocking(sway_things_core::packages::Installer::detect);
            let model = Model::load().await;
            rules.await;
            themes.await;
            apps.await;
            if installer.await.is_err() {
                glib::g_debug!("sway-things", "Package manager: looking it up stopped");
            }
            let window = Window::new(&app, &model);
            follow_hook_program(&window);
            if let Some(link) = loading.link.take() {
                window.open_from_outside(&link, true);
            }
            window.present();
            crate::stalls::first_frame(&window);
            loading.started.set(false);
            drop(hold);
        }
    ));
}

/// Looks up the `sway-things` that sway runs for its hooks whenever the user turns to `window`: it
/// may have been installed or updated in a terminal meanwhile.
fn follow_hook_program(window: &Window) {
    window.connect_is_active_notify(|window| {
        if !window.is_active() {
            return;
        }
        if let Some(model) = window.model() {
            model.look_for_helpers();
        }
        glib::spawn_future_local(glib::clone!(
            #[weak]
            window,
            async move {
                if let Ok(program) = gio::spawn_blocking(HookProgram::in_path).await {
                    window.set_hook_program(program);
                }
            }
        ));
    });
}

/// Runs the application until its last window closes.
pub fn run() -> glib::ExitCode {
    build().run()
}
