// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The item picker: every item the bar can show, by category, with a search. Each row has the
//! item's icon, name, what it does and a sample of what it shows, and badges for what stands in
//! its way: _Not available here_ (no battery, no backlight: the row can't be picked), _Needs …_
//! (a program that isn't installed), _Uses the network_, _In the bar_ (picking it adds another
//! one). Enter or a click adds the item to the lane the picker was opened for.
//!
//! Templates are items with a script of their own, copied on request to Sway Things' waybar
//! directory. One that reaches the network is added only after a dialog says what it sends where
//! and the user chose _Add Anyway_. _Your own command…_ opens the form for a command of the
//! user's.

use std::rc::Rc;

use gtk::prelude::*;
use gtk::{gio, glib};
use sway_things_core::bar::catalog::{self, Category, Module, Need, Works};
use sway_things_core::bar::templates::{self, TEMPLATES, Template};
use sway_things_core::bar::{Modules, WaybarFiles};
use sway_things_core::home::tilde;
use sway_things_core::notifications::Daemon;

use super::lanes::{self, lane_name};
use super::{Ctx, dialog};
use crate::i18n::{Msg, msg, tr, trf};
use crate::widgets::dialog::{confirm, tell, window_of};
use sway_things_ui::ask::{Weight, choose};
use sway_things_ui::badge::{Look, badge};

/// The picker's title.
const TITLE: Msg = msg!("Add an Item to the {lane}");
/// Said once an item is added.
const ADDED: Msg = msg!("Added {item} to the {lane}");
/// A copy of a template's script the user changed stays.
const SCRIPT_KEPT: Msg = msg!("Your copy of the script stays");
/// Where it is, and that the item runs it.
const SCRIPT_KEPT_DETAIL: Msg = msg!(
    "{file} isn't the script as Sway Things ships it, so it stays as it is and the new item runs \
     it. Move it away to get the template's script."
);
/// Why a template couldn't be added.
const TEMPLATE_FAILED: Msg = msg!("The template couldn't be added");
/// What an item shows, as a sample.
const SAMPLE: Msg = msg!("Shows: {sample}");
/// Asked before a template that reaches the network is added.
const NETWORK: Msg = msg!("This item connects to the internet");
/// Who runs it, below what it sends where.
const NETWORK_RUNS: Msg = msg!(
    "Waybar runs it, not Sway Things. Once added, the script is yours to read, change or remove."
);
/// The button that adds it all the same.
const ADD_ANYWAY: Msg = msg!("Add Anyway");

/// What a row of the picker adds.
#[derive(Debug, Clone, Copy)]
enum Pick {
    Module(&'static Module),
    Template(&'static Template),
    Command,
}

/// A category in the picker: its heading, its list, and each row with the text the search looks
/// in.
type Group = (gtk::Label, gtk::ListBox, Vec<(gtk::ListBoxRow, String)>);

/// Opens the picker for lane `key`, over the window of `anchor`.
#[expect(
    clippy::too_many_lines,
    reason = "the parts of one dialog, read best in order"
)]
pub fn open(ctx: &Rc<Ctx>, anchor: &gtk::Widget, key: &'static str) {
    let title = trf(TITLE, &[("lane", &lane_name(key))]);
    let window = dialog::window(anchor, &title, 560, 680);
    let root = gtk::Box::new(gtk::Orientation::Vertical, 0);
    let header = gtk::Box::new(gtk::Orientation::Vertical, 12);
    header.add_css_class("st-bar-picker-header");
    let heading = gtk::Label::new(Some(&title));
    heading.add_css_class("title-2");
    heading.set_xalign(0.0);
    heading.set_accessible_role(gtk::AccessibleRole::Heading);
    header.append(&heading);
    let field = crate::widgets::fields::search(tr(msg!("Search items")));
    let search = field.entry().clone();
    header.append(&field);
    root.append(&header);
    let body = gtk::Box::new(gtk::Orientation::Vertical, 0);
    body.add_css_class("st-bar-picker-body");
    let scrolled = gtk::ScrolledWindow::new();
    scrolled.set_hscrollbar_policy(gtk::PolicyType::Never);
    scrolled.set_vexpand(true);
    scrolled.set_child(Some(&body));
    root.append(&scrolled);
    window.set_child(Some(&root));
    let modules = ctx
        .model()
        .bar()
        .modules()
        .and_then(Result::ok)
        .unwrap_or_default();
    let mut groups: Vec<Group> = Vec::new();
    for category in Category::ALL {
        let picks = picks(category, ctx.daemon());
        if picks.is_empty() {
            continue;
        }
        let label = crate::widgets::list::heading(tr(category.title()), groups.is_empty());
        body.append(&label);
        let list = crate::widgets::list::section_list(tr(category.title()));
        list.set_activate_on_single_click(true);
        let mut rows = Vec::new();
        for pick in picks {
            let (row, haystack) = pick_row(ctx, &modules, pick);
            list.append(&row);
            rows.push((row, haystack));
        }
        let weak = Rc::downgrade(ctx);
        let picked_window = window.downgrade();
        let anchor = anchor.clone();
        let row_picks = picks_by_row(&rows, category, ctx.daemon());
        list.connect_row_activated(move |_, row| {
            let (Some(ctx), Some(window)) = (weak.upgrade(), picked_window.upgrade()) else {
                return;
            };
            if let Some((_, pick)) = row_picks.iter().find(|(shown, _)| shown == row) {
                window.set_visible(false);
                add(&ctx, &anchor, key, *pick);
                // Closed once the list is done with the click: closing destroys the list.
                glib::idle_add_local_once(move || window.close());
            }
        });
        body.append(&list);
        groups.push((label, list, rows));
    }
    let nothing = gtk::Label::new(Some(tr(msg!("No item matches the search"))));
    nothing.add_css_class(crate::style::DIM);
    nothing.set_margin_top(24);
    nothing.set_visible(false);
    body.append(&nothing);
    let groups = Rc::new(groups);
    let filter_groups = groups.clone();
    search.connect_search_changed(move |search| {
        let words: Vec<String> = search
            .text()
            .to_lowercase()
            .split_whitespace()
            .map(str::to_owned)
            .collect();
        let mut any = false;
        for (label, list, rows) in filter_groups.iter() {
            let mut shown = false;
            for (row, haystack) in rows {
                let matches = words.iter().all(|word| haystack.contains(word.as_str()));
                row.set_visible(matches);
                shown |= matches;
            }
            label.set_visible(shown);
            list.set_visible(shown);
            any |= shown;
        }
        nothing.set_visible(!any);
    });
    search.connect_activate(move |_| {
        // Enter in the search picks the first item that matches.
        let first = groups.iter().find_map(|(_, _, rows)| {
            rows.iter()
                .find(|(row, _)| row.is_visible() && row.is_sensitive())
                .map(|(row, _)| row.clone())
        });
        if let Some(row) = first {
            row.emit_by_name::<()>("activate", &[]);
        }
    });
    GtkWindowExt::set_focus(&window, Some(&search));
    window.present();
}

/// The rows of `rows` with what they add, in the order of `category`'s picks.
fn picks_by_row(
    rows: &[(gtk::ListBoxRow, String)],
    category: Category,
    daemon: Option<Daemon>,
) -> Vec<(gtk::ListBoxRow, Pick)> {
    rows.iter()
        .map(|(row, _)| row.clone())
        .zip(picks(category, daemon))
        .collect()
}

/// What the picker offers in `category`: the catalog's items, the templates as they are for the
/// notification daemon `daemon`, and in _Custom_ the user's own command first.
fn picks(category: Category, daemon: Option<Daemon>) -> Vec<Pick> {
    let mut picks = Vec::new();
    if category == Category::Custom {
        picks.push(Pick::Command);
    }
    picks.extend(
        catalog::MODULES
            .iter()
            .filter(|module| !matches!(module.name, "custom" | "group"))
            .filter(|module| catalog::category(module.name) == category)
            .map(Pick::Module),
    );
    picks.extend(
        TEMPLATES
            .iter()
            .filter(|template| template.category() == category)
            .map(|template| Pick::Template(template.for_daemon(daemon))),
    );
    picks
}

/// The row of `pick` and the lowercase text the search looks in.
#[expect(
    clippy::too_many_lines,
    reason = "the parts of one row, read best in order"
)]
fn pick_row(ctx: &Ctx, modules: &Modules, pick: Pick) -> (gtk::ListBoxRow, String) {
    let (name, title, description, icon) = match pick {
        Pick::Module(module) => (
            module.name.to_owned(),
            tr(module.title),
            tr(module.description),
            catalog::icon(module.name),
        ),
        Pick::Template(template) => (
            template.module_name(),
            tr(template.title),
            tr(template.description),
            template.icon(),
        ),
        Pick::Command => (
            "custom/".to_owned(),
            tr(msg!("Your own command…")),
            tr(msg!(
                "Shows what a program or script of yours prints, every few seconds or as it goes"
            )),
            "utilities-terminal-symbolic",
        ),
    };
    let mut badges: Vec<(String, bool)> = Vec::new();
    let mut available = true;
    let present = ctx.present();
    if let Pick::Module(module) = pick
        && let Works::No(need) = present.works(module.need)
    {
        match need {
            Need::Battery | Need::Backlight | Need::Bluetooth | Need::Thermal => {
                available = false;
                badges.push((
                    trf(
                        msg!("Not available here: {reason}"),
                        &[("reason", &tr(need.missing()))],
                    ),
                    true,
                ));
            }
            Need::Program(program) => badges.push((
                trf(msg!("Needs {programs}"), &[("programs", &program)]),
                true,
            )),
            _ => badges.push((tr(need.missing()).to_owned(), true)),
        }
    }
    if let Pick::Template(template) = pick {
        let missing = present.missing(template.needs);
        if !missing.is_empty() {
            badges.push((
                trf(
                    msg!("Needs {programs}"),
                    &[("programs", &missing.join(", "))],
                ),
                true,
            ));
        }
        if template.uses_network() {
            badges.push((tr(msg!("Uses the network")).to_owned(), false));
        }
    }
    if !matches!(pick, Pick::Command) && lanes::taken(ctx, &name) {
        badges.push((
            tr(msg!("Already in the bar, so this adds another")).to_owned(),
            false,
        ));
    }
    let sample = match pick {
        Pick::Module(module) => catalog::sample(
            module.name,
            modules.definition(module.name).as_ref(),
            &super::preview::now(),
        ),
        Pick::Template(template) => template.shows(&super::preview::now()),
        Pick::Command => None,
    };
    // Without the symbols of an icon font, which a label shows as boxes.
    let sample = sample
        .map(|sample| super::preview::spoken(&sample))
        .filter(|sample| !sample.is_empty());
    let content = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    content.add_css_class("st-bar-pick");
    let image = gtk::Image::from_icon_name(icon);
    image.set_pixel_size(24);
    image.set_valign(gtk::Align::Start);
    image.set_accessible_role(gtk::AccessibleRole::Presentation);
    content.append(&image);
    let texts = gtk::Box::new(gtk::Orientation::Vertical, 2);
    texts.set_hexpand(true);
    let title_label = gtk::Label::new(Some(title));
    title_label.set_xalign(0.0);
    title_label.add_css_class("heading");
    texts.append(&title_label);
    let description_label = gtk::Label::new(Some(description));
    crate::widgets::text::wrap(&description_label);
    description_label.add_css_class(crate::style::DIM);
    texts.append(&description_label);
    if let Some(sample) = &sample {
        let label = gtk::Label::new(Some(&trf(SAMPLE, &[("sample", sample)])));
        label.set_xalign(0.0);
        label.add_css_class("st-row-detail");
        texts.append(&label);
    }
    if !badges.is_empty() {
        let line = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        line.set_halign(gtk::Align::Start);
        line.set_margin_top(4);
        for (text, attention) in &badges {
            let look = if *attention {
                Look::Attention
            } else {
                Look::Outline
            };
            line.append(&badge(text, None, look));
        }
        texts.append(&line);
    }
    content.append(&texts);
    let row = gtk::ListBoxRow::new();
    row.set_child(Some(&content));
    row.set_sensitive(available);
    let mut words = vec![title.to_owned(), description.to_owned()];
    words.extend(badges.iter().map(|(text, _)| text.clone()));
    row.update_property(&[
        gtk::accessible::Property::Label(title),
        gtk::accessible::Property::Description(&words[1..].join(". ")),
    ]);
    words.push(name);
    words.push(
        tr(match pick {
            Pick::Module(module) => catalog::category(module.name).title(),
            Pick::Template(template) => template.category().title(),
            Pick::Command => Category::Custom.title(),
        })
        .to_owned(),
    );
    (row, words.join(" ").to_lowercase())
}

/// Adds what `pick` stands for to lane `key`.
fn add(ctx: &Rc<Ctx>, anchor: &gtk::Widget, key: &'static str, pick: Pick) {
    let (name, title) = match pick {
        Pick::Command => {
            dialog::new_command(ctx, anchor, key);
            return;
        }
        Pick::Module(module) => {
            let name = lanes::free_name(ctx, module.name);
            // Another instance starts from the definition of the item it copies.
            if name != module.name
                && let Some(Ok(mut modules)) = ctx.model().bar().modules()
                && let Some(definition) = modules.definition(module.name)
            {
                modules.set(&name, definition);
                ctx.model().bar().set_modules(modules);
            }
            (name, tr(module.title).to_owned())
        }
        Pick::Template(template) => {
            match template.network {
                Some(network) => confirm_network(ctx, anchor, key, template, network),
                None => add_template(ctx, anchor, key, template),
            }
            return;
        }
    };
    lanes::add_item(ctx, key, &name);
    let text = trf(ADDED, &[("item", &title), ("lane", &lane_name(key))]);
    ctx.announce(&text);
}

/// Says what `template` sends where over the network (`network`) and adds it to lane `key`
/// only if the user chooses _Add Anyway_; _Cancel_ is the default.
fn confirm_network(
    ctx: &Rc<Ctx>,
    anchor: &gtk::Widget,
    key: &'static str,
    template: &'static Template,
    network: Msg,
) {
    let detail = format!("{}\n\n{}", tr(network), tr(NETWORK_RUNS));
    let weak = Rc::downgrade(ctx);
    let shown = anchor.downgrade();
    confirm(
        window_of(anchor).as_ref(),
        (tr(NETWORK), &detail),
        tr(ADD_ANYWAY),
        Weight::Careful,
        move || {
            if let (Some(ctx), Some(anchor)) = (weak.upgrade(), shown.upgrade()) {
                add_template(&ctx, &anchor, key, template);
            }
        },
    );
}

/// Copies `template`'s script and adds its item to lane `key`; the agents' pill first asks for
/// the main agent.
fn add_template(
    ctx: &Rc<Ctx>,
    anchor: &gtk::Widget,
    key: &'static str,
    template: &'static Template,
) {
    if template.chooses_main() {
        choose_main(ctx, anchor, key, template);
        return;
    }
    let (ctx, anchor) = (Rc::clone(ctx), anchor.clone());
    glib::spawn_future_local(async move {
        let Some(files) = install(&ctx, &anchor, template).await else {
            return;
        };
        let name = lanes::free_name(&ctx, &template.module_name());
        if let Some(Ok(mut modules)) = ctx.model().bar().modules() {
            modules.set(&name, template.definition(&files));
            ctx.model().bar().set_modules(modules);
        }
        added(&ctx, key, template, &name);
    });
}

/// Puts the item `name` of `template` in lane `key`, unless it is in the bar, and says so.
fn added(ctx: &Rc<Ctx>, key: &'static str, template: &Template, name: &str) {
    if !lanes::taken(ctx, name) {
        lanes::add_item(ctx, key, name);
    }
    let text = trf(
        ADDED,
        &[("item", &tr(template.title)), ("lane", &lane_name(key))],
    );
    ctx.announce(&text);
}

/// Asks which agent `template` (the pill of the agents) shows first, then adds it with
/// all its modules to lane `key`. A pill that is in the bar already gets the new main agent.
fn choose_main(
    ctx: &Rc<Ctx>,
    anchor: &gtk::Widget,
    key: &'static str,
    template: &'static Template,
) {
    let agents = templates::AGENTS;
    let names: Vec<String> = agents
        .iter()
        .map(|agent| templates::agent_name(agent).unwrap_or(agent).to_owned())
        .collect();
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    let weak = Rc::downgrade(ctx);
    let shown = anchor.downgrade();
    choose(
        window_of(anchor).as_ref(),
        (
            tr(msg!("Which agent do you use most?")),
            tr(msg!(
                "It always shows in the pill, with its more critical limit. The other joins it only at \
                 80 % or at its limit, and hovering the pill shows each in detail. Only agents you are \
                 logged in to show."
            )),
        ),
        &names,
        0,
        tr(msg!("Cancel")),
        move |answer| {
            let (Some(ctx), Some(anchor)) = (weak.upgrade(), shown.upgrade()) else {
                return;
            };
            let Some(main) = answer.and_then(|at| agents.get(at).copied()) else {
                return;
            };
            glib::spawn_future_local(async move {
                let Some(files) = install(&ctx, &anchor, template).await else {
                    return;
                };
                let Some(Ok(mut modules)) = ctx.model().bar().modules() else {
                    return;
                };
                for (part, definition) in template.definitions(&files, main) {
                    modules.set(&part, definition);
                }
                ctx.model().bar().set_modules(modules);
                added(&ctx, key, template, &template.module_name());
            });
        },
    );
}

/// Copies `template`'s script off the main loop, if it has one; the files of waybar, or `None` if
/// the script couldn't be copied (said in a dialog).
pub(super) async fn install(
    ctx: &Ctx,
    anchor: &gtk::Widget,
    template: &'static Template,
) -> Option<WaybarFiles> {
    let (files, status) = (ctx.model().bar().waybar_files()?, ctx.model().status()?);
    let installed = match status.write_access() {
        Err(read_only) => Err(read_only.text()),
        Ok(access) => {
            let files = files.clone();
            let copied = gio::spawn_blocking(move || template.install(&files, &access)).await;
            copied.ok()?.map_err(|error| error.text())
        }
    };
    let window = anchor.root().and_downcast::<gtk::Window>();
    match installed {
        Err(error) => {
            tell(window.as_ref(), tr(TEMPLATE_FAILED), &error.translated());
            return None;
        }
        Ok(templates::Installed::Kept(path)) => {
            tell(
                window.as_ref(),
                tr(SCRIPT_KEPT),
                &trf(SCRIPT_KEPT_DETAIL, &[("file", &tilde(&path))]),
            );
        }
        Ok(_) => {}
    }
    Some(files)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_catalog_item_and_template_is_offered_once() {
        let mut count = 0;
        for category in Category::ALL {
            count += picks(category, None).len();
        }
        let modules = catalog::MODULES
            .iter()
            .filter(|module| !matches!(module.name, "custom" | "group"))
            .count();
        assert_eq!(count, modules + TEMPLATES.len() + 1);
    }
}
