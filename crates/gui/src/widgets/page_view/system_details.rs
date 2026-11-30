// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The System Details dialog that About's _System Details…_ opens: every line of the system
//! details by group (software, services, hardware, tools), read each time it opens, with
//! _Copy System Details_ in its header bar. A missing tool shows the command that installs it on
//! this distribution, with a button that copies it; Sway Things never runs it.

use std::cell::RefCell;
use std::rc::Rc;

use gtk::glib;
use gtk::prelude::*;
use sway_things_core::ipc::Compositor;
use sway_things_core::system::{Details, Group, Line};

use super::about::{copy_button, info_row, read_details, shown};
use crate::i18n::{msg, tr};
use crate::style;
use crate::widgets::Services;
use crate::widgets::list::list_row;

/// Opens the dialog over the window of `from`, for the running or installed `compositor`.
pub(super) fn show(
    from: &impl IsA<gtk::Widget>,
    compositor: Option<Compositor>,
    services: &Services,
) {
    let title = tr(msg!("System Details"));
    let window = gtk::Window::builder()
        .modal(true)
        .resizable(true)
        .destroy_with_parent(true)
        .default_width(560)
        .default_height(640)
        .title(title)
        .build();
    window.set_transient_for(from.root().and_downcast::<gtk::Window>().as_ref());
    window.add_css_class("st-dialog");
    window.add_css_class("st-system-details");

    let details = Rc::new(RefCell::new(None::<Details>));
    let copy = copy_button(&details);
    copy.set_halign(gtk::Align::Fill);
    let header = gtk::HeaderBar::new();
    header.pack_end(&copy);
    window.set_titlebar(Some(&header));

    let content = gtk::Box::new(gtk::Orientation::Vertical, 6);
    content.set_margin_top(18);
    content.set_margin_bottom(18);
    content.set_margin_start(20);
    content.set_margin_end(20);
    let spinner = gtk::Spinner::new();
    spinner.set_halign(gtk::Align::Center);
    spinner.set_margin_top(24);
    spinner.start();
    content.append(&spinner);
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
    window.present();

    let endpoints = services.endpoints();
    glib::spawn_future_local(glib::clone!(
        #[weak]
        content,
        #[weak]
        spinner,
        #[weak]
        copy,
        async move {
            let read = read_details(compositor, endpoints).await;
            content.remove(&spinner);
            for group in read.groups() {
                append_group(&content, &group, read.manager.is_some());
            }
            details.replace(Some(read));
            copy.set_sensitive(true);
        }
    ));
}

/// Adds `group` to `content`: its heading, then its lines in a framed list. `manager_known`:
/// whether the distribution's package manager is known, so a tool without an install command
/// isn't packaged for it.
fn append_group(content: &gtk::Box, group: &Group, manager_known: bool) {
    let heading = gtk::Label::new(Some(&tr(group.title).to_uppercase()));
    heading.set_xalign(0.0);
    heading.set_margin_top(12);
    heading.add_css_class("st-section-heading");
    heading.add_css_class(style::DIM);
    heading.set_accessible_role(gtk::AccessibleRole::Heading);
    content.append(&heading);
    let list = gtk::ListBox::new();
    list.set_selection_mode(gtk::SelectionMode::None);
    list.add_css_class("st-section");
    list.update_property(&[gtk::accessible::Property::Label(tr(group.title))]);
    for line in &group.lines {
        let row = match line.purpose {
            Some(_) => tool_row(line, manager_known),
            None => info_row(&line.label.translated(), &shown(&line.value)).0,
        };
        list.append(&list_row(&row));
    }
    content.append(&list);
}

/// The row of a tool: its name and what it is for, whether it is installed, and for a missing
/// one the command that installs it, with a button that copies it.
fn tool_row(line: &Line, manager_known: bool) -> gtk::Box {
    let (top, _) = info_row(&line.label.translated(), &shown(&line.value));
    let row = gtk::Box::new(gtk::Orientation::Vertical, 4);
    row.append(&top);
    if let Some(purpose) = line.purpose {
        let label = gtk::Label::new(Some(tr(purpose)));
        label.set_xalign(0.0);
        label.set_wrap(true);
        label.add_css_class(style::DIM);
        row.append(&label);
    }
    if let Some(command) = &line.install {
        let text = gtk::Label::new(Some(command));
        text.set_xalign(0.0);
        text.set_hexpand(true);
        text.set_selectable(true);
        text.set_wrap(true);
        text.set_wrap_mode(gtk::pango::WrapMode::WordChar);
        text.add_css_class("monospace");
        let copy = gtk::Button::from_icon_name("edit-copy-symbolic");
        copy.add_css_class("flat");
        copy.set_valign(gtk::Align::Center);
        copy.set_tooltip_text(Some(tr(msg!("Copy Command"))));
        copy.update_property(&[gtk::accessible::Property::Label(tr(msg!("Copy Command")))]);
        let command = command.clone();
        copy.connect_clicked(move |button| button.clipboard().set_text(&command));
        let install = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        install.append(&text);
        install.append(&copy);
        row.append(&install);
    } else if manager_known && line.value == sway_things_core::system::Value::NotInstalled {
        let label = gtk::Label::new(Some(tr(msg!("Not packaged for this distribution"))));
        label.set_xalign(0.0);
        label.set_wrap(true);
        label.add_css_class(style::DIM);
        row.append(&label);
    }
    row
}
