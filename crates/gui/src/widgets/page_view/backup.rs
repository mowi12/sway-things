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

use super::Section;
use crate::i18n::{Msg, msg, msg_plural, ntrf, tr, trf};
use crate::model::Model;
use crate::style;
use crate::widgets::list::list_row;

/// The question before a restore; outside `glib::clone!`, which xgettext skips.
const RESTORE_QUESTION: Msg = msg!("Restore the settings of {time}?");
/// Its button that restores.
const RESTORE: Msg = msg!("Restore");

/// The most changes a question lists before "and N more".
const LISTED: usize = 12;

/// The "Backup & Restore" section, after "Generated config".
pub(super) fn backup_section(model: &Model, body: &gtk::Box) -> Section {
    let title = msg!("Backup & Restore");
    let section = Section::new(model, Page::About, title.msgid(), tr(title), false);
    body.append(&section.header);
    body.append(&section.body);
    let list = gtk::ListBox::new();
    list.set_selection_mode(gtk::SelectionMode::None);
    list.add_css_class("st-section");
    list.update_property(&[gtk::accessible::Property::Label(tr(title))]);

    let (history, history_subtitle) = text_row(tr(msg!("History")), "");
    let show = gtk::Button::with_label(tr(msg!("Show…")));
    show.set_valign(gtk::Align::Center);
    show.update_property(&[gtk::accessible::Property::Label(tr(msg!(
        "Show the history"
    )))]);
    history.append(&show);
    list.append(&list_row(&history));

    let (transfer, _) = text_row(
        tr(msg!("Export or import")),
        tr(msg!("Your settings as one file")),
    );
    let export = gtk::Button::with_label(tr(msg!("Export…")));
    let import = gtk::Button::with_label(tr(msg!("Import…")));
    for button in [&export, &import] {
        button.set_valign(gtk::Align::Center);
        transfer.append(button);
    }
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

/// A row with `title` above `subtitle` on the left, to append its controls to, and the label of
/// the subtitle.
fn text_row(title: &str, subtitle: &str) -> (gtk::Box, gtk::Label) {
    let title = gtk::Label::new(Some(title));
    title.set_xalign(0.0);
    title.add_css_class("st-row-title");
    let subtitle = gtk::Label::new(Some(subtitle));
    subtitle.set_xalign(0.0);
    subtitle.set_wrap(true);
    subtitle.add_css_class(style::DIM);
    let text = gtk::Box::new(gtk::Orientation::Vertical, 2);
    text.set_hexpand(true);
    text.append(&title);
    text.append(&subtitle);
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    row.append(&text);
    (row, subtitle)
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
                "No snapshots yet: one is taken each time the settings are saved"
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
}

/// Opens the history dialog over the window of `from`.
fn show_history(from: &gtk::Button, model: &Model) {
    let Some(state) = model.state() else { return };
    let (window, content) = dialog(from, tr(msg!("History")));
    let spinner = gtk::Spinner::new();
    spinner.set_halign(gtk::Align::Center);
    spinner.start();
    content.append(&spinner);
    window.present();
    let writable = model.status().is_some_and(|status| status.is_active());
    let weak = model.downgrade();
    glib::spawn_future_local(glib::clone!(
        #[weak]
        window,
        #[weak]
        content,
        #[weak]
        spinner,
        async move {
            let entries = gio::spawn_blocking(move || {
                state.snapshots().map(|snapshots| {
                    snapshots
                        .iter()
                        .map(|snapshot| Entry {
                            id: snapshot.id().to_owned(),
                            time: local_time(snapshot.taken_at()),
                            differences: state.differences(snapshot.id()).ok(),
                        })
                        .collect::<Vec<_>>()
                })
            })
            .await;
            content.remove(&spinner);
            let entries = match entries {
                Ok(Ok(entries)) => entries,
                Ok(Err(error)) => {
                    content.append(&wrapped(&error.text().translated(), &[style::DIM]));
                    return;
                }
                Err(_) => return,
            };
            if entries.is_empty() {
                content.append(&wrapped(
                    tr(msg!(
                        "No snapshots yet: one is taken each time the settings are saved"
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
    let lines = match &entry.differences {
        None => vec![tr(msg!("This snapshot can’t be read.")).to_owned()],
        Some(differences) if differences.is_empty() => {
            vec![tr(msg!("Same as now")).to_owned()]
        }
        Some(differences) => differences.iter().map(difference_line).collect(),
    };
    for line in &lines {
        details.append(&wrapped(line, &[style::DIM]));
    }
    let expander = crate::widgets::collapse::expander(&entry.time);
    expander.set_child(Some(&details));
    expander.set_hexpand(true);
    let restore = gtk::Button::with_label(tr(msg!("Restore…")));
    restore.set_valign(gtk::Align::Start);
    let differs = entry
        .differences
        .as_ref()
        .is_some_and(|differences| !differences.is_empty());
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
                &changes_detail(&lines, &keys),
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
    row.append(&expander);
    row.append(&restore);
    row
}

/// A setting that differs: "Section › Title (device): now → then".
fn difference_line(difference: &Difference) -> String {
    let shown = |value: &Option<Value>| {
        value.as_ref().map_or_else(
            // TRANSLATORS: In what a restore or an import changes: no value is stored.
            || tr(msg!("not set")).to_owned(),
            ToString::to_string,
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
        |setting| {
            let (section, title) = (tr(setting.section()), tr(setting.title()));
            if section == title {
                title.to_owned()
            } else {
                format!("{section} › {title}")
            }
        },
    );
    match &key.device {
        Some(device) => format!("{name} ({device})"),
        None => name,
    }
}

/// The detail of a question about replacing the settings: the changes in `lines` (shortened),
/// the risky settings among `keys`, and that the safety net asks to keep them.
fn changes_detail(lines: &[String], keys: &[ChangedKey]) -> String {
    let mut detail: Vec<String> = lines.iter().take(LISTED).cloned().collect();
    if lines.len() > LISTED {
        let more = lines.len() - LISTED;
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
            msg!("These can lock you out: {settings}."),
            &[("settings", &risky.join(", "))],
        ));
        text.push(' ');
    }
    text.push_str(tr(msg!(
        "The settings are replaced at once and reverted unless you keep them."
    )));
    text
}

/// Asks `question` with `detail` over `window`, and calls `yes` if the user picks `accept`.
fn ask(window: &gtk::Window, question: &str, detail: &str, accept: &str, yes: impl Fn() + 'static) {
    let dialog = gtk::AlertDialog::builder()
        .message(question)
        .detail(detail)
        .buttons([tr(msg!("Cancel")), accept])
        .cancel_button(0)
        .default_button(0)
        .modal(true)
        .build();
    dialog.choose(Some(window), gio::Cancellable::NONE, move |answer| {
        if answer == Ok(1) {
            yes();
        }
    });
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
                    let text = state.export(&local_time(SystemTime::now()));
                    std::fs::write(&path, text).map_err(|error| error.to_string())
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
    gio::spawn_blocking(move || std::fs::read_to_string(&path))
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
                msg!("The settings weren’t imported: {error}."),
                &[("error", &error.text().translated())],
            ));
            return;
        }
    };
    let keys = imported.changes.keys;
    let lines: Vec<String> = keys
        .iter()
        .map(|key| {
            difference_line(&Difference {
                key: key.clone(),
                now: before.get(key.key, key.device.as_deref()).cloned(),
                then: preview.get(key.key, key.device.as_deref()).cloned(),
            })
        })
        .collect();
    let mut detail = if keys.is_empty() {
        tr(msg!("The file holds the settings you have now.")).to_owned()
    } else {
        changes_detail(&lines, &keys)
    };
    if !imported.ignored.is_empty() {
        let ignored: Vec<String> = imported
            .ignored
            .iter()
            .map(crate::i18n::Text::translated)
            .collect();
        detail.push_str("\n\n");
        detail.push_str(&trf(
            msg!("Left out, as Sway Things doesn’t know them: {entries}"),
            &[("entries", &ignored.join("; "))],
        ));
    }
    if keys.is_empty() {
        let dialog = gtk::AlertDialog::builder()
            .message(tr(msg!("Nothing to import")))
            .detail(detail)
            .modal(true)
            .build();
        dialog.show(Some(window));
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
    let escape = gtk::ShortcutController::new();
    escape.add_shortcut(gtk::Shortcut::new(
        gtk::ShortcutTrigger::parse_string("Escape"),
        Some(gtk::CallbackAction::new(|widget, _| {
            if let Some(window) = widget.downcast_ref::<gtk::Window>() {
                window.close();
            }
            glib::Propagation::Stop
        })),
    ));
    window.add_controller(escape);
    (window, content)
}

/// A label that wraps, also within long words, with the CSS classes `classes`.
fn wrapped(text: &str, classes: &[&str]) -> gtk::Label {
    let label = gtk::Label::new(Some(text));
    label.set_xalign(0.0);
    label.set_wrap(true);
    label.set_wrap_mode(gtk::pango::WrapMode::WordChar);
    for class in classes {
        label.add_css_class(class);
    }
    label
}
