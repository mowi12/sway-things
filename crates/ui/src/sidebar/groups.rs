// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The groups of the sidebar on their way between a column of icons and the list of every page. An
//! icon is the start of the heading of its group, so the column spreads out into the list.

use gtk::glib;
use gtk::prelude::*;
use gtk::subclass::prelude::*;

/// Between two icons, and between two groups once their pages are there, in pixels.
const GAPS: (i32, i32) = (4, 10);

/// `part` of the way from `from` to `to`.
pub(super) fn between(from: f64, to: f64, part: f64) -> f64 {
    from + (to - from) * part
}

/// The places of the headings from the top: each in the column of icons, and in the list.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(super) struct Places {
    heads: Vec<(i32, i32)>,
    ends: (i32, i32),
}

impl Places {
    /// Of groups with so many pages each, whose headings are `head` high and their pages `row`.
    fn new(head: i32, row: i32, pages: impl Iterator<Item = usize>) -> Self {
        let mut heads = Vec::new();
        let (mut closed, mut open) = (0, 0);
        for pages in pages {
            heads.push((closed, open));
            closed += head + GAPS.0;
            open += head + row * i32::try_from(pages).unwrap_or(0) + GAPS.1;
        }
        let ends = ((closed - GAPS.0).max(0), (open - GAPS.1).max(0));
        Self { heads, ends }
    }

    fn at((closed, open): (i32, i32), part: f64) -> f64 {
        between(f64::from(closed), f64::from(open), part).round()
    }

    /// Where the heading at `index` is, `part` of the way to the list.
    pub(super) fn head(&self, index: usize, part: f64) -> f64 {
        Self::at(self.heads.get(index).copied().unwrap_or_default(), part)
    }

    /// Where the pages of the group at `index` end.
    fn end(&self, index: usize, part: f64) -> f64 {
        let next = self.heads.get(index + 1).copied();
        Self::at(next.unwrap_or(self.ends), part)
    }

    /// How high all of it is.
    pub(super) fn whole(&self, part: f64) -> f64 {
        Self::at(self.ends, part)
    }
}

mod imp {
    use std::cell::{Cell, OnceCell};

    use gtk::prelude::*;
    use gtk::subclass::prelude::*;
    use gtk::{glib, graphene, gsk};

    use super::{Places, between};
    use crate::sidebar::{INSIDE, NAME};

    /// A heading, whose icon is all that the column shows, and the pages below it.
    #[derive(Debug)]
    pub struct Section {
        pub heading: gtk::Button,
        pub name: gtk::Label,
        pub rows: Vec<gtk::Button>,
    }

    #[derive(Default)]
    pub struct Groups {
        pub sections: OnceCell<Vec<Section>>,
        highlight: OnceCell<gtk::Box>,
        /// 0 for the column of icons, 1 for the list.
        pub open: Cell<f64>,
        /// The page that is shown, if one of them is, the one before it, and how far the highlight
        /// has come.
        pub picked: Cell<Option<(usize, usize)>>,
        pub before: Cell<Option<(usize, usize)>>,
        pub moved: Cell<f64>,
        /// The least height, so that a heading near the end can be scrolled to where it has to be.
        pub least: Cell<i32>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Groups {
        const NAME: &'static str = "StGroups";
        type Type = super::Groups;
        type ParentType = gtk::Widget;

        fn class_init(klass: &mut Self::Class) {
            klass.set_css_name("st-groups");
            klass.set_accessible_role(gtk::AccessibleRole::TabList);
        }
    }

    impl ObjectImpl for Groups {
        fn constructed(&self) {
            self.parent_constructed();
            let highlight = gtk::Box::new(gtk::Orientation::Vertical, 0);
            highlight.add_css_class("st-highlight");
            highlight.set_can_target(false);
            highlight.set_parent(&*self.obj());
            self.highlight.get_or_init(|| highlight);
        }

        fn dispose(&self) {
            while let Some(part) = self.obj().first_child() {
                part.unparent();
            }
        }
    }

    impl WidgetImpl for Groups {
        /// Tab goes to the page that is shown and then on, past the others: the arrow keys are for
        /// them.
        fn focus(&self, direction: gtk::DirectionType) -> bool {
            if !matches!(
                direction,
                gtk::DirectionType::TabForward | gtk::DirectionType::TabBackward
            ) {
                return self.parent_focus(direction);
            }
            let is_inside = self
                .obj()
                .state_flags()
                .contains(gtk::StateFlags::FOCUS_WITHIN);
            !is_inside && self.first().is_some_and(WidgetExt::grab_focus)
        }

        fn measure(&self, orientation: gtk::Orientation, _: i32) -> (i32, i32, i32, i32) {
            if orientation == gtk::Orientation::Horizontal {
                return (self.heights().0.min(INSIDE), INSIDE, -1, -1);
            }
            #[expect(clippy::cast_possible_truncation, reason = "the height in pixels")]
            let high = self.places().whole(self.open.get()) as i32;
            let high = high.max(self.least.get());
            (high, high, -1, -1)
        }

        fn size_allocate(&self, width: i32, _: i32, _: i32) {
            let open = self.open.get();
            let places = self.places();
            let (head, row) = self.heights();
            for (index, section) in self.sections().iter().enumerate() {
                let top = places.head(index, open);
                self.put(&section.heading, width, (0, top), (width, head));
                self.put(&section.name, width, (NAME, top), (INSIDE - NAME, head));
                let mut below = top + f64::from(head);
                for page in &section.rows {
                    page.set_child_visible(open > 0.02);
                    self.put(page, width, (0, below), (INSIDE, row));
                    below += f64::from(row);
                }
            }
            if let (Some(highlight), Some([top, wide, high])) =
                (self.highlight.get(), self.marked(&places))
            {
                #[expect(
                    clippy::cast_possible_truncation,
                    reason = "the size of a row in pixels"
                )]
                let size = (wide.round() as i32, high.round() as i32);
                self.put(highlight, width, (0, top.round()), size);
            }
        }

        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_precision_loss,
            reason = "places in pixels"
        )]
        fn snapshot(&self, snapshot: &gtk::Snapshot) {
            let groups = self.obj();
            let open = self.open.get().clamp(0.0, 1.0);
            if let Some(highlight) = self.highlight.get().filter(|_| self.picked.get().is_some()) {
                groups.snapshot_child(highlight, snapshot);
            }
            let places = self.places();
            let head = f64::from(self.heights().0);
            for (index, section) in self.sections().iter().enumerate() {
                groups.snapshot_child(&section.heading, snapshot);
                if open <= 0.02 {
                    continue;
                }
                snapshot.push_opacity(open);
                groups.snapshot_child(&section.name, snapshot);
                // The pages come out from below their heading.
                let top = places.head(index, open) + head;
                let high = (places.end(index, open) - top).max(0.0);
                let wide = groups.width() as f32;
                snapshot.push_clip(&graphene::Rect::new(0.0, top as f32, wide, high as f32));
                for page in &section.rows {
                    groups.snapshot_child(page, snapshot);
                }
                snapshot.pop();
                snapshot.pop();
            }
        }
    }

    impl Groups {
        /// What can have the focus now, from the top.
        pub fn reachable(&self) -> Vec<&gtk::Button> {
            self.sections()
                .iter()
                .flat_map(|section| std::iter::once(&section.heading).chain(&section.rows))
                .filter(|part| part.is_focusable())
                .collect()
        }

        /// Where the focus goes first: to the page that is shown, or to the icon of its group.
        pub fn first(&self) -> Option<&gtk::Button> {
            let picked = self.picked.get().and_then(|(group, page)| {
                let section = self.sections().get(group)?;
                let row = section.rows.get(page);
                row.filter(|row| row.is_focusable())
                    .or(Some(&section.heading))
            });
            picked
                .filter(|part| part.is_focusable())
                .or_else(|| self.reachable().first().copied())
        }

        pub fn sections(&self) -> &[Section] {
            self.sections.get().map_or(&[], Vec::as_slice)
        }

        /// How high a heading is, and a page.
        pub fn heights(&self) -> (i32, i32) {
            let first = self.sections().first();
            let high = |part: Option<&gtk::Button>| {
                part.map_or(0, |part| part.measure(gtk::Orientation::Vertical, -1).1)
            };
            let row = first.and_then(|section| section.rows.first());
            (high(first.map(|section| &section.heading)), high(row))
        }

        pub(in crate::sidebar) fn places(&self) -> Places {
            let (head, row) = self.heights();
            let pages = self.sections().iter().map(|section| section.rows.len());
            Places::new(head, row, pages)
        }

        /// Puts `part` at `x` and `y`, from the side where the text begins.
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_precision_loss,
            reason = "places in pixels"
        )]
        fn put(
            &self,
            part: &impl IsA<gtk::Widget>,
            width: i32,
            (x, y): (i32, f64),
            size: (i32, i32),
        ) {
            let x = if self.obj().direction() == gtk::TextDirection::Rtl {
                width - x - size.0
            } else {
                x
            };
            let place = graphene::Point::new(x as f32, y as f32);
            let place = gsk::Transform::new().translate(&place);
            part.as_ref().allocate(size.0, size.1, -1, Some(place));
        }

        /// The top, the width and the height of the highlight: around the icon of the group in the
        /// column, around the page in the list.
        fn marked(&self, places: &Places) -> Option<[f64; 3]> {
            let open = self.open.get();
            let (head, row) = self.heights();
            let (head, row) = (f64::from(head), f64::from(row));
            let around = |(group, page): (usize, usize)| {
                let top = places.head(group, open);
                let page = u32::try_from(page).map_or(0.0, f64::from);
                [
                    between(top, top + head + row * page, open),
                    between(head, f64::from(INSIDE), open),
                    between(head, row, open),
                ]
            };
            let now = around(self.picked.get()?);
            let before = self.before.get().map_or(now, around);
            let moved = self.moved.get();
            Some(std::array::from_fn(|index| {
                between(before[index], now[index], moved)
            }))
        }
    }
}

glib::wrapper! {
    /// The groups. In CSS they are `st-groups` with `.st-group`, `.st-group-name` and `.st-page`.
    pub struct Groups(ObjectSubclass<imp::Groups>)
        @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl Groups {
    pub(super) fn new(all: &[super::Group<'_>]) -> Self {
        let groups: Self = glib::Object::new();
        let sections = all.iter().map(|group| {
            let rows = group.pages.iter().map(|page| {
                let name = gtk::Label::builder()
                    .label(*page)
                    .xalign(0.0)
                    .ellipsize(gtk::pango::EllipsizeMode::End)
                    .build();
                let row = gtk::Button::builder()
                    .child(&name)
                    .accessible_role(gtk::AccessibleRole::Tab)
                    .build();
                row.add_css_class("st-page");
                row.set_parent(&groups);
                row
            });
            let rows = rows.collect();
            let icon = gtk::Image::from_icon_name(group.icon);
            icon.set_halign(gtk::Align::Start);
            let heading = gtk::Button::builder().child(&icon).build();
            heading.add_css_class("st-group");
            heading.update_property(&[gtk::accessible::Property::Label(group.name)]);
            heading.set_parent(&groups);
            let name = gtk::Label::builder()
                .label(group.name)
                .xalign(0.0)
                .ellipsize(gtk::pango::EllipsizeMode::End)
                .can_target(false)
                // The button says it.
                .accessible_role(gtk::AccessibleRole::Presentation)
                .build();
            name.add_css_class("st-group-name");
            name.set_parent(&groups);
            imp::Section {
                heading,
                name,
                rows,
            }
        });
        let sections = sections.collect();
        groups.imp().sections.get_or_init(|| sections);
        groups
    }

    pub(super) fn headings(&self) -> impl Iterator<Item = &gtk::Button> {
        self.imp().sections().iter().map(|section| &section.heading)
    }

    pub(super) fn heading(&self, group: usize) -> Option<&gtk::Button> {
        self.headings().nth(group)
    }

    /// Every page with its group and its place in it.
    pub(super) fn pages(&self) -> impl Iterator<Item = ((usize, usize), &gtk::Button)> {
        let sections = self.imp().sections().iter().enumerate();
        sections.flat_map(|(group, section)| {
            let rows = section.rows.iter().enumerate();
            rows.map(move |(page, row)| ((group, page), row))
        })
    }

    pub(super) fn picked(&self) -> Option<(usize, usize)> {
        self.imp().picked.get()
    }

    /// Gives the focus to the page that is shown, or to the icon of its group.
    pub(super) fn focus_picked(&self) -> bool {
        self.imp().first().is_some_and(WidgetExt::grab_focus)
    }

    /// Moves the focus to the next part, or the one before. False at the end, and with the focus
    /// elsewhere.
    pub(super) fn step(&self, down: bool) -> bool {
        let parts = self.imp().reachable();
        let Some(at) = parts.iter().position(|part| part.is_focus()) else {
            return false;
        };
        let next = if down {
            Some(at + 1)
        } else {
            at.checked_sub(1)
        };
        next.and_then(|next| parts.get(next))
            .is_some_and(|part| part.grab_focus())
    }

    /// Marks a page, or none. The highlight is still at the one before.
    pub(super) fn mark(&self, page: Option<(usize, usize)>) {
        let imp = self.imp();
        imp.before.set(imp.picked.replace(page));
        imp.moved.set(0.0);
        for (place, row) in self.pages() {
            let is_picked = Some(place) == page;
            if is_picked {
                row.add_css_class("st-picked");
            } else {
                row.remove_css_class("st-picked");
            }
            row.update_state(&[gtk::accessible::State::Selected(Some(is_picked))]);
        }
        self.queue_allocate();
    }

    pub(super) fn places(&self) -> Places {
        self.imp().places()
    }

    /// How high the group at `group` is once its pages are there.
    pub(super) fn height_of(&self, group: usize) -> f64 {
        let places = self.places();
        places.end(group, 1.0) - places.head(group, 1.0)
    }

    /// Shows it `open` of the way to the list, with the highlight `moved` of its way, at least
    /// `least` pixels high.
    pub(super) fn show_at(&self, open: f64, moved: f64, least: i32) {
        let imp = self.imp();
        imp.open.set(open);
        imp.moved.set(moved);
        imp.least.set(least);
        self.queue_resize();
    }
}

#[cfg(test)]
mod tests {
    use super::Places;

    fn is(found: f64, expected: f64) {
        assert!((found - expected).abs() < 1e-9, "{found}, not {expected}");
    }

    #[test]
    fn icons_stand_close_and_headings_leave_room_for_their_pages() {
        let places = Places::new(32, 30, [2, 3, 1].into_iter());
        is(places.head(1, 0.0), 36.0);
        is(places.head(2, 0.0), 72.0);
        is(places.whole(0.0), 104.0);
        is(places.head(1, 1.0), 102.0);
        is(places.head(2, 1.0), 234.0);
        is(places.whole(1.0), 296.0);
        is(places.end(1, 1.0), 234.0);
        is(places.end(2, 1.0), 296.0);
    }

    #[test]
    fn a_heading_never_goes_up_on_its_way() {
        let places = Places::new(32, 30, [2, 0, 1].into_iter());
        for index in 0..3 {
            for step in 0..20 {
                let (now, next) = (f64::from(step) / 20.0, f64::from(step + 1) / 20.0);
                assert!(places.head(index, next) >= places.head(index, now));
            }
        }
    }

    #[test]
    fn nothing_has_no_height() {
        is(Places::new(32, 30, std::iter::empty()).whole(1.0), 0.0);
    }
}
