// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The "Backup & Restore" section of About & Maintenance: the history of the settings files,
//! whose dialog lists the snapshots (each expands to what differs from now) with _Restore…_, and
//! the export and import of the settings as one file.
//!
//! A restore and an import ask first, listing what changes, then replace the settings behind the
//! safety net ([`Model::try_restore`], [`Model::try_import`]). The export is written only to the
//! file the user picks in the Save dialog.

use std::path::PathBuf;
use std::time::SystemTime;

use gtk::prelude::*;
use gtk::{gio, glib};
use sway_things_core::registry::{Apply, Page, Registry, Value};
use sway_things_core::state::{ChangedKey, Difference, State, local_time};
use sway_things_ui::Folding;

use super::Section;
use crate::i18n::{Msg, msg, msg_plural, ntrf, tr, trf};
use crate::model::Model;
use crate::names;
use crate::style;
use crate::widgets::dialog::{confirm, tell};
use crate::widgets::list::list_row;
use crate::widgets::rows::plain_row;
use sway_things_ui::Busy;
use sway_things_ui::ask::Weight;

/// The question before a restore; outside `glib::clone!`, which xgettext skips.
const RESTORE_QUESTION: Msg = msg!("Restore the settings of {time}?");
/// Its button that restores.
const RESTORE: Msg = msg!("Restore");

/// The most changes that run no commands a question lists before "and N more".
const LISTED: usize = 12;

/// The "Backup & Restore" section, after "Generated config".
pub(super) fn backup_section(model: &Model, body: &gtk::Box) -> Section {
    let title = msg!("Backup & Restore");
    let section = Section::new(model, Page::About, title.msgid(), tr(title), false);
    body.append(&section.folding);
    let list = gtk::ListBox::new();
    list.set_selection_mode(gtk::SelectionMode::None);
    list.add_css_class("st-section");
    list.update_property(&[gtk::accessible::Property::Label(tr(title))]);

    let show = gtk::Button::with_label(tr(msg!("Show…")));
    show.update_property(&[gtk::accessible::Property::Label(tr(msg!(
        "Show the history"
    )))]);
    let history = plain_row(tr(msg!("History")), None, &show);
    let history_subtitle = history.hint();
    list.append(&list_row(&history));

    let export = gtk::Button::with_label(tr(msg!("Export…")));
    let import = gtk::Button::with_label(tr(msg!("Import…")));
    let transfer = plain_row(
        tr(msg!("Export or import")),
        Some(tr(msg!("Your settings as one file"))),
        &export,
    );
    import.set_valign(gtk::Align::Center);
    transfer.controls().append(&import);
    list.append(&list_row(&transfer));
    section.body.append(&list);

    let weak = model.downgrade();
    show.connect_clicked(glib::clone!(
        #[strong]
        weak,
        move |button| {
            if let Some(model) = weak.upgrade() {
                show_history(button, &model);
            }
        }
    ));
    export.connect_clicked(glib::clone!(
        #[strong]
        weak,
        move |button| {
            if let Some(model) = weak.upgrade() {
                export_settings(button, &model);
            }
        }
    ));
    import.connect_clicked(glib::clone!(
        #[strong]
        weak,
        move |button| {
            if let Some(model) = weak.upgrade() {
                import_settings(button, &model);
            }
        }
    ));
    // The summary of the history, read again each time the section shows; Import waits for the
    // include line.
    let follow = glib::clone!(
        #[weak]
        history_subtitle,
        #[weak]
        import,
        move |model: &Model| {
            let writable = model.status().is_some_and(|status| status.is_active());
            import.set_sensitive(writable);
            import.set_tooltip_text(
                (!writable).then_some(tr(msg!("Add the include line to change settings"))),
            );
            let Some(state) = model.state() else { return };
            glib::spawn_future_local(async move {
                let summary = gio::spawn_blocking(move || history_summary(&state))
                    .await
                    .unwrap_or_default();
                history_subtitle.set_text(&summary);
            });
        }
    );
    follow(model);
    list.connect_map(glib::clone!(
        #[strong]
        weak,
        #[strong]
        follow,
        move |_| {
            if let Some(model) = weak.upgrade() {
                follow(&model);
            }
        }
    ));
    section
}

/// "12 snapshots, newest 2026-11-30 14:23", or that there are none.
///
/// # Blocking
///
/// Lists the history.
fn history_summary(state: &State) -> String {
    match state.snapshots() {
        Ok(snapshots) => match snapshots.first() {
            Some(newest) => ntrf(
                msg_plural!(
                    "{count} snapshot, newest {time}",
                    "{count} snapshots, newest {time}"
                ),
                snapshots.len(),
                &[
                    ("count", &snapshots.len()),
                    ("time", &local_time(newest.taken_at())),
                ],
            ),
            None => tr(msg!(
                "No snapshots yet. One is taken each time the settings are saved."
            ))
            .to_owned(),
        },
        Err(error) => error.text().translated(),
    }
}

/// A snapshot as the dialog lists it.
struct Entry {
    id: String,
    time: String,
    /// What differs from now; `None` if the snapshot can't be read.
    differences: Option<Vec<Difference>>,
    /// Whether the options of the bar's items differ too.
    bar_items: bool,
}

/// Opens the history dialog over the window of `from`.
fn show_history(from: &gtk::Button, model: &Model) {
    let Some(state) = model.state() else { return };
    let (window, content) = dialog(from, tr(msg!("History")));
    let busy = Busy::default();
    busy.set_halign(gtk::Align::Center);
    content.append(&busy);
    window.present();
    let writable = model.status().is_some_and(|status| status.is_active());
    let weak = model.downgrade();
    glib::spawn_future_local(glib::clone!(
        #[weak]
        window,
        #[weak]
        content,
        #[weak]
        busy,
        async move {
            let entries = gio::spawn_blocking(move || {
                state.snapshots().map(|snapshots| {
                    snapshots
                        .iter()
                        .map(|snapshot| Entry {
                            id: snapshot.id().to_owned(),
                            time: local_time(snapshot.taken_at()),
                            differences: state.differences(snapshot.id()).ok(),
                            bar_items: state.restores_bar_items(snapshot.id()).unwrap_or(false),
                        })
                        .collect::<Vec<_>>()
                })
            })
            .await;
            content.remove(&busy);
            let entries = match entries {
                Ok(Ok(entries)) => entries,
                Ok(Err(error)) => {
                    content.append(&crate::widgets::text::styled(
                        error.text().translated(),
                        &[style::DIM],
                    ));
                    return;
                }
                Err(_) => return,
            };
            if entries.is_empty() {
                content.append(&crate::widgets::text::styled(
                    tr(msg!(
                        "No snapshots yet. One is taken each time the settings are saved."
                    )),
                    &[style::DIM],
                ));
                return;
            }
            let list = gtk::ListBox::new();
            list.set_selection_mode(gtk::SelectionMode::None);
            list.add_css_class("st-section");
            list.update_property(&[gtk::accessible::Property::Label(tr(msg!("History")))]);
            for entry in entries {
                list.append(&list_row(&entry_row(&entry, &window, &weak, writable)));
            }
            content.append(&list);
        }
    ));
}

/// The row of a snapshot: its time, which expands to what differs from now, and _Restore…_.
fn entry_row(
    entry: &Entry,
    window: &gtk::Window,
    model: &glib::WeakRef<Model>,
    writable: bool,
) -> gtk::Box {
    let details = gtk::Box::new(gtk::Orientation::Vertical, 4);
    details.set_margin_top(6);
    details.set_margin_start(18);
    let mut lines = match &entry.differences {
        None => vec![tr(msg!("This snapshot can’t be read")).to_owned()],
        Some(differences) if differences.is_empty() && !entry.bar_items => {
            vec![tr(msg!("Same as now")).to_owned()]
        }
        Some(differences) => differences.iter().map(difference_line).collect(),
    };
    let mut changes: Vec<Change> = entry.differences.iter().flatten().map(Change::of).collect();
    if entry.bar_items {
        let line = tr(msg!("The options of the bar's items")).to_owned();
        lines.push(line.clone());
        // The items can run commands.
        changes.push(Change {
            line,
            commands: true,
        });
    }
    for line in &lines {
        details.append(&crate::widgets::text::styled(line, &[style::DIM]));
    }
    let folding = Folding::new(&entry.time, &details);
    folding.set_hexpand(true);
    let restore = gtk::Button::with_label(tr(msg!("Restore…")));
    restore.set_valign(gtk::Align::Start);
    let differs = entry
        .differences
        .as_ref()
        .is_some_and(|differences| !differences.is_empty() || entry.bar_items);
    restore.set_sensitive(differs && writable);
    if !writable {
        restore.set_tooltip_text(Some(tr(msg!("Add the include line to change settings"))));
    }
    restore.update_property(&[gtk::accessible::Property::Label(&trf(
        msg!("Restore the settings of {time}"),
        &[("time", &entry.time)],
    ))]);
    let (id, time) = (entry.id.clone(), entry.time.clone());
    let keys: Vec<ChangedKey> = entry
        .differences
        .iter()
        .flatten()
        .map(|difference| difference.key.clone())
        .collect();
    restore.connect_clicked(glib::clone!(
        #[weak]
        window,
        #[strong]
        model,
        move |_| {
            let question = trf(RESTORE_QUESTION, &[("time", &time)]);
            let id = id.clone();
            let closing = window.clone();
            ask(
                &window,
                &question,
                &changes_detail(&changes, &keys),
                tr(RESTORE),
                {
                    let model = model.clone();
                    move || {
                        if let Some(model) = model.upgrade() {
                            model.try_restore(&id);
                        }
                        closing.close();
                    }
                },
            );
        }
    ));
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    row.append(&folding);
    row.append(&restore);
    row
}

/// A setting that differs: "Section › Title (device): now → then".
fn difference_line(difference: &Difference) -> String {
    let shown = |value: &Option<Value>| {
        value.as_ref().map_or_else(
            // TRANSLATORS: In what a restore or an import changes: no value is stored.
            || tr(msg!("not set")).to_owned(),
            Value::shown,
        )
    };
    trf(
        msg!("{setting}: {now} → {then}"),
        &[
            ("setting", &setting_name(&difference.key)),
            ("now", &shown(&difference.now)),
            ("then", &shown(&difference.then)),
        ],
    )
}

/// The setting of `key` as the user knows it: "Section › Title", with its device.
fn setting_name(key: &ChangedKey) -> String {
    let name = Registry::builtin().get(key.key).map_or_else(
        || key.key.to_owned(),
        |setting| names::with_place(setting, None),
    );
    match &key.device {
        Some(device) => format!("{name} ({device})"),
        None => name,
    }
}

/// A line of the question whether to replace the settings.
struct Change {
    line: String,
    /// Whether it brings commands, which are never left out of the list.
    commands: bool,
}

impl Change {
    fn of(difference: &Difference) -> Self {
        let runs = Registry::builtin()
            .get(difference.key.key)
            .is_some_and(sway_things_core::registry::Setting::runs_commands);
        Self {
            line: difference_line(difference),
            commands: runs && difference.then.is_some(),
        }
    }
}

/// The detail of a question about replacing the settings: the `changes`, first and in full those
/// that run commands and then the others (shortened), the risky settings among `keys`, and that
/// the safety net asks to keep them.
fn changes_detail(changes: &[Change], keys: &[ChangedKey]) -> String {
    let (commands, others): (Vec<&Change>, Vec<&Change>) =
        changes.iter().partition(|change| change.commands);
    let mut detail = Vec::new();
    if !commands.is_empty() {
        detail.push(tr(msg!("These run commands:")).to_owned());
        detail.extend(commands.iter().map(|change| change.line.clone()));
        if !others.is_empty() {
            detail.push(String::new());
            detail.push(tr(msg!("The other changes:")).to_owned());
        }
    }
    detail.extend(others.iter().take(LISTED).map(|change| change.line.clone()));
    if others.len() > LISTED {
        let more = others.len() - LISTED;
        detail.push(ntrf(
            msg_plural!("and {count} more", "and {count} more"),
            more,
            &[("count", &more)],
        ));
    }
    let risky: Vec<String> = keys
        .iter()
        .filter(|key| {
            Registry::builtin()
                .get(key.key)
                .is_some_and(|setting| setting.apply() == Apply::Risky)
        })
        .map(setting_name)
        .collect();
    let mut text = detail.join("\n");
    text.push_str("\n\n");
    if !risky.is_empty() {
        text.push_str(&trf(
            msg!("These can lock you out: {settings}"),
            &[("settings", &risky.join(", "))],
        ));
        text.push(' ');
    }
    text.push_str(tr(msg!(
        "The settings are replaced at once and reverted unless you keep them"
    )));
    text
}

/// Asks `question` with `detail` over `window`, and calls `yes` if the user picks `accept`.
fn ask(window: &gtk::Window, question: &str, detail: &str, accept: &str, yes: impl Fn() + 'static) {
    confirm(
        Some(window),
        (question, detail),
        accept,
        Weight::Careful,
        yes,
    );
}

/// Asks where to export the settings, and writes them there.
fn export_settings(from: &gtk::Button, model: &Model) {
    let Some(state) = model.state() else { return };
    let window = from.root().and_downcast::<gtk::Window>();
    let folder = glib::user_special_dir(glib::UserDirectory::Documents)
        .filter(|dir| dir.is_dir())
        .unwrap_or_else(glib::home_dir);
    let chooser = gtk::FileDialog::builder()
        .title(tr(msg!("Export the Settings")))
        .modal(true)
        .initial_name("sway-things-settings.toml")
        .initial_folder(&gio::File::for_path(folder))
        .accept_label(tr(msg!("Export")))
        .build();
    let weak = model.downgrade();
    chooser.save(window.as_ref(), gio::Cancellable::NONE, move |result| {
        let Some(path) = result.ok().and_then(|file| file.path()) else {
            return;
        };
        let weak = weak.clone();
        let state = state.clone();
        glib::spawn_future_local(async move {
            let written = {
                let path = path.clone();
                gio::spawn_blocking(move || {
                    // The local time zone may be read from disk.
                    let exported = local_time(SystemTime::now());
                    let written = state.export_to(&path, &exported);
                    written.map_err(|error| error.to_string())
                })
                .await
                .unwrap_or_else(|_| Err("the write stopped".to_owned()))
            };
            if let (Err(error), Some(model)) = (written, weak.upgrade()) {
                model.emit_problem(&trf(
                    msg!("The settings couldn’t be exported to {file}: {error}"),
                    &[("file", &path.display()), ("error", &error)],
                ));
            }
        });
    });
}

/// Asks for a file to import, shows what it changes, and imports it on yes.
fn import_settings(from: &gtk::Button, model: &Model) {
    let Some(window) = from.root().and_downcast::<gtk::Window>() else {
        return;
    };
    let filter = gtk::FileFilter::new();
    filter.set_name(Some(tr(msg!("Settings files"))));
    filter.add_suffix("toml");
    let filters = gio::ListStore::new::<gtk::FileFilter>();
    filters.append(&filter);
    let chooser = gtk::FileDialog::builder()
        .title(tr(msg!("Import Settings")))
        .modal(true)
        .filters(&filters)
        .accept_label(tr(msg!("Import")))
        .build();
    let weak = model.downgrade();
    let parent = window.clone();
    chooser.open(Some(&parent), gio::Cancellable::NONE, move |result| {
        let Some(path) = result.ok().and_then(|file| file.path()) else {
            return;
        };
        let weak = weak.clone();
        let window = window.clone();
        glib::spawn_future_local(async move {
            let read = read_file(path).await;
            let Some(model) = weak.upgrade() else { return };
            let text = match read {
                Ok(text) => text,
                Err(error) => {
                    model.emit_problem(&error);
                    return;
                }
            };
            confirm_import(&window, &model, text);
        });
    });
}

/// The text of the file at `path`, read off the main loop, or the message why it can't be.
async fn read_file(path: PathBuf) -> Result<String, String> {
    let shown = path.display().to_string();
    gio::spawn_blocking(move || sway_things_core::state::read_text(&path))
        .await
        .map_err(|_| shown.clone())
        .and_then(|read| read.map_err(|error| format!("{shown}: {error}")))
}

/// Shows what importing `text` changes and imports it on yes.
fn confirm_import(window: &gtk::Window, model: &Model, text: String) {
    let Some(mut preview) = model.state() else {
        return;
    };
    let before = preview.clone();
    let imported = match preview.import(&text) {
        Ok(imported) => imported,
        Err(error) => {
            model.emit_problem(&trf(
                msg!("The settings weren’t imported: {error}"),
                &[("error", &error.text().translated())],
            ));
            return;
        }
    };
    let keys = imported.changes.keys;
    let changes: Vec<Change> = keys
        .iter()
        .map(|key| {
            Change::of(&Difference {
                key: key.clone(),
                now: before.get(key.key, key.device.as_deref()).cloned(),
                then: preview.get(key.key, key.device.as_deref()).cloned(),
            })
        })
        .collect();
    let mut detail = if keys.is_empty() {
        tr(msg!("The file holds the settings you have now")).to_owned()
    } else {
        changes_detail(&changes, &keys)
    };
    if !imported.ignored.is_empty() {
        let ignored: Vec<String> = imported
            .ignored
            .iter()
            .map(crate::i18n::Text::translated)
            .collect();
        detail.push_str("\n\n");
        detail.push_str(&trf(
            msg!("Left out, because Sway Things doesn’t know them: {entries}"),
            &[("entries", &ignored.join("; "))],
        ));
    }
    if keys.is_empty() {
        tell(Some(window), tr(msg!("Nothing to import")), &detail);
        return;
    }
    let weak = model.downgrade();
    ask(
        window,
        tr(msg!("Import these settings?")),
        &detail,
        tr(msg!("Import")),
        move || {
            if let Some(model) = weak.upgrade() {
                model.try_import(text.clone());
            }
        },
    );
}

/// A dialog titled `title` over the window of `from`, which Escape closes, and its content.
fn dialog(from: &impl IsA<gtk::Widget>, title: &str) -> (gtk::Window, gtk::Box) {
    let window = gtk::Window::builder()
        .modal(true)
        .resizable(true)
        .destroy_with_parent(true)
        .default_width(560)
        .default_height(560)
        .title(title)
        .build();
    window.set_transient_for(from.root().and_downcast::<gtk::Window>().as_ref());
    window.add_css_class("st-dialog");
    window.add_css_class("st-history");
    window.set_titlebar(Some(&gtk::HeaderBar::new()));
    let content = gtk::Box::new(gtk::Orientation::Vertical, 12);
    content.set_margin_top(18);
    content.set_margin_bottom(18);
    content.set_margin_start(20);
    content.set_margin_end(20);
    let scroller = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .child(&content)
        .vexpand(true)
        .build();
    window.set_child(Some(&scroller));
    crate::widgets::dialog::on_escape(&window, GtkWindowExt::close);
    (window, content)
}
