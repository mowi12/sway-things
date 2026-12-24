// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The sidebar beside the page that is shown: every page under its group, and the search over the
//! settings, whose results take the place of the pages. How it looks and moves, also as a column of
//! icons in a narrow window, is the library's [`sway_things_ui::Sidebar`].

use gtk::glib;
use gtk::glib::closure_local;
use gtk::pango;
use gtk::prelude::*;
use gtk::subclass::prelude::*;
use sway_things_core::registry::{Group, Hit, Link, Page, Registry, Setting};

use crate::i18n::{msg, msg_plural, ntrf, tr};

mod imp {
    use std::cell::{OnceCell, RefCell};
    use std::sync::OnceLock;

    use gtk::glib;
    use gtk::glib::subclass::Signal;
    use gtk::prelude::*;
    use gtk::subclass::prelude::*;
    use sway_things_core::registry::{Link, SearchIndex};
    use sway_things_ui::Search;

    use crate::i18n::{msg, tr};

    #[derive(Default)]
    pub struct Sidebar {
        /// What is beside the list: the page, with the banners above it.
        pub content: gtk::Box,
        pub view: OnceCell<sway_things_ui::Sidebar>,
        pub results: gtk::ListBox,
        /// The texts of the pages and settings, built on the first search.
        pub index: OnceCell<SearchIndex<'static>>,
        /// The words the results are for.
        pub query: RefCell<String>,
        /// What the rows of the results open, in their order.
        pub hits: RefCell<Vec<Link<'static>>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Sidebar {
        const NAME: &'static str = "StSidebar";
        type Type = super::Sidebar;
        type ParentType = gtk::Widget;

        fn class_init(klass: &mut Self::Class) {
            klass.set_css_name("st-shell");
            klass.set_layout_manager_type::<gtk::BinLayout>();
        }
    }

    impl ObjectImpl for Sidebar {
        fn constructed(&self) {
            self.parent_constructed();
            let sidebar = self.obj();
            self.content.set_orientation(gtk::Orientation::Vertical);
            self.build_results();
            sidebar.view().set_parent(&*sidebar);
        }

        fn dispose(&self) {
            if let Some(view) = self.view.get() {
                view.unparent();
            }
        }

        fn signals() -> &'static [Signal] {
            static SIGNALS: OnceLock<Vec<Signal>> = OnceLock::new();
            SIGNALS.get_or_init(|| {
                vec![
                    // A page was opened from the sidebar; the argument is its id.
                    Signal::builder("page-activated")
                        .param_types([String::static_type()])
                        .build(),
                    // A search result was opened; the argument is its link: a page id or the key
                    // of a setting.
                    Signal::builder("link-activated")
                        .param_types([String::static_type()])
                        .build(),
                ]
            })
        }
    }

    impl WidgetImpl for Sidebar {}

    impl Sidebar {
        /// The library's sidebar with every page, the search and what is beside them.
        pub fn build_view(&self) -> sway_things_ui::Sidebar {
            let sidebar = self.obj();
            let texts = [
                msg!("Search settings"),
                msg!("Try “wallpaper”"),
                msg!("Try “caps lock”"),
                msg!("Try “battery”"),
            ];
            let search = Search::new(&texts.map(tr), tr(msg!("Clear the search")));
            let view = super::view(&search, &self.results, &self.content);
            view.connect_picked(glib::clone!(
                #[weak]
                sidebar,
                move |_, group, place| {
                    if let Some(page) = super::page_at(group, place) {
                        sidebar.emit_by_name::<()>("page-activated", &[&page.id()]);
                    }
                }
            ));
            search.entry().connect_changed(glib::clone!(
                #[weak]
                sidebar,
                move |entry| sidebar.show_results(&entry.text())
            ));
            // Enter opens the best result.
            search.entry().connect_activate(glib::clone!(
                #[weak]
                sidebar,
                move |_| {
                    if sidebar.is_searching() {
                        sidebar.open_result(0);
                    }
                }
            ));
            view
        }

        /// The list of what was found.
        fn build_results(&self) {
            let sidebar = self.obj();
            self.results.add_css_class("st-nav");
            // The one opened last stays marked, and `Esc` on its page goes back to it.
            self.results.set_selection_mode(gtk::SelectionMode::Single);
            self.results.set_activate_on_single_click(true);
            self.results
                .update_property(&[gtk::accessible::Property::Label(tr(msg!("Search results")))]);
            let nothing = gtk::Label::builder()
                .label(tr(msg!("No settings found")))
                .valign(gtk::Align::Start)
                .css_classes(["st-no-results", crate::style::DIM])
                .build();
            crate::widgets::text::wrap_centered(&nothing);
            self.results.set_placeholder(Some(&nothing));
            self.results.connect_row_activated(glib::clone!(
                #[weak]
                sidebar,
                move |_, row| sidebar.open_result(row.index())
            ));
            // Up from the first result goes back to the search field.
            self.results.connect_keynav_failed(glib::clone!(
                #[weak]
                sidebar,
                #[upgrade_or]
                glib::Propagation::Proceed,
                move |_, direction| {
                    if direction == gtk::DirectionType::Up && sidebar.focus_search() {
                        glib::Propagation::Stop
                    } else {
                        glib::Propagation::Proceed
                    }
                }
            ));
        }

        /// The search index, built the first time it is needed.
        pub fn index(&self) -> &SearchIndex<'static> {
            self.index.get_or_init(|| {
                SearchIndex::new(sway_things_core::registry::Registry::builtin(), tr)
            })
        }
    }
}

glib::wrapper! {
    /// The search field above every page under its group heading, and the page beside them. Arrow
    /// keys move through the pages, Enter or a click opens one. While the field has text, the
    /// results of the search take the place of the pages.
    pub struct Sidebar(ObjectSubclass<imp::Sidebar>)
        @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl std::fmt::Debug for imp::Sidebar {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("Sidebar")
    }
}

impl Default for Sidebar {
    fn default() -> Self {
        Self::new()
    }
}

/// The icon of a group, from the app's own resources.
const fn icon(group: Group) -> &'static str {
    match group {
        Group::Devices => "st-mouse-symbolic",
        Group::Connections => "st-wifi-symbolic",
        Group::Screens => "st-monitor-symbolic",
        Group::Appearance => "st-palette-symbolic",
        Group::Desktop => "st-app-window-symbolic",
        Group::System => "st-settings-symbolic",
    }
}

/// The library's sidebar with every page.
fn view(
    search: &sway_things_ui::Search,
    results: &gtk::ListBox,
    content: &gtk::Box,
) -> sway_things_ui::Sidebar {
    let pages = Group::ALL.map(|group| {
        let titles = group.pages().map(|page| tr(page.title()));
        titles.collect::<Vec<_>>()
    });
    let groups: Vec<_> = Group::ALL
        .into_iter()
        .zip(&pages)
        .map(|(group, pages)| sway_things_ui::sidebar::Group {
            icon: icon(group),
            name: tr(group.title()),
            pages,
        })
        .collect();
    let view = sway_things_ui::Sidebar::new(&groups, search, results, content, 0);
    view.set_name(tr(msg!("Settings pages")));
    view
}

/// The page at a place in a group of the sidebar.
fn page_at(group: usize, place: usize) -> Option<Page> {
    Group::ALL.get(group)?.pages().nth(place)
}

/// The group of `page`, and its place in it.
fn place_of(page: Page) -> Option<(usize, usize)> {
    let group = Group::ALL.iter().position(|group| *group == page.group())?;
    let place = page.group().pages().position(|other| other == page)?;
    Some((group, place))
}

impl Sidebar {
    /// A sidebar with every page, and nothing beside it yet.
    pub fn new() -> Self {
        glib::Object::new()
    }

    /// The library's sidebar, which knows its widths and whether it is open.
    pub fn view(&self) -> &sway_things_ui::Sidebar {
        let imp = self.imp();
        imp.view.get_or_init(|| imp.build_view())
    }

    /// What is beside the list.
    pub fn content(&self) -> &gtk::Box {
        &self.imp().content
    }

    /// Marks `page` as the open one, without emitting `page-activated`.
    pub fn select(&self, page: Page) {
        self.view().mark(place_of(page));
    }

    /// Marks no page as open, while something else is beside the list.
    pub fn unselect(&self) {
        self.view().mark(None);
    }

    /// The page marked as open.
    pub fn selected(&self) -> Option<Page> {
        let (group, place) = self.view().marked()?;
        page_at(group, place)
    }

    /// Moves the keyboard focus to the open page, or its group's icon in a narrow window. While
    /// searching, to the result opened last, or the first result, or the search field if nothing
    /// was found.
    pub fn focus_selected(&self) -> bool {
        if !self.is_searching() {
            return self.view().focus_marked();
        }
        let results = &self.imp().results;
        let row = results.selected_row().or_else(|| results.row_at_index(0));
        row.is_some_and(|row| row.grab_focus()) || self.focus_search()
    }

    /// The search field. Typing while the focus is elsewhere goes to it once it captures the
    /// keys of the window ([`gtk::SearchEntry::set_key_capture_widget`]).
    pub fn search_entry(&self) -> gtk::SearchEntry {
        self.view().search().entry().clone()
    }

    /// The list of search results.
    pub fn results(&self) -> &gtk::ListBox {
        &self.imp().results
    }

    /// Whether the results of a search take the place of the pages.
    pub fn is_searching(&self) -> bool {
        !self.search_entry().text().trim().is_empty()
    }

    /// Moves the keyboard focus to the search field, which comes out in a narrow window.
    pub fn focus_search(&self) -> bool {
        self.view().search_now();
        self.search_entry()
            .state_flags()
            .contains(gtk::StateFlags::FOCUS_WITHIN)
    }

    /// Searches for `query`, as if it had been typed into the search field.
    pub fn search(&self, query: &str) {
        self.search_entry().set_text(query);
    }

    /// Ends the search: clears the field, shows the pages again and gives the field the focus.
    /// Returns whether there was a search to end.
    pub fn stop_search(&self) -> bool {
        if !self.is_searching() {
            return false;
        }
        self.search("");
        self.focus_search();
        true
    }

    /// Lists what `query` finds. Without words the list stays as it is while the pages come back.
    fn show_results(&self, query: &str) {
        let imp = self.imp();
        let query = query.trim();
        if query.is_empty() {
            imp.query.replace(String::new());
            return;
        }
        if *imp.query.borrow() == query {
            return;
        }
        imp.query.replace(query.to_owned());
        let hits: Vec<Link<'static>> = imp.index().search(query).iter().map(Hit::link).collect();
        // Row by row: `remove_all` would remove the placeholder too.
        while let Some(row) = imp.results.row_at_index(0) {
            imp.results.remove(&row);
        }
        for link in &hits {
            imp.results.append(&result_row(link, query));
        }
        let count = hits.len();
        imp.hits.replace(hits);
        if let Some(area) = imp
            .results
            .ancestor(gtk::ScrolledWindow::static_type())
            .and_downcast::<gtk::ScrolledWindow>()
        {
            area.vadjustment().set_value(0.0);
        }
        let announcement = match count {
            0 => tr(msg!("No settings found")).to_owned(),
            n => ntrf(
                msg_plural!("{count} result", "{count} results"),
                n,
                &[("count", &n)],
            ),
        };
        imp.results
            .announce(&announcement, gtk::AccessibleAnnouncementPriority::Medium);
    }

    /// Opens the result at `index`, marks it, and emits `link-activated`. The results stay after a
    /// setting, so that the next one is a click away, but a page is where a search ends.
    fn open_result(&self, index: i32) {
        let imp = self.imp();
        let link = usize::try_from(index)
            .ok()
            .and_then(|index| imp.hits.borrow().get(index).copied());
        let Some(link) = link else { return };
        imp.results
            .select_row(imp.results.row_at_index(index).as_ref());
        // Whoever opens the page takes the list away from over it.
        let was_open = self.view().is_open();
        let had_focus = imp
            .results
            .state_flags()
            .contains(gtk::StateFlags::FOCUS_WITHIN);
        let text = link.setting().map_or(link.page().id(), Setting::key);
        self.emit_by_name::<()>("link-activated", &[&text]);
        if link.setting().is_none() && !was_open {
            self.search("");
            if had_focus {
                self.view().focus_marked();
            }
        }
    }

    /// Calls `callback` with the page the user opened.
    pub fn connect_page_activated<F: Fn(&Self, Page) + 'static>(
        &self,
        callback: F,
    ) -> glib::SignalHandlerId {
        self.connect_closure(
            "page-activated",
            false,
            closure_local!(move |sidebar: &Self, id: String| {
                if let Some(page) = Page::from_id(&id) {
                    callback(sidebar, page);
                }
            }),
        )
    }

    /// Calls `callback` with the page or setting of the search result the user opened.
    pub fn connect_link_activated<F: Fn(&Self, Link<'static>) + 'static>(
        &self,
        callback: F,
    ) -> glib::SignalHandlerId {
        self.connect_closure(
            "link-activated",
            false,
            closure_local!(move |sidebar: &Self, text: String| {
                if let Ok(link) = Link::parse(&text, Registry::builtin()) {
                    callback(sidebar, link);
                }
            }),
        )
    }
}

/// Where the words of `query` are in `title`, as pairs of byte offsets. None if lowercase letters
/// have other places than those they stand for.
fn found_in(title: &str, query: &str) -> Vec<(usize, usize)> {
    let small = title.to_lowercase();
    if small.len() != title.len() {
        return Vec::new();
    }
    query
        .to_lowercase()
        .split_whitespace()
        .filter_map(|word| {
            let start = small.find(word)?;
            Some((start, start + word.len()))
        })
        .filter(|(start, end)| title.is_char_boundary(*start) && title.is_char_boundary(*end))
        .collect()
}

/// The row of a search result: the title of the setting or page with the words of `query` in it
/// marked, and under it where it is ("Mouse & Touchpad › Touchpad" for a setting, the sidebar group
/// for a page).
fn result_row(link: &Link, query: &str) -> gtk::ListBoxRow {
    let page = link.page();
    let (title, place) = match link.setting() {
        Some(setting) => {
            let (page_title, section) = (tr(page.title()), tr(setting.section()));
            let place = if section.is_empty() || section == page_title {
                page_title.to_owned()
            } else {
                format!("{page_title} › {section}")
            };
            (tr(setting.title()), place)
        }
        None => (tr(page.title()), tr(page.group().title()).to_owned()),
    };
    let marks = pango::AttrList::new();
    for (start, end) in found_in(title, query) {
        let (Ok(start), Ok(end)) = (u32::try_from(start), u32::try_from(end)) else {
            continue;
        };
        let mut weight = pango::AttrInt::new_weight(pango::Weight::Ultrabold);
        let mut below = pango::AttrInt::new_underline(pango::Underline::Single);
        for mark in [&mut weight, &mut below] {
            mark.set_start_index(start);
            mark.set_end_index(end);
        }
        marks.insert(weight);
        marks.insert(below);
    }
    let title = gtk::Label::builder()
        .label(title)
        .attributes(&marks)
        .xalign(0.0)
        .ellipsize(pango::EllipsizeMode::End)
        .build();
    let place = gtk::Label::builder()
        .label(place)
        .xalign(0.0)
        .ellipsize(pango::EllipsizeMode::End)
        .css_classes(["st-result-place", crate::style::DIM])
        .build();
    let labels = gtk::Box::new(gtk::Orientation::Vertical, 2);
    labels.append(&title);
    labels.append(&place);
    gtk::ListBoxRow::builder().child(&labels).build()
}

#[cfg(test)]
mod tests {
    use sway_things_core::registry::Page;

    use super::{found_in, page_at, place_of};

    #[test]
    fn every_page_has_its_place() {
        for page in Page::ALL {
            let (group, place) = place_of(page).unwrap_or((usize::MAX, 0));
            assert_eq!(page_at(group, place), Some(page));
        }
        assert_eq!(page_at(0, 100), None);
        assert_eq!(page_at(100, 0), None);
    }

    #[test]
    fn the_words_are_marked_where_they_are() {
        assert_eq!(found_in("Pointer speed", "SPEED po"), [(8, 13), (0, 2)]);
        assert_eq!(found_in("Größe", "öß"), [(2, 6)]);
        assert_eq!(found_in("Pointer speed", "dpi"), []);
        // The small letter is longer than the capital one here.
        assert_eq!(found_in("İzmir", "zm"), []);
    }
}
