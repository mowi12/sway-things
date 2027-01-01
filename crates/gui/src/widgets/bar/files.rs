// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The files Sway Things writes for the bar, at the end of the page: _Show Files…_ opens them
//! read-only, a tab each (Waybar's `config.jsonc`, `style.css` and `theme.css`), with the path,
//! _Copy Path_ and the text as Sway Things writes it for the settings now. With swaybar the
//! bar's lines are in `75-bar.conf`, which the _Generated Config_ window shows.

use std::rc::Rc;

use gtk::prelude::*;
use sway_things_core::home::tilde;
use sway_things_core::registry::{ConfigFile, Value, bar as keys};

use super::{Ctx, follow};
use crate::i18n::{msg, tr};
use crate::widgets::copy_block::copy_names;
use sway_things_ui::Code;
use sway_things_ui::code::Language;

/// The row with _Show Files…_.
pub fn row(ctx: &Rc<Ctx>) -> gtk::Widget {
    let title = gtk::Label::new(Some(tr(msg!("Files Sway Things writes"))));
    title.set_xalign(0.0);
    let subtitle = gtk::Label::new(None);
    crate::widgets::text::wrap(&subtitle);
    subtitle.add_css_class(crate::style::DIM);
    subtitle.add_css_class("st-row-detail");
    let texts = gtk::Box::new(gtk::Orientation::Vertical, 2);
    texts.set_hexpand(true);
    texts.append(&title);
    texts.append(&subtitle);
    let show = gtk::Button::with_label(tr(msg!("Show Files…")));
    show.set_valign(gtk::Align::Center);
    let weak = Rc::downgrade(ctx);
    show.connect_clicked(move |button| {
        let Some(ctx) = weak.upgrade() else { return };
        if matches!(ctx.value(keys::BACKEND), Some(Value::Choice(id)) if id == "swaybar") {
            crate::widgets::show_generated(button, Some(ConfigFile::Bar));
        } else {
            open(&ctx, button.upcast_ref());
        }
    });
    let line = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    line.add_css_class("st-bar-files");
    line.append(&texts);
    line.append(&show);
    let weak = Rc::downgrade(ctx);
    follow(ctx.model(), &line, move || {
        let Some(ctx) = weak.upgrade() else { return };
        let swaybar =
            matches!(ctx.value(keys::BACKEND), Some(Value::Choice(id)) if id == "swaybar");
        subtitle.set_text(&if swaybar {
            tr(msg!("swaybar's lines, in 75-bar.conf")).to_owned()
        } else {
            ctx.model()
                .bar()
                .waybar_files()
                .map(|files| tilde(&files.dir))
                .unwrap_or_default()
        });
    });
    line.upcast()
}

/// Opens Waybar's files, read-only, over the window of `anchor`.
fn open(ctx: &Ctx, anchor: &gtk::Widget) {
    let window = super::dialog::window(anchor, tr(msg!("Waybar's Files")), 760, 620);
    let mut pages: Vec<(String, gtk::Box)> = Vec::new();
    for (path, text) in ctx.model().bar().texts() {
        let name = path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default();
        let page = gtk::Box::new(gtk::Orientation::Vertical, 8);
        page.add_css_class("st-bar-file");
        let language = match path.extension().and_then(|kind| kind.to_str()) {
            Some("css") => Language::Css,
            _ => Language::Json,
        };
        let code = Code::new(
            &name,
            &text,
            language,
            copy_names(tr(msg!("Copy contents"))),
        );
        code.set_title(&tilde(&path));
        code.set_fills();
        page.append(&code);
        let copy = gtk::Button::with_label(tr(msg!("Copy Path")));
        copy.set_halign(gtk::Align::End);
        let copied = path.display().to_string();
        copy.connect_clicked(move |button| button.clipboard().set_text(&copied));
        page.append(&copy);
        pages.push((name, page));
    }
    let note = gtk::Label::new(Some(tr(msg!(
        "What Sway Things writes for the settings now. Change the bar on this page, because hand \
         edits of these files are overwritten. Your own Waybar config is never written."
    ))));
    crate::widgets::text::wrap(&note);
    note.add_css_class(crate::style::DIM);
    let content = gtk::Box::new(gtk::Orientation::Vertical, 10);
    content.add_css_class("st-bar-dialog-content");
    content.append(&note);
    let pages: Vec<(&str, &gtk::Widget)> = pages
        .iter()
        .map(|(name, page)| (name.as_str(), page.upcast_ref()))
        .collect();
    let (tabs, pages) = sway_things_ui::tabs_and_pages(&pages);
    // The file takes the height of the window.
    pages.set_vexpand(true);
    content.append(&tabs);
    content.append(&pages);
    window.set_child(Some(&content));
    window.present();
}
