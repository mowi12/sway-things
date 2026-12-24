// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! A search that works: it lists the rows of the sample page and the pages of its sidebar that hold
//! what is typed, and goes to the one that is picked.

use std::cell::RefCell;
use std::rc::Rc;

use gtk::prelude::*;
use gtk::{gdk, glib, pango};
use sway_things_ui::{Search, Unfold, reveal};

use super::item::label;

/// Everything in `widget` with a CSS class.
fn all_with(widget: &gtk::Widget, class: &str) -> Vec<gtk::Widget> {
    let mut found = Vec::new();
    let mut child = widget.first_child();
    while let Some(part) = child {
        if part.has_css_class(class) {
            found.push(part.clone());
        }
        found.extend(all_with(&part, class));
        child = part.next_sibling();
    }
    found
}

fn text_in(widget: &gtk::Widget, class: &str) -> String {
    let labels = all_with(widget, class);
    let label = labels.first().and_then(|part| part.downcast_ref());
    label.map_or(String::new(), |label: &gtk::Label| label.text().to_string())
}

/// `text` with what was searched in bold.
fn result(text: &str, wanted: &str, below: &str) -> gtk::Box {
    let name = label(text, "st-name");
    // As long as the lowercase text has its letters at the same places.
    if let Some(start) = text.to_lowercase().find(wanted) {
        let end = start + wanted.len();
        if text.is_char_boundary(start) && text.is_char_boundary(end) {
            let bold = pango::AttrList::new();
            let mut weight = pango::AttrInt::new_weight(pango::Weight::Ultrabold);
            let mut line = pango::AttrInt::new_underline(pango::Underline::Single);
            weight.set_start_index(u32::try_from(start).unwrap_or(0));
            weight.set_end_index(u32::try_from(end).unwrap_or(0));
            line.set_start_index(u32::try_from(start).unwrap_or(0));
            line.set_end_index(u32::try_from(end).unwrap_or(0));
            bold.insert(weight);
            bold.insert(line);
            name.set_attributes(Some(&bold));
        }
    }
    let texts = gtk::Box::new(gtk::Orientation::Vertical, 1);
    texts.append(&name);
    texts.append(&label(below, "st-dim"));
    texts
}

/// What a result leads to.
#[derive(Clone)]
struct Target {
    /// The page of the sidebar.
    page: gtk::ListBoxRow,
    /// The row on it, if it isn't the page itself.
    item: Option<gtk::Widget>,
}

/// Shows the page of `target`, unfolds the section around its row and brings that to the middle.
fn go_to(nav: &gtk::ListBox, target: &Target) {
    nav.select_row(Some(&target.page));
    let Some(item) = &target.item else {
        return;
    };
    let fold = item
        .ancestor(Unfold::static_type())
        .and_downcast::<Unfold>();
    if let Some(fold) = fold.filter(|fold| !fold.is_open()) {
        // Its heading knows how to open it.
        if let Some(heading) = fold.prev_sibling().and_downcast::<gtk::Button>() {
            heading.emit_clicked();
        }
    }
    reveal(item);
}

/// The name of a page in the sidebar.
pub fn name_of(row: &gtk::ListBoxRow) -> String {
    let label = row.child().and_then(|line| line.last_child());
    let label = label.and_downcast::<gtk::Label>();
    label.map_or(String::new(), |label| label.text().to_string())
}

/// Lists what holds `wanted` in `list`: the pages of `nav`, and the rows on them in `pages`, of
/// which those on the page that is shown come first.
fn fill(list: &gtk::ListBox, wanted: &str, nav: &gtk::ListBox, pages: &gtk::Stack) -> Vec<Target> {
    list.remove_all();
    let mut rows: Vec<gtk::ListBoxRow> = (0..).map_while(|index| nav.row_at_index(index)).collect();
    let mut found = Vec::new();
    for page in &rows {
        let name = name_of(page);
        if name.to_lowercase().contains(wanted) {
            list.append(&result(&name, wanted, "Page"));
            found.push(Target {
                page: page.clone(),
                item: None,
            });
        }
    }
    rows.sort_by_key(|row| !row.is_selected());
    for page in rows {
        let name = name_of(&page);
        let Some(content) = pages.child_by_name(&name) else {
            continue;
        };
        for item in all_with(&content, "st-item") {
            let texts = ["st-name", "st-dim", "st-directive"].map(|part| text_in(&item, part));
            if texts
                .iter()
                .any(|text| text.to_lowercase().contains(wanted))
            {
                list.append(&result(&texts[0], wanted, &name));
                found.push(Target {
                    page: page.clone(),
                    item: Some(item),
                });
            }
        }
    }
    found
}

/// `nav`, the list of the pages, which gives way to the results of `search` in `pages`.
pub fn results(
    search: &Search,
    nav: &gtk::ListBox,
    shown: &impl IsA<gtk::Widget>,
    pages: &gtk::Stack,
) -> gtk::ScrolledWindow {
    let list = gtk::ListBox::new();
    list.add_css_class("st-nav");
    list.set_selection_mode(gtk::SelectionMode::None);
    let nothing = label("", "st-dim");
    nothing.set_valign(gtk::Align::Start);
    nothing.set_margin_start(10);
    let stack = gtk::Stack::builder()
        .transition_type(gtk::StackTransitionType::Crossfade)
        .transition_duration(150)
        .vhomogeneous(false)
        .build();
    stack.add_child(shown);
    stack.add_child(&list);
    stack.add_child(&nothing);
    let names = shown.clone().upcast::<gtk::Widget>();
    let targets: Rc<RefCell<Vec<Target>>> = Rc::default();

    search.entry().connect_changed(glib::clone!(
        #[weak]
        nav,
        #[weak]
        pages,
        #[weak]
        list,
        #[weak]
        nothing,
        #[weak]
        stack,
        #[strong]
        targets,
        move |entry| {
            let wanted = entry.text().trim().to_lowercase();
            if wanted.is_empty() {
                stack.set_visible_child(&names);
                return;
            }
            let found = fill(&list, &wanted, &nav, &pages);
            if found.is_empty() {
                nothing.set_label(&format!("Nothing found for “{}”", entry.text().trim()));
                stack.set_visible_child(&nothing);
            } else {
                stack.set_visible_child(&list);
            }
            targets.replace(found);
        }
    ));
    let entry = search.entry();
    list.connect_row_activated(glib::clone!(
        #[weak]
        nav,
        #[weak]
        entry,
        #[strong]
        targets,
        move |_, row| {
            let index = usize::try_from(row.index()).unwrap_or(usize::MAX);
            let target = targets.borrow().get(index).cloned();
            if let Some(target) = target {
                go_to(&nav, &target);
                // The rows can be looked through one after the other, but a page is where it ends.
                if target.item.is_none() {
                    entry.set_text("");
                }
            }
        }
    ));
    // Enter takes the first result, and the arrow down goes into the list.
    entry.connect_activate(glib::clone!(
        #[weak]
        list,
        #[weak]
        stack,
        move |_| {
            let first = list.row_at_index(0);
            let first = first.filter(|_| stack.visible_child().as_ref() == Some(list.upcast_ref()));
            if let Some(first) = first {
                first.emit_activate();
            }
        }
    ));
    let keys = gtk::EventControllerKey::new();
    keys.set_propagation_phase(gtk::PropagationPhase::Capture);
    keys.connect_key_pressed(glib::clone!(
        #[weak]
        list,
        #[upgrade_or]
        glib::Propagation::Proceed,
        move |_, key, _, _| match list.row_at_index(0) {
            Some(first) if key == gdk::Key::Down && list.is_mapped() => {
                first.grab_focus();
                glib::Propagation::Stop
            }
            _ => glib::Propagation::Proceed,
        }
    ));
    entry.add_controller(keys);
    // However long the results are, the sidebar keeps its width.
    gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::External)
        .vexpand(true)
        .child(&stack)
        .build()
}
