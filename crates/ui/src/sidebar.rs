// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The sidebar with the pages of the app, beside the page that is shown.
//!
//! In a wide window it is the list of every page. In a narrow one a column with the icon of each
//! group stays, and a click on one spreads the column out into that list, over the page: the icon
//! stays under the pointer and becomes the heading of its group. The glass at the top does the
//! same and becomes the search field.

use gtk::glib;
use gtk::prelude::*;
use gtk::subclass::prelude::*;

use crate::Search;

mod groups;

use groups::{Groups, between};

/// How wide the column of icons is, and the list, in pixels.
pub const WIDTHS: (i32, i32) = (52, 240);
/// How wide it is inside once it is the list, without what the stylesheet leaves at its sides.
const INSIDE: i32 = 220;
/// Where the names begin.
const NAME: i32 = 36;

/// Some pages below a heading.
#[derive(Debug, Clone, Copy)]
pub struct Group<'a> {
    /// The icon that stands for them in a narrow window.
    pub icon: &'a str,
    /// The heading.
    pub name: &'a str,
    /// The names of the pages.
    pub pages: &'a [&'a str],
}

/// A heading that keeps its place in the window while the list spreads out around it.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Anchor {
    group: usize,
    /// Its distance from the top of what can be seen: as an icon, and as a heading.
    closed: f64,
    open: f64,
}

impl Anchor {
    /// Where a heading that is at `now` goes as the list opens: nowhere, unless its pages, which are
    /// `high` with it, wouldn't be seen in `shown`.
    fn opening(group: usize, now: f64, high: f64, shown: f64) -> Self {
        let open = now.min(shown - high).max(0.0);
        Self {
            group,
            closed: now,
            open,
        }
    }

    /// Where a heading that is at `now`, `part` of the way to the list, comes from as it goes back to
    /// its icon at `closed`.
    fn closing(group: usize, now: f64, closed: f64, part: f64) -> Self {
        let open = if part > 0.05 {
            (now - closed * (1.0 - part)) / part
        } else {
            closed
        };
        Self {
            group,
            closed,
            open,
        }
    }

    fn at(self, part: f64) -> f64 {
        between(self.closed, self.open, part).round()
    }
}

/// A width asked for when it is needed.
type Width = Box<dyn Fn() -> i32>;

mod imp {
    use std::cell::{Cell, OnceCell, RefCell};
    use std::sync::LazyLock;
    use std::time::Duration;

    use gtk::glib::subclass::Signal;
    use gtk::prelude::*;
    use gtk::subclass::prelude::*;
    use gtk::{gdk, glib, graphene, gsk};

    use super::{Anchor, Groups, WIDTHS, Width, between};
    use crate::Search;
    use crate::motion::{self, Spring, Ticker};

    pub struct Sidebar {
        pub panel: gtk::Box,
        pub shade: gtk::Box,
        pub page: OnceCell<gtk::Widget>,
        pub search: OnceCell<Search>,
        pub groups: OnceCell<Groups>,
        /// The groups, or what was found.
        pub lists: gtk::Stack,
        pub area: gtk::ScrolledWindow,
        /// Below this width of the whole, only the icons stay.
        pub least: Cell<i32>,
        /// How wide the page has to be to have the list beside it, if it is more than that leaves.
        pub needs: RefCell<Option<Width>>,
        /// Whether it was ever laid out, and whether it is narrow.
        fitted: Cell<bool>,
        pub narrow: Cell<bool>,
        /// Whether the list is there in a narrow window, and which group opened it.
        pub open: Cell<bool>,
        pub from: Cell<usize>,
        /// 1 once the list is there, once the page makes room for it, and once the highlight is
        /// where it goes.
        spread: Cell<Spring>,
        beside: Cell<Spring>,
        moved: Cell<Spring>,
        anchor: Cell<Option<Anchor>>,
        ticker: Ticker,
        /// What had the focus before the list opened over the page.
        pub came_from: glib::WeakRef<gtk::Widget>,
    }

    impl Default for Sidebar {
        fn default() -> Self {
            let rests = |value| Cell::new(Spring::new(value, motion::SPREAD));
            Self {
                panel: gtk::Box::builder()
                    .orientation(gtk::Orientation::Vertical)
                    .spacing(10)
                    .accessible_role(gtk::AccessibleRole::Navigation)
                    .build(),
                shade: gtk::Box::new(gtk::Orientation::Vertical, 0),
                page: OnceCell::new(),
                search: OnceCell::new(),
                groups: OnceCell::new(),
                lists: gtk::Stack::new(),
                area: gtk::ScrolledWindow::new(),
                least: Cell::default(),
                needs: RefCell::default(),
                fitted: Cell::default(),
                narrow: Cell::default(),
                open: Cell::default(),
                from: Cell::default(),
                spread: rests(1.0),
                beside: rests(1.0),
                moved: rests(1.0),
                anchor: Cell::default(),
                ticker: Ticker::default(),
                came_from: glib::WeakRef::new(),
            }
        }
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Sidebar {
        const NAME: &'static str = "StSidebarView";
        type Type = super::Sidebar;
        type ParentType = gtk::Widget;

        fn class_init(klass: &mut Self::Class) {
            klass.set_css_name("st-sidebar");
        }
    }

    impl ObjectImpl for Sidebar {
        fn signals() -> &'static [Signal] {
            static SIGNALS: LazyLock<Vec<Signal>> = LazyLock::new(|| {
                vec![
                    Signal::builder("picked")
                        .param_types([u32::static_type(), u32::static_type()])
                        .build(),
                ]
            });
            &SIGNALS
        }

        fn dispose(&self) {
            while let Some(part) = self.obj().first_child() {
                part.unparent();
            }
        }
    }

    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_precision_loss,
        reason = "places in pixels"
    )]
    impl WidgetImpl for Sidebar {
        fn measure(&self, orientation: gtk::Orientation, _: i32) -> (i32, i32, i32, i32) {
            let page = self.page.get();
            let (least, natural) = page.map_or((0, 0), |page| {
                let (least, natural, _, _) = page.measure(orientation, -1);
                (least, natural)
            });
            if orientation == gtk::Orientation::Horizontal {
                return (least + WIDTHS.0, natural + WIDTHS.1, -1, -1);
            }
            let (own, _, _, _) = self.panel.measure(orientation, -1);
            (least.max(own), natural.max(own), -1, -1)
        }

        fn size_allocate(&self, width: i32, height: i32, _: i32) {
            self.fit(width);
            let sidebar = self.obj();
            let mirrored = sidebar.direction() == gtk::TextDirection::Rtl;
            let put = |part: &gtk::Widget, x: i32, wide: i32| {
                let x = if mirrored { width - x - wide } else { x };
                let place = graphene::Point::new(x as f32, 0.0);
                let place = gsk::Transform::new().translate(&place);
                part.allocate(wide, height, -1, Some(place));
            };
            let wide =
                |part: f64| between(f64::from(WIDTHS.0), f64::from(WIDTHS.1), part).round() as i32;
            let beside = wide(self.beside.get().value());
            let room = (width - beside).max(0);
            if let Some(page) = self.page.get() {
                let (least, _, _, _) = page.measure(gtk::Orientation::Horizontal, -1);
                put(page, beside, room.max(least));
            }
            self.shade.set_child_visible(self.over() > 0.0);
            put(self.shade.upcast_ref(), beside, room);
            let panel = wide(self.spread.get().value());
            let (least, _, _, _) = self.panel.measure(gtk::Orientation::Horizontal, -1);
            put(self.panel.upcast_ref(), 0, panel.max(least));
        }

        fn snapshot(&self, snapshot: &gtk::Snapshot) {
            let sidebar = self.obj();
            if let Some(page) = self.page.get() {
                sidebar.snapshot_child(page, snapshot);
            }
            let over = self.over();
            if over > 0.0 {
                snapshot.push_opacity(over);
                sidebar.snapshot_child(&self.shade, snapshot);
                snapshot.pop();
            }
            sidebar.snapshot_child(&self.panel, snapshot);
        }

        fn unmap(&self) {
            self.jump();
            self.parent_unmap();
        }
    }

    impl Sidebar {
        /// How far the list lies over the page.
        fn over(&self) -> f64 {
            (self.spread.get().value() - self.beside.get().value()).clamp(0.0, 1.0)
        }

        /// Follows the width of the whole.
        fn fit(&self, width: i32) {
            let needs = self.needs.borrow().as_ref().map_or(0, |needs| needs());
            let narrow = width < self.least.get().max(WIDTHS.1 + needs);
            let was_fitted = self.fitted.replace(true);
            if self.narrow.replace(narrow) == narrow {
                return;
            }
            // Who is in the list stays there: it lies over the page then. But a window doesn't
            // begin with it.
            let stays = narrow && was_fitted && self.has_focus_inside();
            self.open.set(stays);
            // Not while the parts get their places.
            glib::idle_add_local_once(glib::clone!(
                #[weak(rename_to = sidebar)]
                self.obj(),
                move || {
                    let imp = sidebar.imp();
                    let group = imp.group();
                    imp.from.set(group);
                    let is_closed = imp.narrow.get() && !imp.open.get();
                    let had_focus = is_closed && imp.has_focus_inside();
                    imp.go(group);
                    if is_closed {
                        // Only icons are left of it, not what was found.
                        sidebar.search().entry().set_text("");
                    }
                    if had_focus {
                        sidebar.focus_page();
                    }
                }
            ));
        }

        /// The group of the page that is shown.
        pub fn group(&self) -> usize {
            let picked = self.groups.get().and_then(Groups::picked);
            picked.map_or(0, |(group, _)| group)
        }

        /// Goes to where it belongs now. The heading at `group` keeps its place on the way.
        pub fn go(&self, group: usize) {
            let sidebar = self.obj();
            let (narrow, open) = (self.narrow.get(), self.open.get());
            let spreads = open || !narrow;
            self.tell();
            let part = self.spread.get().value();
            let place = self.area.vadjustment();
            if let Some(groups) = self.groups.get() {
                let places = groups.places();
                let now = places.head(group, part) - place.value();
                let shown = place.page_size();
                self.anchor.set(Some(if spreads {
                    Anchor::opening(group, now, groups.height_of(group), shown)
                } else {
                    Anchor::closing(group, now, places.head(group, 0.0), part)
                }));
            }
            let aim = |spring: &Cell<Spring>, on: bool| {
                let mut way = spring.get();
                way.aim(if on { 1.0 } else { 0.0 });
                spring.set(way);
            };
            aim(&self.spread, spreads);
            aim(&self.beside, !narrow);
            if sidebar.is_mapped() && motion::enabled(&*sidebar) {
                self.run();
            } else {
                self.jump();
            }
        }

        /// Sends the highlight to the page that was just marked.
        pub fn follow_mark(&self) {
            let sidebar = self.obj();
            let mut moved = self.moved.get();
            moved.jump(0.0);
            moved.aim(1.0);
            self.moved.set(moved);
            if sidebar.is_mapped() && motion::enabled(&*sidebar) {
                self.run();
            } else {
                self.jump();
            }
        }

        fn run(&self) {
            // The focus doesn't scroll while the list has its own way.
            self.follow_focus(false);
            self.ticker
                .run(&*self.obj(), |sidebar, passed| sidebar.imp().frame(passed));
        }

        fn frame(&self, passed: Duration) -> glib::ControlFlow {
            if !motion::enabled(&*self.obj()) {
                self.jump();
                return glib::ControlFlow::Break;
            }
            let mut rests = true;
            for spring in [&self.spread, &self.beside, &self.moved] {
                let mut way = spring.get();
                way.step(passed);
                rests &= way.at_rest();
                spring.set(way);
            }
            self.show();
            if rests {
                self.arrive();
                glib::ControlFlow::Break
            } else {
                glib::ControlFlow::Continue
            }
        }

        fn jump(&self) {
            for spring in [&self.spread, &self.beside, &self.moved] {
                let mut way = spring.get();
                way.jump(way.target());
                spring.set(way);
            }
            self.show();
            self.arrive();
        }

        /// From here on the list scrolls as the user wants.
        fn arrive(&self) {
            self.anchor.set(None);
            self.follow_focus(true);
        }

        /// Whether the list scrolls to what has the focus, and shows how far it is scrolled.
        fn follow_focus(&self, follows: bool) {
            let bar = if follows {
                gtk::PolicyType::Automatic
            } else {
                gtk::PolicyType::External
            };
            self.area.set_policy(gtk::PolicyType::External, bar);
            let view = self.area.child().and_downcast::<gtk::Viewport>();
            if let Some(view) = view {
                view.set_scroll_to_focus(follows);
            }
        }

        /// Shows everything where it is now.
        #[expect(clippy::cast_possible_truncation, reason = "a height in pixels")]
        fn show(&self) {
            let Some(groups) = self.groups.get() else {
                return;
            };
            let spread = self.spread.get().value().clamp(0.0, 1.0);
            let place = self.area.vadjustment();
            let mut least = place.value() + place.page_size();
            if let Some(anchor) = self.anchor.get() {
                let places = groups.places();
                let value = (places.head(anchor.group, spread) - anchor.at(spread)).max(0.0);
                least = value + place.page_size();
                // Both at once: with the old height, the new place might not exist yet.
                place.configure(
                    value,
                    0.0,
                    places.whole(spread).max(least),
                    place.step_increment(),
                    place.page_increment(),
                    place.page_size(),
                );
            }
            groups.show_at(spread, self.moved.get().value(), least as i32);
            self.obj().queue_resize();
        }

        /// Tells the parts, the stylesheet and screen readers what it is now.
        fn tell(&self) {
            let (narrow, open) = (self.narrow.get(), self.open.get());
            let over = narrow && open;
            if over {
                self.panel.add_css_class("over");
            } else {
                self.panel.remove_css_class("over");
            }
            self.shade.set_can_target(over);
            if let Some(page) = self.page.get() {
                page.set_can_focus(!over);
            }
            if let Some(search) = self.search.get() {
                search.set_closed(narrow && !open);
            }
            for (_, row) in self.groups.get().into_iter().flat_map(Groups::pages) {
                row.set_focusable(open || !narrow);
            }
            for heading in self.groups.get().into_iter().flat_map(Groups::headings) {
                // Beside the page, the headings have nothing to open.
                heading.set_can_target(narrow);
                heading.set_focusable(narrow);
                heading.set_has_tooltip(narrow && !open);
                heading.update_state(&[gtk::accessible::State::Expanded(Some(open || !narrow))]);
            }
        }

        /// Whether the list is on its way.
        pub fn is_moving(&self) -> bool {
            self.ticker.is_running()
        }

        pub fn has_focus_inside(&self) -> bool {
            self.panel
                .state_flags()
                .contains(gtk::StateFlags::FOCUS_WITHIN)
        }

        /// The keys: the arrows go through what can be reached, and Escape goes back.
        pub fn listen(&self) {
            let keys = gtk::EventControllerKey::new();
            keys.set_propagation_phase(gtk::PropagationPhase::Capture);
            keys.connect_key_pressed(glib::clone!(
                #[weak(rename_to = sidebar)]
                self.obj(),
                #[upgrade_or]
                glib::Propagation::Proceed,
                move |_, key, _, _| {
                    if key != gdk::Key::Escape || !sidebar.is_open() {
                        return glib::Propagation::Proceed;
                    }
                    let entry = sidebar.search().entry().clone();
                    if entry.text().is_empty() {
                        sidebar.close();
                    } else {
                        entry.set_text("");
                    }
                    glib::Propagation::Stop
                }
            ));
            self.obj().add_controller(keys);
            let arrows = gtk::EventControllerKey::new();
            arrows.connect_key_pressed(glib::clone!(
                #[weak(rename_to = sidebar)]
                self.obj(),
                #[upgrade_or]
                glib::Propagation::Proceed,
                move |_, key, _, _| {
                    let down = match key {
                        gdk::Key::Down | gdk::Key::KP_Down => true,
                        gdk::Key::Up | gdk::Key::KP_Up => false,
                        _ => return glib::Propagation::Proceed,
                    };
                    let imp = sidebar.imp();
                    if imp.groups.get().is_some_and(|groups| groups.step(down)) {
                        return glib::Propagation::Stop;
                    }
                    // From the field into the list, and from its first row back.
                    imp.panel.child_focus(if down {
                        gtk::DirectionType::TabForward
                    } else {
                        gtk::DirectionType::TabBackward
                    });
                    glib::Propagation::Stop
                }
            ));
            self.panel.add_controller(arrows);
        }
    }
}

glib::wrapper! {
    /// The sidebar and the page beside it.
    ///
    /// In CSS it is `st-sidebar`. Its list is `.st-sidebar`, with `.over` while it lies over the page
    /// and `.st-shade` over the rest of it.
    pub struct Sidebar(ObjectSubclass<imp::Sidebar>)
        @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl Sidebar {
    /// `groups` beside `page`. `search` is above them, and `found` takes their place while there is a
    /// text in it. Where the whole is narrower than `least` pixels, only the icons of the groups
    /// stay.
    pub fn new(
        groups: &[Group<'_>],
        search: &Search,
        found: &impl IsA<gtk::Widget>,
        page: &impl IsA<gtk::Widget>,
        least: i32,
    ) -> Self {
        let sidebar: Self = glib::Object::new();
        let imp = sidebar.imp();
        imp.least.set(least);
        let list = Groups::new(groups);
        let scrolls = |area: &gtk::ScrolledWindow, child: &gtk::Widget| {
            // On its way it is narrower than what is in it, which is cut off then.
            area.set_policy(gtk::PolicyType::External, gtk::PolicyType::Automatic);
            area.set_vexpand(true);
            area.set_child(Some(child));
        };
        scrolls(&imp.area, list.upcast_ref());
        let results = gtk::ScrolledWindow::new();
        scrolls(&results, found.upcast_ref());
        imp.lists
            .set_transition_type(gtk::StackTransitionType::Crossfade);
        imp.lists
            .set_transition_duration(crate::motion::milliseconds(crate::motion::STATE));
        imp.lists.add_child(&imp.area);
        imp.lists.add_child(&results);
        imp.panel.add_css_class("st-sidebar");
        imp.panel.set_overflow(gtk::Overflow::Hidden);
        search.set_given();
        imp.panel.append(search);
        imp.panel.append(&imp.lists);
        imp.shade.add_css_class("st-shade");
        page.set_parent(&sidebar);
        imp.shade.set_parent(&sidebar);
        imp.panel.set_parent(&sidebar);
        imp.page.get_or_init(|| page.clone().upcast());
        imp.search.get_or_init(|| search.clone());
        imp.groups.get_or_init(|| list.clone());
        sidebar.listen_to(&list, search, &results);
        for (group, heading) in groups.iter().zip(list.headings()) {
            crate::tip::tip(heading, group.name, &[]);
        }
        list.mark(None);
        imp.go(0);
        imp.listen();
        sidebar
    }

    fn listen_to(&self, list: &Groups, search: &Search, results: &gtk::ScrolledWindow) {
        let imp = self.imp();
        for (index, heading) in list.headings().enumerate() {
            heading.connect_clicked(glib::clone!(
                #[weak(rename_to = sidebar)]
                self,
                move |_| {
                    // The heading is where the icon was: a second click goes back.
                    if sidebar.is_open() {
                        sidebar.close();
                    } else {
                        sidebar.open(index);
                    }
                }
            ));
        }
        for (place, row) in list.pages() {
            row.connect_clicked(glib::clone!(
                #[weak(rename_to = sidebar)]
                self,
                move |_| {
                    sidebar.pick(place.0, place.1);
                    sidebar.leave_to_page();
                }
            ));
        }
        search.glass().connect_clicked(glib::clone!(
            #[weak(rename_to = sidebar)]
            self,
            move |_| sidebar.search_now()
        ));
        search.entry().connect_changed(glib::clone!(
            #[weak(rename_to = sidebar)]
            self,
            #[weak]
            results,
            move |entry| {
                let imp = sidebar.imp();
                if entry.text().trim().is_empty() {
                    imp.lists.set_visible_child(&imp.area);
                    return;
                }
                imp.lists.set_visible_child(&results);
                // It can get the text of keys that were pressed on the page.
                if imp.narrow.get() && !imp.open.get() {
                    sidebar.search_now();
                }
            }
        ));
        let click = gtk::GestureClick::new();
        click.connect_released(glib::clone!(
            #[weak(rename_to = sidebar)]
            self,
            move |_, _, _, _| sidebar.close()
        ));
        imp.shade.add_controller(click);
    }

    fn list(&self) -> Option<&Groups> {
        self.imp().groups.get()
    }

    /// What screen readers call the list.
    pub fn set_name(&self, name: &str) {
        self.imp()
            .panel
            .update_property(&[gtk::accessible::Property::Label(name)]);
    }

    /// Asks `needs` how wide the page has to be at least to have the list beside it, for a page that
    /// can get narrower than what is on it.
    pub fn set_page_needs(&self, needs: impl Fn() -> i32 + 'static) {
        self.imp().needs.replace(Some(Box::new(needs)));
        self.queue_resize();
    }

    /// Changes the width of the whole below which only the icons stay.
    pub fn set_least(&self, least: i32) {
        self.imp().least.set(least);
        self.queue_resize();
    }

    /// The search field at its top.
    pub fn search(&self) -> Search {
        self.imp().search.get().cloned().unwrap_or_default()
    }

    /// Whether only the icons of the groups stay, because the whole is too narrow for more.
    pub fn is_narrow(&self) -> bool {
        self.imp().narrow.get()
    }

    /// Whether the list lies over the page.
    pub fn is_open(&self) -> bool {
        self.imp().open.get()
    }

    /// Whether the list is on its way.
    pub fn is_moving(&self) -> bool {
        self.imp().is_moving()
    }

    /// Spreads the icons out into the list, around the one at `group`. Beside the page the list is
    /// always there.
    pub fn open(&self, group: usize) {
        let imp = self.imp();
        if !imp.narrow.get() || imp.open.replace(true) {
            return;
        }
        let focus = self.root().and_then(|root| root.focus());
        let focus = focus.filter(|focus| !focus.is_ancestor(&imp.panel));
        imp.came_from.set(focus.as_ref());
        imp.from.set(group);
        imp.go(group);
    }

    /// Goes back to the icons. The focus goes back to where it came from.
    pub fn close(&self) {
        let imp = self.imp();
        if !imp.open.replace(false) {
            return;
        }
        let had_focus = imp.has_focus_inside();
        imp.go(imp.from.get());
        self.search().entry().set_text("");
        if !had_focus {
            return;
        }
        let before = imp.came_from.upgrade();
        if !before.is_some_and(|before| before.is_mapped() && before.grab_focus()) {
            if let Some(heading) = self.list().and_then(|list| list.heading(imp.from.get())) {
                heading.grab_focus();
            }
        }
    }

    /// Goes back to the icons, and on to the page, which has the focus then.
    pub fn leave_to_page(&self) {
        let imp = self.imp();
        if !imp.open.replace(false) {
            return;
        }
        // The highlight goes to the icon of the group of the page.
        imp.go(imp.group());
        self.search().entry().set_text("");
        self.focus_page();
    }

    fn focus_page(&self) {
        if let Some(page) = self.imp().page.get() {
            page.child_focus(gtk::DirectionType::TabForward);
        }
    }

    /// Opens the list for a search: the glass becomes the field, which has the focus.
    pub fn search_now(&self) {
        self.open(0);
        let entry = self.search().entry().clone();
        let has_focus = entry.state_flags().contains(gtk::StateFlags::FOCUS_WITHIN);
        if !has_focus {
            entry.grab_focus();
            // Behind what is there already, which isn't replaced by the next key.
            entry.set_position(-1);
        }
    }

    /// Gives the focus to the page that is marked, or to the icon of its group while only those are
    /// there.
    pub fn focus_marked(&self) -> bool {
        self.list().is_some_and(Groups::focus_picked)
    }

    /// The group of the page that is marked, and its place in it.
    pub fn marked(&self) -> Option<(usize, usize)> {
        self.list().and_then(Groups::picked)
    }

    /// Marks the page at a place in a group, without telling anyone, or none.
    pub fn mark(&self, page: Option<(usize, usize)>) {
        let Some(list) = self.list().filter(|list| list.picked() != page) else {
            return;
        };
        list.mark(page);
        self.imp().follow_mark();
    }

    /// Marks the page at `page` of the group at `group` and tells who listens. Whoever leads to a
    /// page from what was found calls [`Sidebar::leave_to_page`] after it.
    pub fn pick(&self, group: usize, page: usize) {
        self.mark(Some((group, page)));
        if let (Ok(group), Ok(page)) = (u32::try_from(group), u32::try_from(page)) {
            self.emit_by_name::<()>("picked", &[&group, &page]);
        }
    }

    /// Calls `picked` with the group and the place in it of a page that is to be shown.
    pub fn connect_picked(
        &self,
        picked: impl Fn(&Self, usize, usize) + 'static,
    ) -> glib::SignalHandlerId {
        self.connect_closure(
            "picked",
            false,
            glib::closure_local!(move |sidebar: &Self, group: u32, page: u32| {
                picked(sidebar, group as usize, page as usize);
            }),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::Anchor;

    fn is(found: f64, expected: f64) {
        assert!((found - expected).abs() < 1e-9, "{found}, not {expected}");
    }

    #[test]
    fn what_was_clicked_stays_under_the_pointer() {
        let anchor = Anchor::opening(2, 72.0, 150.0, 600.0);
        for part in [0.0, 0.3, 0.7, 1.0] {
            is(anchor.at(part), 72.0);
        }
    }

    #[test]
    fn a_group_near_the_end_goes_up_until_its_pages_show() {
        let anchor = Anchor::opening(5, 250.0, 200.0, 400.0);
        is(anchor.at(0.0), 250.0);
        is(anchor.at(1.0), 200.0);
        is(Anchor::opening(5, 250.0, 900.0, 400.0).at(1.0), 0.0);
    }

    #[test]
    fn on_the_way_back_nothing_jumps() {
        for part in [0.3, 0.6, 1.0] {
            let anchor = Anchor::closing(1, 120.0, 36.0, part);
            is(anchor.at(part), 120.0);
            is(anchor.at(0.0), 36.0);
        }
    }
}
