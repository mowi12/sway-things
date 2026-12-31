// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! _Add App…_: a button whose popover lists the apps with open windows, each by its name and the
//! `app_id` or `class` per-app rules name it by, and a field for an identifier typed by hand.
//! Picking one hands its identifier on. The list is read from sway each time the popover opens;
//! without a session only the field is there.

use std::cell::RefCell;
use std::rc::Rc;

use gtk::glib;
use gtk::prelude::*;
use sway_things_core::apps::windows::{OpenApp, read_open_apps};
use sway_things_core::registry::Setting;
use sway_things_core::state::State;

use crate::i18n::{msg, msg_plural, ntrf, tr, trf};
use crate::model::Model;
use crate::style;

/// The button with its popover.
#[derive(Debug, Clone)]
pub struct AppPicker {
    button: gtk::MenuButton,
    list: gtk::ListBox,
    entry: gtk::Entry,
    hint: gtk::Label,
    /// The apps that have a value of the setting, as of the last look.
    added: Rc<RefCell<Vec<String>>>,
}

impl AppPicker {
    /// A picker for an app of the per-app `setting` that hands the identifier of the app picked
    /// to `on_pick`. An app that has a value already can't be picked, and an identifier typed for it
    /// is refused, as is one the setting can't hold.
    pub fn new(model: &Model, setting: &'static Setting, on_pick: impl Fn(&str) + 'static) -> Self {
        let on_pick: Rc<dyn Fn(&str)> = Rc::new(on_pick);
        let list = gtk::ListBox::new();
        list.set_selection_mode(gtk::SelectionMode::None);
        list.set_activate_on_single_click(true);
        list.update_property(&[gtk::accessible::Property::Label(tr(msg!(
            "Apps with open windows"
        )))]);
        let hint = gtk::Label::new(None);
        crate::widgets::text::wrap(&hint);
        hint.set_max_width_chars(40);
        hint.add_css_class(style::DIM);
        let entry = gtk::Entry::new();
        entry.set_placeholder_text(Some(tr(msg!("app_id or class, for example foot"))));
        entry.set_hexpand(true);
        entry.update_property(&[gtk::accessible::Property::Label(tr(msg!(
            "app_id or class of the app"
        )))]);
        let add = gtk::Button::with_label(tr(msg!("Add")));
        let field = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        field.append(&crate::widgets::fields::framed(&entry));
        field.append(&add);
        let scroller = gtk::ScrolledWindow::new();
        scroller.set_policy(gtk::PolicyType::Never, gtk::PolicyType::Automatic);
        scroller.set_max_content_height(320);
        scroller.set_propagate_natural_height(true);
        scroller.set_child(Some(&list));
        let content = gtk::Box::new(gtk::Orientation::Vertical, 8);
        content.append(&scroller);
        content.append(&hint);
        content.append(&field);
        let popover = gtk::Popover::new();
        popover.set_child(Some(&content));
        let button = gtk::MenuButton::new();
        button.set_label(tr(msg!("Add App…")));
        button.set_halign(gtk::Align::Start);
        button.set_always_show_arrow(false);
        button.set_popover(Some(&popover));
        let picker = Self {
            button,
            list,
            entry,
            hint,
            added: Rc::default(),
        };

        let choose = {
            let picker = picker.clone();
            let on_pick = Rc::clone(&on_pick);
            Rc::new(move |id: &str| {
                if let Some(popover) = picker.button.popover() {
                    popover.popdown();
                }
                picker.entry.set_text("");
                on_pick(id);
            })
        };
        let typed = {
            let picker = picker.clone();
            let choose = Rc::clone(&choose);
            let model = model.downgrade();
            Rc::new(move || {
                let id = picker.entry.text().trim().to_owned();
                if id.is_empty() {
                    return;
                }
                if let Some(model) = model.upgrade() {
                    picker.note_added(&model, setting);
                }
                if let Some(why) = picker.refusal(setting, &id) {
                    picker.hint.set_text(&why);
                    picker.hint.set_visible(true);
                    return;
                }
                choose(&id);
            })
        };
        add.connect_clicked(glib::clone!(
            #[strong]
            typed,
            move |_| typed()
        ));
        picker.entry.connect_activate(move |_| typed());
        picker.list.connect_row_activated(glib::clone!(
            #[strong]
            choose,
            move |_, row| choose(&row.widget_name())
        ));
        popover.connect_show(glib::clone!(
            #[weak]
            model,
            #[strong]
            picker,
            move |_| {
                picker.note_added(&model, setting);
                picker.refresh(&model);
            }
        ));
        picker
    }

    /// The button to show.
    pub fn widget(&self) -> &gtk::MenuButton {
        &self.button
    }

    /// The field for an identifier typed by hand.
    pub fn entry(&self) -> &gtk::Entry {
        &self.entry
    }

    /// The rows of the apps with open windows, each named after the app's identifier.
    pub fn rows(&self) -> Vec<gtk::ListBoxRow> {
        let mut rows = Vec::new();
        let mut child = self.list.first_child();
        while let Some(widget) = child {
            if let Ok(row) = widget.clone().downcast::<gtk::ListBoxRow>() {
                rows.push(row);
            }
            child = widget.next_sibling();
        }
        rows
    }

    /// Reads which apps have a value of `setting`.
    fn note_added(&self, model: &Model, setting: &Setting) {
        let state = model.state();
        let entries = state.iter().flat_map(State::entries);
        let added = entries
            .filter(|entry| entry.setting.key() == setting.key())
            .filter_map(|entry| entry.device.map(ToOwned::to_owned));
        self.added.replace(added.collect());
    }

    /// Why the typed `id` can't be added, if it can't.
    fn refusal(&self, setting: &Setting, id: &str) -> Option<String> {
        if setting.check_device(id).is_err() {
            return Some(trf(
                msg!("{app} can't be the app_id or class of an app"),
                &[("app", &format!("{id:?}"))],
            ));
        }
        self.is_added(id)
            .then(|| trf(msg!("{app} is in the list already"), &[("app", &id)]))
    }

    /// Whether the app `id` has a value of the setting already.
    fn is_added(&self, id: &str) -> bool {
        self.added.borrow().iter().any(|added| added == id)
    }

    /// Reads the apps with open windows from sway and lists them.
    pub fn refresh(&self, model: &Model) {
        self.show(&[], None);
        let Some(socket) = model.socket() else {
            self.show(
                &[],
                Some(tr(msg!(
                    "Without a sway session, type the app's app_id or class"
                ))),
            );
            return;
        };
        let picker = self.clone();
        glib::spawn_future_local(async move {
            match read_open_apps(socket).await {
                Ok(apps) if apps.is_empty() => {
                    picker.show(&[], Some(tr(msg!("No app has a window open"))));
                }
                Ok(apps) => picker.show(&apps, None),
                Err(error) => picker.show(
                    &[],
                    Some(&trf(
                        msg!("The open windows can't be read: {error}"),
                        &[("error", &error.text().translated())],
                    )),
                ),
            }
        });
    }

    /// Lists `apps`, with `hint` below them if there is one.
    pub fn show(&self, apps: &[OpenApp], hint: Option<&str>) {
        while let Some(child) = self.list.first_child() {
            self.list.remove(&child);
        }
        for app in apps {
            self.list.append(&app_row(app, self.is_added(&app.id)));
        }
        self.list.set_visible(!apps.is_empty());
        self.hint.set_text(hint.unwrap_or_default());
        self.hint.set_visible(hint.is_some());
    }
}

/// The row of an app with open windows: its icon, its name and its identifier. One that is `added`
/// is greyed out.
fn app_row(app: &OpenApp, added: bool) -> gtk::ListBoxRow {
    let (name, icon) = label(&app.id);
    let image = match icon {
        Some(icon) if icon.starts_with('/') => {
            let image = gtk::Image::new();
            crate::widgets::icon_file::show(
                &image,
                std::path::Path::new(&icon),
                "application-x-executable-symbolic",
            );
            image
        }
        Some(icon) => gtk::Image::from_icon_name(icon),
        None => gtk::Image::from_icon_name("application-x-executable-symbolic"),
    };
    image.set_pixel_size(24);
    image.set_accessible_role(gtk::AccessibleRole::Presentation);
    let title = gtk::Label::new(Some(&name));
    title.set_xalign(0.0);
    let windows = ntrf(
        msg_plural!("{app} · {count} window", "{app} · {count} windows"),
        app.windows,
        &[("app", &app.id), ("count", &app.windows)],
    );
    let subtitle = gtk::Label::new(Some(&windows));
    subtitle.set_xalign(0.0);
    subtitle.add_css_class(style::DIM);
    let text = gtk::Box::new(gtk::Orientation::Vertical, 2);
    text.append(&title);
    text.append(&subtitle);
    text.set_hexpand(true);
    let content = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    content.set_margin_top(6);
    content.set_margin_bottom(6);
    content.set_margin_start(6);
    content.set_margin_end(6);
    content.append(&image);
    content.append(&text);
    if added {
        let added = gtk::Label::new(Some(tr(msg!("Added already"))));
        added.add_css_class(style::DIM);
        content.append(&added);
    }
    let row = gtk::ListBoxRow::new();
    row.set_sensitive(!added);
    row.set_widget_name(&app.id);
    row.set_child(Some(&content));
    row.update_property(&[gtk::accessible::Property::Label(&format!(
        "{name}, {windows}"
    ))]);
    row
}

/// The name and icon of the app whose windows have the identifier `id`: those of its desktop
/// entry, else the identifier and no icon.
pub fn label(id: &str) -> (String, Option<&'static str>) {
    match crate::apps::for_windows(id) {
        Some(app) => (app.name.clone(), app.icon.as_deref()),
        None => (id.to_owned(), None),
    }
}
