// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The keyboard layouts of the Keyboard page, below the row of the layouts setting: a row per
//! layout with its variant, reordered by drag and drop or with Alt+↑ and Alt+↓, removed with ✕
//! or Delete, and _Add Layout…_, a popover that searches the layouts and variants of the XKB
//! rules. A layout with the same variant is there once, and at most [`MAX_LAYOUTS`] can be added.
//!
//! The layouts and the variants are two settings. Every change tries both as one change through
//! the safety net ([`Model::try_risky_all`]), so a layout and its variant stay together. A layout
//! that is added is stored at once. The last layout can't be removed. The list follows the device
//! the row of the layouts is for.

use gtk::prelude::*;
use gtk::subclass::prelude::*;
use gtk::{gdk, glib};
use sway_things_core::registry::{Registry, Value};
use sway_things_core::xkb::MAX_LAYOUTS;
use sway_things_ui::badge::{self, Look};

use super::SettingRow;
use crate::i18n::{Msg, msg, tr, trf};
use crate::model::Model;
use crate::style;
use crate::xkb;

/// The key of the layouts.
pub const LAYOUTS: &str = sway_things_core::registry::input::XKB_LAYOUT;
/// The key of the variants, one for each layout.
pub const VARIANTS: &str = sway_things_core::registry::input::XKB_VARIANT;

/// The layouts and variants (as many as layouts) a list shows, and why they are locked.
type Shown = (Vec<String>, Vec<String>, Option<String>);

/// What the drag handle and the keyboard offer, for its tooltip and screen readers.
const HOW_TO_MOVE: Msg =
    msg!("Drag to reorder, or press Alt+Up or Alt+Down. Delete removes the layout.");

/// Said of a layout that is in the list, where it could be added.
const ADDED: Msg = msg!("Added already");
/// Why no layout can be added, and why those after the fourth do nothing.
const NO_MORE: Msg = msg!("sway uses up to 4 layouts");

/// A layout to add, with its row.
#[derive(Debug)]
struct Choice {
    layout: String,
    variant: String,
    row: gtk::ListBoxRow,
    added: gtk::Label,
}

mod imp {
    use std::cell::{Cell, OnceCell, RefCell};

    use gtk::glib;
    use gtk::prelude::*;
    use gtk::subclass::prelude::*;

    use sway_things_ui::Reorder;

    use crate::model::Model;
    use crate::widgets::SettingRow;

    #[derive(Debug, Default)]
    pub struct LayoutList {
        pub(super) row: OnceCell<SettingRow>,
        pub(super) model: OnceCell<Model>,
        pub(super) list: Reorder,
        /// Set when the rows may be in another order than what is shown.
        pub(super) moved: Cell<bool>,
        pub(super) add: gtk::MenuButton,
        pub(super) search: gtk::SearchEntry,
        pub(super) results: gtk::ListBox,
        /// What can be added. The rows in `results` are named by their place here, as the search
        /// sorts them.
        pub(super) choices: RefCell<Vec<super::Choice>>,
        /// The place of each choice in what the search found, and `None` for those it didn't.
        pub(super) found: RefCell<Vec<Option<usize>>>,
        /// The variants in effect, also those left over without a layout.
        pub(super) variants: RefCell<Vec<String>>,
        /// The layouts and variants (as many as layouts) the rows show, and why they are locked.
        pub(super) shown: RefCell<Option<super::Shown>>,
        /// The row to give the focus once the list is built again, after a move by keyboard.
        pub(super) focus: Cell<Option<usize>>,
        /// Set while the rows are built, so their drop-downs don't send changes.
        pub(super) updating: Cell<bool>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for LayoutList {
        const NAME: &'static str = "StLayoutList";
        type Type = super::LayoutList;
        type ParentType = gtk::Widget;

        fn class_init(klass: &mut Self::Class) {
            klass.set_css_name("st-layout-list");
            klass.set_layout_manager_type::<gtk::BoxLayout>();
        }
    }

    impl ObjectImpl for LayoutList {
        fn dispose(&self) {
            while let Some(child) = self.obj().first_child() {
                child.unparent();
            }
        }
    }

    impl WidgetImpl for LayoutList {}

    #[derive(Debug, Default)]
    pub struct LayoutRow;

    #[glib::object_subclass]
    impl ObjectSubclass for LayoutRow {
        const NAME: &'static str = "StLayoutRow";
        type Type = super::LayoutRow;
        type ParentType = gtk::Widget;

        fn class_init(klass: &mut Self::Class) {
            klass.set_css_name("row");
            klass.set_accessible_role(gtk::AccessibleRole::ListItem);
            klass.set_layout_manager_type::<gtk::BinLayout>();
        }
    }

    impl ObjectImpl for LayoutRow {
        fn dispose(&self) {
            while let Some(child) = self.obj().first_child() {
                child.unparent();
            }
        }
    }

    impl WidgetImpl for LayoutRow {}
}

glib::wrapper! {
    /// The row of a layout. It takes the focus itself, which GTK's own row does only in a
    /// [`gtk::ListBox`] and a box never.
    pub struct LayoutRow(ObjectSubclass<imp::LayoutRow>)
        @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl LayoutRow {
    fn new(content: &gtk::Box) -> Self {
        let row: Self = glib::Object::builder().property("focusable", true).build();
        content.set_parent(&row);
        row
    }
}

glib::wrapper! {
    /// The layouts of a keyboard, or of all keyboards, with their variants.
    pub struct LayoutList(ObjectSubclass<imp::LayoutList>)
        @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl LayoutList {
    /// The list for the row of the layouts setting, `row`.
    pub fn new(model: &Model, row: &SettingRow) -> Self {
        let list: Self = glib::Object::new();
        let imp = list.imp();
        crate::cell::init(&imp.row, row.clone());
        crate::cell::init(&imp.model, model.clone());
        if let Some(layout) = list.layout_manager().and_downcast::<gtk::BoxLayout>() {
            layout.set_orientation(gtk::Orientation::Vertical);
            layout.set_spacing(10);
        }
        imp.list.add_css_class("st-layouts");
        imp.list.connect_moved(glib::clone!(
            #[weak]
            list,
            move |from, to| {
                list.imp().moved.set(true);
                list.move_layout(from, to);
            }
        ));
        imp.list.connect_settled(glib::clone!(
            #[weak]
            list,
            move || list.refresh()
        ));
        imp.list
            .update_property(&[gtk::accessible::Property::Label(tr(msg!("Layouts")))]);
        imp.list.set_parent(&list);
        list.build_add();
        imp.add.set_parent(&list);

        model.connect_changed(glib::clone!(
            #[weak]
            list,
            move |_| list.refresh()
        ));
        row.connect_device_changed(glib::clone!(
            #[weak]
            list,
            move |_| list.refresh()
        ));
        list.refresh();
        list
    }

    /// The layouts and the variants (as many as there are layouts) the list shows.
    pub fn shown(&self) -> (Vec<String>, Vec<String>) {
        self.imp()
            .shown
            .borrow()
            .as_ref()
            .map(|(layouts, variants, _)| (layouts.clone(), variants.clone()))
            .unwrap_or_default()
    }

    /// The layouts and variants once the changes in progress are done: what the next one starts
    /// from.
    fn upcoming(&self) -> (Vec<String>, Vec<String>) {
        let (shown, shown_variants) = self.shown();
        let layouts = self.queued(LAYOUTS).unwrap_or(shown);
        let mut variants = self.queued(VARIANTS).unwrap_or(shown_variants);
        variants.resize(layouts.len(), String::new());
        (layouts, variants)
    }

    /// The items of `key` that a change in progress stores.
    fn queued(&self, key: &'static str) -> Option<Vec<String>> {
        let imp = self.imp();
        let device = imp.row.get()?.device();
        imp.model.get()?.queued_list(key, device.as_deref())
    }

    /// The rows of the layouts, in order.
    pub fn rows(&self) -> Vec<gtk::Widget> {
        self.imp().list.rows()
    }

    /// The _Add Layout…_ button.
    pub fn add_button(&self) -> &gtk::MenuButton {
        &self.imp().add
    }

    /// Adds `layout` with `variant` (empty for none) at the end, unless it is there or there is no
    /// room for another one.
    pub fn add(&self, layout: &str, variant: &str) {
        let (mut layouts, mut variants) = self.upcoming();
        if layouts.len() >= MAX_LAYOUTS || self.has(layout, variant) {
            return;
        }
        layouts.push(layout.to_owned());
        variants.push(variant.to_owned());
        self.change(layouts, variants);
    }

    /// Whether `layout` with `variant` is in the list.
    fn has(&self, layout: &str, variant: &str) -> bool {
        let (layouts, variants) = self.upcoming();
        let mut pairs = layouts.iter().zip(&variants);
        pairs.any(|pair| pair == (&layout.to_owned(), &variant.to_owned()))
    }

    /// Moves the layout at `from` with its variant to `to`, through the safety net.
    pub fn move_layout(&self, from: usize, to: usize) {
        let (mut layouts, mut variants) = self.upcoming();
        if from >= layouts.len() || to >= layouts.len() || from == to {
            return;
        }
        let layout = layouts.remove(from);
        let variant = variants.remove(from);
        layouts.insert(to, layout);
        variants.insert(to, variant);
        self.imp().focus.set(Some(to));
        self.change(layouts, variants);
    }

    /// Removes the layout at `index` with its variant, through the safety net. The last layout
    /// stays.
    pub fn remove(&self, index: usize) {
        let (mut layouts, mut variants) = self.upcoming();
        if layouts.len() < 2 || index >= layouts.len() {
            return;
        }
        layouts.remove(index);
        variants.remove(index);
        self.imp()
            .focus
            .set(Some(index.min(layouts.len().saturating_sub(1))));
        self.change(layouts, variants);
    }

    /// Gives the layout at `index` the variant `variant`, through the safety net.
    pub fn set_variant(&self, index: usize, variant: &str) {
        let (layouts, mut variants) = self.upcoming();
        if let Some(old) = variants.get_mut(index) {
            variant.clone_into(old);
        }
        self.change(layouts, variants);
    }

    /// Tries `layouts` with `variants` as one change: only the settings that change.
    fn change(&self, layouts: Vec<String>, mut variants: Vec<String>) {
        let imp = self.imp();
        let (Some(row), Some(model)) = (imp.row.get(), imp.model.get()) else {
            return;
        };
        let (old_layouts, _) = self.upcoming();
        // Also what was left over from a layout that is gone, or the next one would get it.
        let mut old_variants = self
            .queued(VARIANTS)
            .unwrap_or_else(|| imp.variants.borrow().clone());
        // Rendering pads the variants again; stored, they end with the last one there is.
        trim(&mut variants);
        trim(&mut old_variants);
        let mut changes = Vec::new();
        if layouts != old_layouts {
            changes.push((LAYOUTS, Some(Value::List(layouts))));
        }
        if variants != old_variants {
            changes.push((VARIANTS, Some(Value::List(variants))));
        }
        if changes.is_empty() {
            return;
        }
        row.set_error(None);
        model.try_risky_all(row.device().as_deref(), changes);
    }

    /// Shows the layouts and variants in effect for the device of the row, unless they are shown.
    fn refresh(&self) {
        let imp = self.imp();
        // Both ends are followed by another refresh.
        if imp.list.is_carrying() || self.queued(LAYOUTS).is_some() {
            return;
        }
        let (Some(row), Some(model)) = (imp.row.get(), imp.model.get()) else {
            return;
        };
        let Some(variants_setting) = Registry::builtin().get(VARIANTS) else {
            return;
        };
        let device = row.device();
        let Some(Value::List(layouts)) = row.value() else {
            return;
        };
        let mut variants = match model
            .view(variants_setting, device.as_deref())
            .map(|view| view.value)
        {
            Some(Value::List(variants)) => variants,
            _ => Vec::new(),
        };
        imp.variants.replace(variants.clone());
        variants.resize(layouts.len(), String::new());
        let locked = row.locked();
        let shown = Some((layouts, variants, locked));
        // The rows are where they were dropped, also if the change didn't work.
        if *imp.shown.borrow() == shown && !imp.moved.get() {
            return;
        }
        imp.shown.replace(shown);
        self.build_rows();
    }

    /// Builds a row for each layout shown.
    fn build_rows(&self) {
        let imp = self.imp();
        imp.moved.set(false);
        imp.list.clear();
        let Some((layouts, variants, locked)) = imp.shown.borrow().clone() else {
            return;
        };
        imp.updating.set(true);
        let count = layouts.len();
        for (index, (layout, variant)) in layouts.iter().zip(&variants).enumerate() {
            let (item, handle) = self.layout_row(index, count, layout, variant);
            imp.list.append(&item, &handle);
        }
        imp.updating.set(false);
        let sensitive = locked.is_none();
        imp.list.set_sensitive(sensitive);
        imp.list.set_tooltip_text(locked.as_deref());
        let is_full = count >= MAX_LAYOUTS;
        imp.add.set_sensitive(sensitive && !is_full);
        let why = locked.or_else(|| is_full.then(|| tr(NO_MORE).to_owned()));
        imp.add.set_tooltip_text(why.as_deref());
        if let Some(index) = imp.focus.take()
            && let Some(item) = self.rows().get(index)
        {
            item.grab_focus();
        }
    }

    /// The row of the layout at `index` of `count`: a drag handle, its name, its variant and a
    /// remove button.
    fn layout_row(
        &self,
        index: usize,
        count: usize,
        layout: &str,
        variant: &str,
    ) -> (LayoutRow, gtk::Image) {
        let label = xkb::layout_label(layout);
        let content = gtk::Box::new(gtk::Orientation::Horizontal, 12);

        let handle = gtk::Image::from_icon_name("list-drag-handle-symbolic");
        handle.set_tooltip_text(Some(tr(HOW_TO_MOVE)));
        handle.set_accessible_role(gtk::AccessibleRole::Presentation);
        content.append(&handle);

        let name = gtk::Label::new(Some(&label));
        name.set_hexpand(true);
        crate::widgets::text::wrap(&name);
        content.append(&name);

        let mut variants = variant_choices(layout, variant);
        // One that another row has would make them the same.
        variants.retain(|(name, _)| name == variant || !self.has(layout, name));
        let labels: Vec<&str> = variants.iter().map(|(_, label)| label.as_str()).collect();
        let dropdown = crate::widgets::fields::drop_down(&labels);
        dropdown.set_valign(gtk::Align::Center);
        dropdown.update_property(&[gtk::accessible::Property::Label(&trf(
            msg!("Variant of {layout}"),
            &[("layout", &label)],
        ))]);
        if let Some(selected) = variants
            .iter()
            .position(|(name, _)| name == variant)
            .and_then(|position| u32::try_from(position).ok())
        {
            dropdown.set_selected(selected);
        }
        let names: Vec<String> = variants.into_iter().map(|(name, _)| name).collect();
        dropdown.connect_selected_notify(glib::clone!(
            #[weak(rename_to = list)]
            self,
            move |dropdown| {
                if list.imp().updating.get() {
                    return;
                }
                let selected = usize::try_from(dropdown.selected()).ok();
                if let Some(name) = selected.and_then(|selected| names.get(selected)) {
                    list.set_variant(index, name);
                }
            }
        ));
        content.append(&dropdown);
        if index >= MAX_LAYOUTS {
            let unused = badge::badge(tr(msg!("Not in effect")), None, Look::Attention);
            unused.set_valign(gtk::Align::Center);
            unused.set_tooltip_text(Some(tr(NO_MORE)));
            content.append(&unused);
        }

        let remove = gtk::Button::from_icon_name("window-close-symbolic");
        remove.add_css_class("flat");
        remove.set_valign(gtk::Align::Center);
        remove.update_property(&[gtk::accessible::Property::Label(&trf(
            msg!("Remove {layout}"),
            &[("layout", &label)],
        ))]);
        if count < 2 {
            remove.set_sensitive(false);
            remove.set_tooltip_text(Some(tr(msg!("A keyboard needs at least one layout"))));
        } else {
            remove.set_tooltip_text(Some(tr(msg!("Remove the layout"))));
        }
        remove.connect_clicked(glib::clone!(
            #[weak(rename_to = list)]
            self,
            move |_| list.remove(index)
        ));
        content.append(&remove);

        let item = LayoutRow::new(&content);
        item.update_property(&[
            gtk::accessible::Property::Label(&trf(
                msg!("{layout}, layout {position} of {count}"),
                &[
                    ("layout", &label),
                    ("position", &(index + 1)),
                    ("count", &count),
                ],
            )),
            gtk::accessible::Property::Description(tr(HOW_TO_MOVE)),
        ]);
        self.add_keys(&item, index);
        (item, handle)
    }

    /// Delete on the row of the layout at `index` removes it.
    fn add_keys(&self, item: &LayoutRow, index: usize) {
        let keys = gtk::EventControllerKey::new();
        keys.connect_key_pressed(glib::clone!(
            #[weak(rename_to = list)]
            self,
            #[upgrade_or]
            glib::Propagation::Proceed,
            move |_, key, _, _| {
                if matches!(key, gdk::Key::Delete | gdk::Key::KP_Delete) {
                    list.remove(index);
                    return glib::Propagation::Stop;
                }
                glib::Propagation::Proceed
            }
        ));
        item.add_controller(keys);
    }

    /// _Add Layout…_ and its popover: a search entry over the results, which show the layouts,
    /// and while searching the layouts and variants that match.
    fn build_add(&self) {
        let imp = self.imp();
        imp.add.set_label(tr(msg!("Add Layout…")));
        imp.add.set_halign(gtk::Align::Start);
        imp.add.set_always_show_arrow(false);

        imp.search
            .set_placeholder_text(Some(tr(msg!("Search layouts"))));
        imp.search
            .update_property(&[gtk::accessible::Property::Label(tr(msg!("Search layouts")))]);
        imp.results.set_selection_mode(gtk::SelectionMode::Browse);
        imp.results.set_activate_on_single_click(true);
        imp.results
            .update_property(&[gtk::accessible::Property::Label(tr(msg!("Layouts")))]);
        imp.results.set_filter_func(glib::clone!(
            #[weak(rename_to = list)]
            self,
            #[upgrade_or]
            false,
            move |result| list.is_result_shown(result)
        ));
        imp.results.connect_row_activated(glib::clone!(
            #[weak(rename_to = list)]
            self,
            move |_, result| list.choose(result)
        ));
        imp.results.set_sort_func(glib::clone!(
            #[weak(rename_to = list)]
            self,
            #[upgrade_or]
            gtk::Ordering::Equal,
            move |one, other| list.place(one).cmp(&list.place(other)).into()
        ));
        imp.search.connect_search_changed(glib::clone!(
            #[weak(rename_to = list)]
            self,
            move |_| list.search()
        ));
        imp.search.connect_activate(glib::clone!(
            #[weak(rename_to = list)]
            self,
            move |_| {
                // The entry says a moment later that its text changed.
                list.search();
                let first = list.first_result();
                if let Some(first) = first.filter(gtk::prelude::WidgetExt::is_sensitive) {
                    list.choose(&first);
                }
            }
        ));
        imp.search.set_key_capture_widget(Some(&imp.results));

        let scroller = gtk::ScrolledWindow::new();
        scroller.set_policy(gtk::PolicyType::Never, gtk::PolicyType::Automatic);
        scroller.set_min_content_height(280);
        scroller.set_max_content_height(360);
        scroller.set_min_content_width(320);
        scroller.set_propagate_natural_height(true);
        scroller.set_child(Some(&imp.results));

        let content = gtk::Box::new(gtk::Orientation::Vertical, 8);
        content.append(&imp.search);
        content.append(&scroller);
        let popover = gtk::Popover::new();
        popover.set_child(Some(&content));
        popover.connect_show(glib::clone!(
            #[weak(rename_to = list)]
            self,
            move |_| {
                list.fill_results();
                list.mark_added();
                list.imp().search.grab_focus();
            }
        ));
        popover.connect_closed(glib::clone!(
            #[weak(rename_to = list)]
            self,
            move |_| list.imp().search.set_text("")
        ));
        imp.add.set_popover(Some(&popover));
    }

    /// Fills the results with every layout and variant of the XKB rules, once.
    fn fill_results(&self) {
        let imp = self.imp();
        if !imp.choices.borrow().is_empty() {
            return;
        }
        let mut choices = Vec::new();
        for layout in &xkb::rules().layouts {
            let name = &layout.item.name;
            choices.push(Choice::new(name, "", layout.item.shown()));
            for variant in &layout.variants {
                choices.push(Choice::new(name, &variant.name, variant.shown()));
            }
        }
        imp.found.replace(vec![None; choices.len()]);
        let rows: Vec<_> = choices.iter().map(|choice| choice.row.clone()).collect();
        imp.choices.replace(choices);
        for (index, row) in rows.iter().enumerate() {
            row.set_widget_name(&index.to_string());
            imp.results.append(row);
        }
    }

    /// Greys out the layouts that are in the list.
    fn mark_added(&self) {
        for choice in &*self.imp().choices.borrow() {
            let added = self.has(&choice.layout, &choice.variant);
            choice.row.set_sensitive(!added);
            choice.added.set_visible(added);
        }
    }

    /// Sorts the results by how well they match what is typed, with the best one picked.
    fn search(&self) {
        let imp = self.imp();
        let found = xkb::rules().find(&imp.search.text());
        let places: std::collections::HashMap<_, _> = found
            .iter()
            .enumerate()
            .map(|(place, found)| ((found.layout, found.variant), place))
            .collect();
        let place = |choice: &Choice| {
            let names = (choice.layout.as_str(), choice.variant.as_str());
            places.get(&names).copied()
        };
        let found = imp.choices.borrow().iter().map(place).collect();
        imp.found.replace(found);
        imp.results.invalidate_sort();
        imp.results.invalidate_filter();
        let first = self.first_result();
        imp.results.select_row(first.as_ref());
        if let Some(scroller) = imp
            .results
            .ancestor(gtk::ScrolledWindow::static_type())
            .and_downcast::<gtk::ScrolledWindow>()
        {
            scroller.vadjustment().set_value(0.0);
        }
    }

    /// Where the row `result` goes: what was found in its order, then the rest in that of the rules.
    fn place(&self, result: &gtk::ListBoxRow) -> (usize, usize) {
        let index = index_of(result);
        let found = index.and_then(|index| self.imp().found.borrow().get(index).copied()?);
        (found.unwrap_or(usize::MAX), index.unwrap_or(usize::MAX))
    }

    /// Whether the result row `result` matches the search: without one, the layouts that aren't
    /// exotic; while searching, every layout and variant that matches.
    fn is_result_shown(&self, result: &gtk::ListBoxRow) -> bool {
        let imp = self.imp();
        let Some(index) = index_of(result) else {
            return false;
        };
        if !imp.search.text().trim().is_empty() {
            return imp.found.borrow().get(index).copied().flatten().is_some();
        }
        let choices = imp.choices.borrow();
        choices.get(index).is_some_and(|choice| {
            let known = xkb::rules().layout(&choice.layout);
            choice.variant.is_empty() && known.is_some_and(|known| !known.item.extra)
        })
    }

    /// The first result the search shows.
    fn first_result(&self) -> Option<gtk::ListBoxRow> {
        self.results().into_iter().next()
    }

    /// The results the search shows, the best first.
    pub fn results(&self) -> Vec<gtk::ListBoxRow> {
        let children = std::iter::successors(self.imp().results.first_child(), |child| {
            child.next_sibling()
        });
        children
            .filter_map(|child| child.downcast::<gtk::ListBoxRow>().ok())
            .filter(|result| self.is_result_shown(result))
            .collect()
    }

    /// Adds the layout and variant of the result row `result`, and closes the popover.
    fn choose(&self, result: &gtk::ListBoxRow) {
        let imp = self.imp();
        let choice = index_of(result).and_then(|index| {
            let choices = imp.choices.borrow();
            let choice = choices.get(index)?;
            Some((choice.layout.clone(), choice.variant.clone()))
        });
        imp.add.popdown();
        if let Some((layout, variant)) = choice {
            self.add(&layout, &variant);
        }
    }
}

/// The place in the choices of the result row `result`.
fn index_of(result: &gtk::ListBoxRow) -> Option<usize> {
    result.widget_name().parse().ok()
}

impl Choice {
    /// A layout called `label`: its name, and below it the one sway takes.
    fn new(layout: &str, variant: &str, label: &str) -> Self {
        let name = if variant.is_empty() {
            layout.to_owned()
        } else {
            format!("{layout}({variant})")
        };
        let title = gtk::Label::new(Some(label));
        crate::widgets::text::wrap(&title);
        let detail = gtk::Label::new(Some(&name));
        detail.set_xalign(0.0);
        detail.add_css_class("monospace");
        detail.add_css_class(style::DIM);
        let texts = gtk::Box::new(gtk::Orientation::Vertical, 2);
        texts.set_hexpand(true);
        texts.append(&title);
        texts.append(&detail);
        let added = gtk::Label::new(Some(tr(ADDED)));
        added.add_css_class(style::DIM);
        added.set_visible(false);
        let content = gtk::Box::new(gtk::Orientation::Horizontal, 12);
        content.set_margin_top(6);
        content.set_margin_bottom(6);
        content.set_margin_start(8);
        content.set_margin_end(8);
        content.append(&texts);
        content.append(&added);
        let row = gtk::ListBoxRow::new();
        row.set_child(Some(&content));
        row.update_property(&[gtk::accessible::Property::Label(label)]);
        Self {
            layout: layout.to_owned(),
            variant: variant.to_owned(),
            row,
            added,
        }
    }
}

/// The variants to pick for `layout`: none first, then those of the XKB rules. `current` is
/// added if the rules don't know it.
fn variant_choices(layout: &str, current: &str) -> Vec<(String, String)> {
    // TRANSLATORS: The variant of a keyboard layout that is no variant.
    let mut choices = vec![(String::new(), tr(msg!("Standard")).to_owned())];
    if let Some(known) = xkb::rules().layout(layout) {
        choices.extend(
            known
                .variants
                .iter()
                .map(|variant| (variant.name.clone(), variant.shown().to_owned())),
        );
    }
    if !choices.iter().any(|(name, _)| name == current) {
        choices.push((current.to_owned(), xkb::variant_label(layout, current)));
    }
    choices
}

/// Drops the empty variants at the end.
fn trim(variants: &mut Vec<String>) {
    while variants.last().is_some_and(String::is_empty) {
        variants.pop();
    }
}

#[cfg(test)]
mod tests {
    use super::{trim, variant_choices};

    #[test]
    fn variants_end_with_the_last_one_there_is() {
        let mut variants = vec![String::new(), "nodeadkeys".to_owned(), String::new()];
        trim(&mut variants);
        assert_eq!(variants, ["", "nodeadkeys"]);
    }

    #[test]
    fn an_unknown_variant_is_still_offered() {
        let choices = variant_choices("no-such-layout", "custom");
        assert_eq!(choices.first().map(|(name, _)| name.as_str()), Some(""));
        assert!(choices.iter().any(|(name, _)| name == "custom"));
    }
}
