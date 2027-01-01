// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The Screenshots & Clipboard page's own parts, which [`PageView`](super::PageView) adds to the
//! rows built from the registry:
//!
//! - the keys as keycaps in place of a text field (the keys of the terminal and the launcher of
//!   Apps & Autostart too): the row opens Keyboard Shortcuts at their binding, where they are
//!   changed; below each, what it takes the place of;
//! - below each switch, the programs it needs that aren't installed and the packages that have
//!   them, or what it works with;
//! - below the file names, the name of the next file;
//! - below the clipboard history: the note that it keeps passwords unless the password manager
//!   marks them, whether this system leaves those out, a line of the user's config that starts a
//!   history already, and _Clear History…_;
//! - below the recording switch, while a recording runs, the sign of it with _Stop_.
//!
//! The watcher of the history follows its switch and size through the model
//! ([`Model::plan_after_change`](crate::model::Model)).

use std::cell::Cell;
use std::rc::Rc;

use gtk::glib;
use gtk::prelude::*;
use sway_things_core::apps::launchers;
use sway_things_core::bindings::{RowKind, owned};
use sway_things_core::capture::shortcuts::Shortcut;
use sway_things_core::capture::tools;
use sway_things_core::capture::{
    AFTERWARDS, FILE_NAME, FOLDER, HISTORY, RECORDING, RECORDING_FILE_NAME, clipboard, name,
    record, shot,
};
use sway_things_core::registry::{ConfigFile, Page, Registry, Value};
use sway_things_core::sway_config::bindings::{Keymap, Modifiers};

use super::SettingRow;
use super::shortcuts::{self, GdkKeymap};
use crate::i18n::{Msg, Rich, msg, tr, trf, trf_rich};
use crate::model::Model;
use crate::style;
use crate::widgets::dialog::{confirm, window_of};
use crate::widgets::list;
use crate::widgets::live::on_screen;
use crate::widgets::problem::Problem;
use sway_things_ui::ask::Weight;

// Messages used inside `glib::clone!` blocks, which xgettext can't look into: they are marked
// out here.
/// The keys of a row without keys.
const NO_KEY: Msg = msg!("No key");
/// The line of the next file name.
const NEXT: Msg = msg!("Next: {name}");
/// The sign of a recording that runs.
const RECORDING_NOW: Msg = msg!("Recording now: {file}");
/// That the history couldn't be cleared.
const NOT_CLEARED: Msg = msg!("The history couldn’t be cleared: {error}");
/// The sign of a recording that runs, without a file.
const RECORDING_NOW_PLAIN: Msg = msg!("Recording now");

/// The generated files the page writes to: the keys go to the bindings, the history's watcher
/// is started from the hooks.
pub fn files(page: Page) -> Vec<ConfigFile> {
    if page == Page::ScreenshotsClipboard {
        vec![ConfigFile::Bindings, ConfigFile::Hooks]
    } else {
        Vec::new()
    }
}

/// Whether `key` is the keys of the terminal or the launcher of Apps & Autostart, whose rows
/// show their keys like those of the page.
fn is_app_keys(key: &str) -> bool {
    launchers::BINDINGS
        .iter()
        .any(|binding| binding.keys_key == key)
}

/// Puts the keys, which open their binding on Keyboard Shortcuts, in place of the text field of
/// a row of keys: those of the page, and those of the terminal and the launcher of Apps &
/// Autostart.
pub fn follow(model: &Model, row: &SettingRow) {
    let Some(setting) = row.setting() else {
        return;
    };
    let key = setting.key();
    if Shortcut::of(key).is_none() && !is_app_keys(key) {
        return;
    }
    let Some(entry) = row.entry() else {
        return;
    };
    entry.set_visible(false);
    key_link(model, row, key);
}

/// What goes below a row of the page.
pub fn below(model: &Model, row: &SettingRow) -> Vec<gtk::Widget> {
    let Some(setting) = row.setting() else {
        return Vec::new();
    };
    let key = setting.key();
    if Shortcut::of(key).is_some() {
        return vec![clashes(model, RowKind::Feature { key })];
    }
    match key {
        HISTORY => {
            vec![note(launcher_line()).upcast(), history_note(model)]
        }
        RECORDING => vec![recording_note(), recording_status()],
        FILE_NAME => vec![next_name(model, FILE_NAME, &shot::EXTENSIONS)],
        RECORDING_FILE_NAME => vec![next_name(model, RECORDING_FILE_NAME, &record::EXTENSIONS)],
        AFTERWARDS => vec![note(editor_line()).upcast()],
        _ => Vec::new(),
    }
}

/// A note with `text` below a row.
fn note(text: impl Into<Rich>) -> gtk::Box {
    let note = crate::widgets::message::notes();
    note.append(&crate::widgets::text::dim(text));
    note
}

/// What takes the place of what for the bindings of the rows of `kind`, following the model.
pub(crate) fn clashes(model: &Model, kind: RowKind) -> gtk::Widget {
    let note = crate::widgets::message::notes();
    let follow = glib::clone!(
        #[weak]
        note,
        move |model: &Model| {
            while let Some(child) = note.first_child() {
                note.remove(&child);
            }
            let keymap = GdkKeymap::of_default();
            let keymap = keymap.as_ref().map(|keymap| keymap as &dyn Keymap);
            if let Some(listing) = model.bindings(keymap) {
                for row in listing.rows() {
                    if row.kind == kind {
                        for clash in &row.clashes {
                            note.append(&shortcuts::clash_line(clash));
                        }
                    }
                }
            }
            note.set_visible(note.first_child().is_some());
        }
    );
    follow(model);
    model.connect_changed(follow);
    note.upcast()
}

/// Which launcher shows the history, or that none is installed.
fn launcher_line() -> String {
    match tools::launcher() {
        Some(launcher) => trf(
            msg!("The history opens in {launcher}"),
            &[("launcher", &launcher.program.name)],
        ),
        None => tr(msg!(
            "No launcher can show the history. Install fuzzel, wofi, rofi, tofi or bemenu."
        ))
        .to_owned(),
    }
}

/// Which editor _Edit_ opens, or that none is installed.
fn editor_line() -> String {
    match tools::editor() {
        Some(editor) => trf(msg!("“Edit” opens {editor}"), &[("editor", &editor.name)]),
        None => tr(msg!(
            "To edit screenshots, install swappy or satty. Without one there is no “Edit”."
        ))
        .to_owned(),
    }
}

/// What a recording needs and what it records with.
fn recording_note() -> gtk::Widget {
    let text = tools::recorder().map(|recorder| {
        trf(
            msg!("Records with {recorder}, and a region is selected with slurp"),
            &[("recorder", &recorder.name)],
        )
    });
    let note = note(text.clone().unwrap_or_default());
    note.set_visible(text.is_some());
    note.upcast()
}

/// The name of the next file of the pattern `key`, at the folder set, following the model and
/// the clock.
fn next_name(model: &Model, key: &'static str, extensions: &'static [&'static str]) -> gtk::Widget {
    let label = crate::widgets::text::dim("");
    let note = crate::widgets::message::notes();
    note.append(&label);
    let text = |model: &Model, key: &str| -> String {
        let value = |key: &str| {
            Registry::builtin()
                .get(key)
                .and_then(|setting| model.view(setting, None))
                .and_then(|view| match view.value {
                    Value::Text(text) => Some(text),
                    _ => None,
                })
                .unwrap_or_default()
        };
        let folder = name::folder(&value(FOLDER), &name::Env::process());
        name::next_name(&value(key), &folder, extensions).unwrap_or_default()
    };
    let refresh = Rc::new(glib::clone!(
        #[weak]
        label,
        #[weak]
        model,
        move || {
            let name = text(&model, key);
            label.set_visible(!name.is_empty());
            label.set_text(&trf(NEXT, &[("name", &name)]));
        }
    ));
    refresh();
    let on_change = Rc::clone(&refresh);
    model.connect_changed(move |_| on_change());
    // The time in the name moves on; only while the line is on screen.
    let tick = Rc::clone(&refresh);
    glib::timeout_add_seconds_local(
        1,
        glib::clone!(
            #[weak]
            label,
            #[upgrade_or]
            glib::ControlFlow::Break,
            move || {
                if on_screen(&label) {
                    tick();
                }
                glib::ControlFlow::Continue
            }
        ),
    );
    note.upcast()
}

/// The note about passwords, a line of the user's config that starts a history already, and
/// _Clear History…_.
fn history_note(model: &Model) -> gtk::Widget {
    let note = crate::widgets::message::notes();
    let label = crate::widgets::text::dim(tr(privacy_text(None)));
    note.append(&label);
    // Asking the tools for their versions waits for them: off the main context.
    glib::spawn_future_local(glib::clone!(
        #[weak]
        label,
        async move {
            if let Ok(skips) = gtk::gio::spawn_blocking(clipboard::skips_passwords).await {
                label.set_label(tr(privacy_text(skips)));
            }
        }
    ));
    if let Some(place) = own_history(model) {
        note.append(&crate::widgets::text::dim(trf_rich(
            msg!(
                "Your config starts a clipboard history already, at {place}. While it runs, Sway \
                 Things starts none."
            ),
            &[("place", &place)],
        )));
    } else if let Some(pid) = clipboard::foreign_watcher() {
        note.append(&crate::widgets::text::dim(trf(
            msg!(
                "A clipboard history of your own already runs as wl-paste, process {pid}. While it \
                 runs, Sway Things starts none."
            ),
            &[("pid", &pid)],
        )));
    }
    let clear = gtk::Button::with_label(tr(msg!("Clear History…")));
    clear.set_halign(gtk::Align::Start);
    clear.set_sensitive(tools::CLIPHIST.installed());
    let problem = Problem::default();
    let done = crate::widgets::text::dim(tr(msg!("The history is empty")));
    done.set_visible(false);
    let line = gtk::Box::new(gtk::Orientation::Vertical, 6);
    line.append(&clear);
    line.append(&done);
    note.append(&problem.below(&line, &clear));
    clear.connect_clicked(move |button| confirm_clear(button, &problem, &done));
    note.upcast()
}

/// What the history note says about passwords, from whether the tools leave them out (`None`
/// when that isn't known).
fn privacy_text(skips: Option<bool>) -> Msg {
    match skips {
        Some(true) => msg!(
            "The history keeps everything you copy. Passwords that your password manager marks as \
             such, as KeePassXC does, are left out."
        ),
        Some(false) => msg!(
            "The history keeps everything you copy, passwords too. Leaving out what a password \
             manager marks needs wl-clipboard 2.3 and cliphist 0.5 or newer."
        ),
        None => msg!(
            "The history keeps everything you copy, passwords too, unless your password manager \
             marks them and wl-clipboard 2.3 and cliphist 0.5 or newer are installed"
        ),
    }
}

/// Where the user's config starts cliphist or clipman itself, as `file:line`.
fn own_history(model: &Model) -> Option<String> {
    let status = model.status()?;
    clipboard::own_history(&status.config().directives).map(|directive| {
        format!(
            "{}:{}",
            super::setting_row::tilde(&directive.file),
            directive.line
        )
    })
}

/// Asks, then removes every entry of the history. `done` shows that it worked, `problem` why it
/// didn't.
fn confirm_clear(button: &gtk::Button, problem: &Problem, done: &gtk::Label) {
    let (problem, done) = (problem.clone(), done.clone());
    confirm(
        window_of(button).as_ref(),
        (
            tr(msg!("Clear the clipboard history?")),
            tr(msg!(
                "Every entry is removed, but what is on the clipboard now stays"
            )),
        ),
        tr(msg!("Clear")),
        Weight::Removes,
        move || {
            problem.clear();
            done.set_visible(false);
            glib::spawn_future_local(async move {
                // `cliphist wipe` is waited for: off the main context.
                let failed = match gtk::gio::spawn_blocking(clipboard::clear).await {
                    Ok(Ok(())) => None,
                    Ok(Err(error)) => {
                        let error = error.text().translated();
                        Some(trf(NOT_CLEARED, &[("error", &error)]))
                    }
                    Err(_) => Some(tr(msg!("The history couldn’t be cleared")).to_owned()),
                };
                match failed {
                    Some(text) => problem.say(&text.into()),
                    None => done.set_visible(true),
                }
            });
        },
    );
}

/// The sign of a recording that runs, with _Stop_; looked for every two seconds while its
/// section is on screen.
fn recording_status() -> gtk::Widget {
    let note = crate::widgets::message::notes();
    let line = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    let icon = gtk::Image::from_icon_name("media-record-symbolic");
    let label = crate::widgets::text::dim("");
    label.set_hexpand(true);
    let stop = gtk::Button::with_label(tr(msg!("Stop")));
    line.append(&icon);
    line.append(&label);
    line.append(&stop);
    let problem = Problem::default();
    note.append(&problem.below(&line, &stop));
    let refresh = glib::clone!(
        #[weak]
        note,
        #[weak]
        label,
        #[weak(rename_to = stop_button)]
        stop,
        move || {
            glib::spawn_future_local(async move {
                let running = gtk::gio::spawn_blocking(record::running)
                    .await
                    .unwrap_or_default();
                note.set_visible(!running.is_empty());
                if running.is_empty() {
                    stop_button.set_sensitive(true);
                }
                if let Some(recording) = running.first() {
                    let text = recording.file.as_deref().map_or_else(
                        || tr(RECORDING_NOW_PLAIN).to_owned(),
                        |file| trf(RECORDING_NOW, &[("file", &super::setting_row::tilde(file))]),
                    );
                    label.set_text(&text);
                }
            });
        }
    );
    refresh();
    stop.connect_clicked(move |button| {
        problem.clear();
        button.set_sensitive(false);
        let (button, problem) = (button.clone(), problem.clone());
        glib::spawn_future_local(async move {
            let stopped = stop_recording().await;
            button.set_sensitive(true);
            if let Err(error) = stopped {
                let text = trf(
                    msg!("The recording couldn’t be stopped: {error}"),
                    &[("error", &error)],
                );
                problem.say(&text.into());
            }
        });
    });
    glib::timeout_add_seconds_local(
        2,
        glib::clone!(
            #[weak]
            note,
            #[upgrade_or]
            glib::ControlFlow::Break,
            move || {
                // The list the sign is in: its own row hides with it.
                let list = note.parent().and_then(|row| row.parent());
                if list.is_some_and(|list| on_screen(&list)) {
                    refresh();
                }
                glib::ControlFlow::Continue
            }
        ),
    );
    note.set_visible(false);
    note.upcast()
}

/// Has `sway-things record --stop` stop the recording as the key does and say where the file is,
/// and waits for it on the main loop: the recorder takes a moment to finish the file, and the
/// command stays for a click on its notification. The error is what it said.
async fn stop_recording() -> Result<(), String> {
    let argv = ["sway-things", "record", "--stop"].map(std::ffi::OsStr::new);
    let process = gtk::gio::Subprocess::newv(&argv, gtk::gio::SubprocessFlags::STDERR_PIPE)
        .map_err(|error| error.to_string())?;
    let (_, said) = process
        .communicate_utf8_future(None)
        .await
        .map_err(|error| error.to_string())?;
    if process.is_successful() {
        return Ok(());
    }
    Err(said.unwrap_or_default().trim().to_owned())
}

/// Shows the keys of the row of the setting `key` as keycaps with a chevron, and makes the row
/// open Keyboard Shortcuts at their binding, where they are changed ([`owned::row_of`]).
fn key_link(model: &Model, row: &SettingRow, key: &'static str) {
    let caps = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    caps.set_valign(gtk::Align::Center);
    let line = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    line.append(&caps);
    line.append(&list::chevron());
    // The row's control, which the keyboard reaches: a flat button with the keys.
    let open = gtk::Button::new();
    open.set_has_frame(false);
    open.set_valign(gtk::Align::Center);
    open.set_child(Some(&line));
    open.connect_clicked(move |button| crate::widgets::show_binding(button, key));
    row.add_control(&open);
    if let Some(setting) = row.setting() {
        row.set_heading(
            tr(setting.title()),
            tr(msg!("Change on Keyboard Shortcuts")),
        );
    }
    // A click anywhere on the row opens the binding too, and the row shows it on hover; the
    // button keeps the focus. The page makes the rows of its lists plain once it put them
    // there, so this waits until the row is shown; a click activates the list's row.
    let linked = Cell::new(false);
    row.connect_map(move |row| {
        let Some(item) = row.parent().and_downcast::<gtk::ListBoxRow>() else {
            return;
        };
        item.set_activatable(true);
        let Some(list) = item.parent().and_downcast::<gtk::ListBox>() else {
            return;
        };
        if !linked.replace(true) {
            let item = item.downgrade();
            list.connect_row_activated(move |_, activated| {
                if item.upgrade().as_ref() == Some(activated) {
                    crate::widgets::show_binding(activated, key);
                }
            });
        }
    });
    let title = row.setting().map_or("", |setting| tr(setting.title()));
    let refresh = glib::clone!(
        #[weak]
        caps,
        #[weak]
        open,
        move |model: &Model| {
            while let Some(child) = caps.first_child() {
                caps.remove(&child);
            }
            let keymap = GdkKeymap::of_default();
            let keymap = keymap.as_ref().map(|keymap| keymap as &dyn Keymap);
            let labels: Vec<String> = model
                .bindings(keymap)
                .and_then(|listing| {
                    owned::row_of(&listing, key).map(|row| {
                        row.line
                            .labels(Modifiers::NONE, keymap)
                            .iter()
                            .map(sway_things_core::i18n::Text::translated)
                            .collect()
                    })
                })
                .unwrap_or_default();
            let keys = if labels.is_empty() {
                let none = gtk::Label::new(Some(tr(NO_KEY)));
                none.add_css_class(style::DIM);
                caps.append(&none);
                tr(NO_KEY).to_owned()
            } else {
                caps.append(&shortcuts::keycaps(&labels));
                labels.join(" + ")
            };
            open.update_property(&[gtk::accessible::Property::Label(&format!(
                "{title}: {keys}"
            ))]);
        }
    );
    refresh(model);
    model.connect_changed(refresh);
}
