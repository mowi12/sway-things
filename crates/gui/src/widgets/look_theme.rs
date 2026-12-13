// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! What goes below the settings of Sway Things' own theme on the Apps Look & Feel page: what
//! keeps the theme from looking as set (styles of the user's own, a light style with dark
//! colors), the buttons that create, import and export a theme, and a note with _Undo_ after one
//! was put in place.

mod creator;

use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;

use gtk::prelude::*;
use gtk::{gio, glib};
use sway_things_core::look::theme::{self, MAX_FILE_SIZE, Palette, UsersStyles};
use sway_things_core::paths::Dirs;
use sway_things_core::registry::look::{STYLE, THEME_LIBADWAITA};
use sway_things_core::registry::{Registry, Setting, Value};
use sway_things_core::view::Source;

use super::SettingRow;
use super::copy_block::CopyBlock;
use super::message::{self, Kind};
use super::toast::Toast;
use crate::i18n::{Msg, msg, tr, trf};
use crate::model::Model;

/// Said once a created theme is on.
const CREATED: Msg = msg!("The apps use your new theme");

/// The stored value of each setting before a theme was put in place, `None` where none was stored.
type Step = Vec<(&'static str, Option<Value>)>;

/// What goes below `row`: the notes and buttons below the last setting of the theme.
pub fn below(model: &Model, row: &SettingRow) -> Vec<gtk::Widget> {
    if row.setting().map(Setting::key) != Some(THEME_LIBADWAITA) {
        return Vec::new();
    }
    let root = gtk::Box::new(gtk::Orientation::Vertical, 8);
    root.add_css_class("st-own-theme");
    let transfer = Transfer::new(model);
    root.append(&transfer.buttons(model));
    root.append(transfer.toast.widget());
    root.append(&notes(model, &root));
    vec![root.upcast()]
}

/// What the notes say.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
struct Shown {
    /// The colors are dark (`true`) or light and the style of the apps isn't.
    other_style: Option<bool>,
    /// The user's own styles, while the theme is on.
    styles: UsersStyles,
}

/// What keeps the theme of `model` from looking as set, in `root`, with the user's own `styles`.
fn shown(model: &Model, styles: &UsersStyles) -> Shown {
    let Some(state) = model.state().filter(theme::is_on) else {
        return Shown::default();
    };
    let dark = Palette::of(&state).is_dark();
    let style = Registry::builtin()
        .get(STYLE)
        .and_then(|setting| model.view(setting, None))
        .map(|view| view.value);
    let prefers_dark = style == Some(Value::Choice("prefer-dark".to_owned()));
    let mut styles = styles.clone();
    if !theme::reaches_libadwaita(&state) {
        styles.gtk4_command = None;
    }
    Shown {
        other_style: (dark != prefers_dark).then_some(dark),
        styles,
    }
}

/// The notes, following `model`, and the user's files each time `root` shows: they may have run
/// the command meanwhile.
fn notes(model: &Model, root: &gtk::Box) -> gtk::Box {
    let notes = gtk::Box::new(gtk::Orientation::Vertical, 8);
    let styles: Rc<RefCell<UsersStyles>> = Rc::default();
    let last: Rc<RefCell<Option<Shown>>> = Rc::default();
    let sync = glib::clone!(
        #[weak]
        notes,
        #[strong]
        styles,
        move |model: &Model| {
            let now = shown(model, &styles.borrow());
            if last.borrow().as_ref() != Some(&now) {
                fill(&notes, model, &now);
                last.replace(Some(now));
            }
        }
    );
    sync(model);
    root.connect_map(glib::clone!(
        #[weak]
        model,
        #[strong]
        sync,
        move |_| {
            let (styles, sync) = (Rc::clone(&styles), sync.clone());
            glib::spawn_future_local(async move {
                let read =
                    gio::spawn_blocking(|| Dirs::from_env().map(|dirs| theme::users_styles(&dirs)));
                if let Ok(Some(read)) = read.await {
                    styles.replace(read);
                    sync(&model);
                }
            });
        }
    ));
    let handler = RefCell::new(Some(model.connect_changed(sync)));
    notes.connect_destroy(glib::clone!(
        #[weak]
        model,
        move |_| {
            if let Some(handler) = handler.take() {
                model.disconnect(handler);
            }
        }
    ));
    notes
}

/// Fills `notes` with a message for each thing in `shown`.
fn fill(notes: &gtk::Box, model: &Model, shown: &Shown) {
    while let Some(child) = notes.first_child() {
        notes.remove(&child);
    }
    if let Some(dark) = shown.other_style {
        let (text, label, style) = if dark {
            (
                msg!("The colors are dark. Apps fit them best with the dark style."),
                msg!("Use Dark Style"),
                "prefer-dark",
            )
        } else {
            (
                msg!("The colors are light. Apps fit them best with the light style."),
                msg!("Use Light Style"),
                "prefer-light",
            )
        };
        let button = gtk::Button::with_label(tr(label));
        button.connect_clicked(glib::clone!(
            #[weak]
            model,
            move |_| model.set(STYLE, None, Value::Choice(style.to_owned()))
        ));
        notes.append(&message::line(Kind::Info, tr(text), &[&button]));
    }
    if let Some(command) = &shown.styles.gtk4_command {
        notes.append(&own_styles(command));
    } else if let Some(path) = &shown.styles.gtk3 {
        notes.append(&message::new(
            Kind::Info,
            trf(
                msg!("Your own styles in {file} win over the theme in GTK 3 apps"),
                &[("file", &super::setting_row::tilde(path))],
            ),
        ));
    }
    notes.set_visible(notes.first_child().is_some());
}

/// One line about the user's own styles, and `command`, which adds the colors to them, once it is
/// asked for.
fn own_styles(command: &str) -> gtk::Box {
    let show = gtk::ToggleButton::with_label(tr(msg!("Show Command")));
    let text = msg!("Your own styles in gtk.css win over the theme");
    let line = message::line(Kind::Info, tr(text), &[show.upcast_ref()]);
    let about = crate::widgets::text::wrapped(tr(msg!(
        "For GTK 4 apps, this command adds the colors of the theme to them"
    )));
    about.add_css_class(crate::style::DIM);
    let more = message::blocks(&[
        about.upcast_ref(),
        CopyBlock::command(command).widget().upcast_ref(),
    ]);
    more.set_margin_top(8);
    let revealer = gtk::Revealer::new();
    revealer.set_child(Some(&more));
    show.bind_property("active", &revealer, "reveal-child")
        .sync_create()
        .build();
    let root = gtk::Box::new(gtk::Orientation::Vertical, 0);
    root.append(&line);
    root.append(&revealer);
    root
}

/// Creating, importing and exporting a theme.
#[derive(Clone)]
struct Transfer {
    /// What the new theme replaced.
    before: Rc<RefCell<Step>>,
    toast: Toast,
}

impl Transfer {
    fn new(model: &Model) -> Self {
        let before: Rc<RefCell<Step>> = Rc::default();
        let toast = Toast::new(glib::clone!(
            #[weak]
            model,
            #[strong]
            before,
            move || {
                for (key, value) in before.take() {
                    match value {
                        Some(value) => model.set(key, None, value),
                        None => model.reset(key, None),
                    }
                }
            }
        ));
        Self { before, toast }
    }

    /// _Create Theme…_, _Import Theme…_ and _Export Theme…_.
    fn buttons(&self, model: &Model) -> gtk::Box {
        let create = gtk::Button::with_label(tr(msg!("Create Theme…")));
        let transfer = self.clone();
        create.connect_clicked(glib::clone!(
            #[weak]
            model,
            move |button| {
                let Some(state) = model.state() else {
                    return;
                };
                let transfer = transfer.clone();
                creator::open(
                    button,
                    &Palette::of(&state),
                    glib::clone!(
                        #[weak]
                        model,
                        move |palette| transfer.apply(&model, &palette, tr(CREATED))
                    ),
                );
            }
        ));
        let import = gtk::Button::with_label(tr(msg!("Import Theme…")));
        let transfer = self.clone();
        import.connect_clicked(glib::clone!(
            #[weak]
            model,
            move |button| transfer.choose_import(button, &model)
        ));
        let export = gtk::Button::with_label(tr(msg!("Export Theme…")));
        export.connect_clicked(glib::clone!(
            #[weak]
            model,
            move |button| choose_export(button, &model)
        ));
        let buttons = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        buttons.append(&create);
        buttons.append(&import);
        buttons.append(&export);
        buttons
    }

    /// Asks for an exported theme, and applies it.
    fn choose_import(&self, from: &gtk::Button, model: &Model) {
        let filter = gtk::FileFilter::new();
        filter.set_name(Some(tr(msg!("Themes of Sway Things"))));
        filter.add_suffix("toml");
        let filters = gio::ListStore::new::<gtk::FileFilter>();
        filters.append(&filter);
        let chooser = gtk::FileDialog::builder()
            .title(tr(msg!("Import a Theme")))
            .modal(true)
            .filters(&filters)
            .accept_label(tr(msg!("Import")))
            .build();
        let window = from.root().and_downcast::<gtk::Window>();
        let (weak, transfer) = (model.downgrade(), self.clone());
        chooser.open(window.as_ref(), gio::Cancellable::NONE, move |result| {
            let Some(path) = result.ok().and_then(|file| file.path()) else {
                return;
            };
            glib::spawn_future_local(async move {
                let read = gio::spawn_blocking(move || read_theme(&path)).await;
                let (Ok(read), Some(model)) = (read, weak.upgrade()) else {
                    return;
                };
                match read {
                    Ok(text) => transfer.import(&model, &text),
                    Err(error) => model.emit_problem(&error),
                }
            });
        });
    }

    /// Applies the exported theme `text`, or says what is wrong with it.
    fn import(&self, model: &Model, text: &str) {
        match Palette::import(text) {
            Ok(palette) => self.apply(model, &palette, tr(msg!("Imported the theme"))),
            Err(error) => model.emit_problem(&trf(
                msg!("The theme wasn’t imported: {error}"),
                &[("error", &error.text().translated())],
            )),
        }
    }

    /// Makes the theme `palette` and turns it on, with the style that fits it: apps draw what the
    /// theme doesn't reach in that style, and light text on a light theme can't be read. Says
    /// `done` and offers _Undo_.
    fn apply(&self, model: &Model, palette: &Palette, done: &str) {
        let style = if palette.is_dark() {
            "prefer-dark"
        } else {
            "prefer-light"
        };
        let mut settings = palette.settings().to_vec();
        settings.push((STYLE, Value::Choice(style.to_owned())));
        let before = settings
            .iter()
            .filter_map(|(key, _)| {
                let view = model.view(Registry::builtin().get(key)?, None)?;
                // A theme another tool set lives only in GSettings: a reset would lose it.
                let keep = matches!(view.source, Source::Stored { .. } | Source::Desktop);
                Some((*key, keep.then_some(view.value)))
            })
            .collect();
        self.before.replace(before);
        for (key, value) in settings {
            model.set(key, None, value);
        }
        self.toast.show(done);
    }
}

/// Asks where to export the theme as it is set, and writes it there.
fn choose_export(from: &gtk::Button, model: &Model) {
    let Some(text) = model.state().map(|state| Palette::of(&state).export()) else {
        return;
    };
    let chooser = gtk::FileDialog::builder()
        .title(tr(msg!("Export the Theme")))
        .modal(true)
        .initial_name("sway-things-theme.toml")
        .accept_label(tr(msg!("Export")))
        .build();
    let window = from.root().and_downcast::<gtk::Window>();
    let weak = model.downgrade();
    chooser.save(window.as_ref(), gio::Cancellable::NONE, move |result| {
        let Some(path) = result.ok().and_then(|file| file.path()) else {
            return;
        };
        glib::spawn_future_local(async move {
            let shown = path.display().to_string();
            let written = gio::spawn_blocking(move || std::fs::write(&path, text)).await;
            if let (Ok(Err(error)), Some(model)) = (written, weak.upgrade()) {
                model.emit_problem(&trf(
                    msg!("The theme couldn’t be exported to {file}: {error}"),
                    &[("file", &shown), ("error", &error)],
                ));
            }
        });
    });
}

/// The text of the file at `path`, or the message why it can't be read. Of a file too large for
/// a theme only the start is read.
fn read_theme(path: &Path) -> Result<String, String> {
    use std::io::Read as _;
    let mut bytes = Vec::new();
    std::fs::File::open(path)
        .and_then(|file| file.take(MAX_FILE_SIZE).read_to_end(&mut bytes))
        .map_err(|error| format!("{}: {error}", path.display()))?;
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}
