// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The System Details dialog that About's _System Details…_ opens: every line of the system
//! details by group (software, services, hardware, tools), read each time it opens, with
//! _Copy System Details_ below them.

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

use gtk::glib;
use gtk::prelude::*;
use sway_things_core::ipc::Compositor;
use sway_things_core::system::{Details, Group};

use super::about::{copy_button, info_row, read_details, shown};
use crate::i18n::{msg, tr};
use crate::widgets::Services;
use crate::widgets::list::list_row;
use sway_things_ui::Busy;

/// Opens the dialog over the window of `from`, for the running or installed `compositor` and the
/// sway that listens on `sway`.
pub(super) fn show(
    from: &impl IsA<gtk::Widget>,
    compositor: Option<Compositor>,
    sway: Option<PathBuf>,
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
    copy.set_halign(gtk::Align::End);
    window.set_titlebar(Some(&gtk::HeaderBar::new()));

    let content = gtk::Box::new(gtk::Orientation::Vertical, 6);
    content.set_margin_top(6);
    content.set_margin_bottom(18);
    content.set_margin_start(20);
    content.set_margin_end(20);
    let busy = Busy::default();
    busy.set_halign(gtk::Align::Center);
    busy.set_margin_top(24);
    content.append(&busy);
    let scroller = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .child(&content)
        .vexpand(true)
        .build();
    // The lines go past below the title and above the button, so an edge parts them.
    let foot = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    foot.add_css_class("st-window-foot");
    copy.set_hexpand(true);
    foot.append(&copy);
    let whole = gtk::Box::new(gtk::Orientation::Vertical, 0);
    whole.append(&scroller);
    whole.append(&foot);
    window.set_child(Some(&whole));

    crate::widgets::dialog::on_escape(&window, GtkWindowExt::close);
    window.present();

    let endpoints = services.endpoints();
    glib::spawn_future_local(glib::clone!(
        #[weak]
        content,
        #[weak]
        busy,
        #[weak]
        copy,
        async move {
            let read = read_details(compositor, sway, endpoints).await;
            content.remove(&busy);
            for group in read.groups() {
                append_group(&content, &group);
            }
            details.replace(Some(read));
            copy.set_sensitive(true);
        }
    ));
}

/// Adds `group` to `content`: its heading, then its lines in a framed list.
fn append_group(content: &gtk::Box, group: &Group) {
    let heading = crate::widgets::list::heading_label(tr(group.title));
    heading.set_margin_top(12);
    content.append(&heading);
    let list = gtk::ListBox::new();
    list.set_selection_mode(gtk::SelectionMode::None);
    list.add_css_class("st-section");
    list.update_property(&[gtk::accessible::Property::Label(tr(group.title))]);
    for line in &group.lines {
        let (row, _) = info_row(&line.label.translated(), &shown(&line.value));
        list.append(&list_row(&row));
    }
    content.append(&list);
}
