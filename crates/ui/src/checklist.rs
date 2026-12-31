// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Some of several, in an order of one's own: those that are picked come first and can be dragged,
//! the others wait below them. A line with a name can divide those that are picked into two parts:
//! what is dragged over it changes its part.

use std::rc::Rc;

use gtk::glib;
use gtk::prelude::*;
use gtk::subclass::prelude::*;

use crate::{Check, Reorder};

mod imp {
    use std::cell::{Cell, OnceCell, RefCell};
    use std::rc::Rc;

    use gtk::glib;
    use gtk::prelude::*;
    use gtk::subclass::prelude::*;

    use crate::{Check, Reorder};

    pub struct Line {
        pub id: String,
        /// None of the line that divides the others.
        pub check: Option<Check>,
        pub handle: gtk::Image,
        pub row: gtk::Box,
    }

    impl Line {
        /// Whether it is among those with a place: the line that divides them always is.
        pub fn is_picked(&self) -> bool {
            self.check.as_ref().is_none_or(Check::is_active)
        }
    }

    type Changed = Rc<dyn Fn(Vec<String>)>;

    #[derive(Default)]
    pub struct Checklist {
        pub list: Reorder,
        /// The lines in the order they are shown.
        pub lines: RefCell<Vec<Line>>,
        /// What can be picked, with its name, in the order it is offered.
        pub offered: RefCell<Vec<(String, String)>>,
        /// The id of the line that divides what is picked, if there is one.
        pub divider: OnceCell<String>,
        /// Whether what is picked is only shown, so nobody hears of it.
        pub showing: Cell<bool>,
        pub changed: RefCell<Option<Changed>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Checklist {
        const NAME: &'static str = "StChecklist";
        type Type = super::Checklist;
        type ParentType = gtk::Widget;

        fn class_init(klass: &mut Self::Class) {
            klass.set_css_name("st-checklist");
            klass.set_layout_manager_type::<gtk::BinLayout>();
        }
    }

    impl ObjectImpl for Checklist {
        fn constructed(&self) {
            self.parent_constructed();
            self.list.set_parent(&*self.obj());
        }

        fn dispose(&self) {
            self.list.unparent();
        }
    }

    impl WidgetImpl for Checklist {}
}

glib::wrapper! {
    /// The list. In CSS it is `st-checklist` with an `st-reorder` in it.
    pub struct Checklist(ObjectSubclass<imp::Checklist>)
        @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl Checklist {
    /// A list of what is `offered`, each with its id and its name. None of it is picked.
    pub fn new(offered: &[(String, String)]) -> Self {
        let whole: Self = glib::Object::new();
        whole.imp().offered.replace(offered.to_vec());
        whole.imp().list.connect_moved(glib::clone!(
            #[weak]
            whole,
            move |from, to| {
                {
                    let mut lines = whole.imp().lines.borrow_mut();
                    let line = lines.remove(from);
                    lines.insert(to, line);
                }
                whole.tell();
            }
        ));
        whole.show(&[]);
        whole
    }

    /// Like [`Checklist::new`], with a line that is told apart by the id `divider`. It is one of what
    /// is shown as picked, with the name that is written on it, and one of the ids that
    /// [`Checklist::connect_changed`] tells: those before it are above the line.
    pub fn divided(offered: &[(String, String)], divider: &str) -> Self {
        let whole = Self::new(offered);
        // The cell is empty: this is the only place that fills it.
        whole.imp().divider.get_or_init(|| divider.to_owned());
        whole
    }

    /// Shows that `picked` is picked, in its order, without telling anybody. Each has its id and its
    /// name, as something can be picked that isn't offered.
    pub fn show(&self, picked: &[(String, String)]) {
        let imp = self.imp();
        if imp.list.is_carrying() {
            return;
        }
        let is_picked = |id: &str| picked.iter().any(|(one, _)| one == id);
        let offered = imp.offered.borrow().clone();
        let others = offered.iter().filter(|(id, _)| !is_picked(id));
        let wanted: Vec<&(String, String)> = picked.iter().chain(others).collect();
        imp.showing.set(true);
        let is_gone = |id: &str| !wanted.iter().any(|(one, _)| one == id);
        imp.lines.borrow_mut().retain(|line| {
            let goes = is_gone(&line.id);
            if goes {
                imp.list.remove(&line.row);
            }
            !goes
        });
        for (id, name) in &wanted {
            if !imp.lines.borrow().iter().any(|line| line.id == *id) {
                let line = self.line(id, name);
                imp.list.append(&line.row, &line.handle);
                imp.lines.borrow_mut().push(line);
            }
        }
        for line in imp.lines.borrow().iter() {
            if let Some(check) = &line.check {
                check.set_active(is_picked(&line.id));
            }
        }
        imp.showing.set(false);
        self.arrange(|id| wanted.iter().position(|(one, _)| one == id));
    }

    /// The ids of what is picked, in its order.
    pub fn picked(&self) -> Vec<String> {
        let lines = self.imp().lines.borrow();
        let picked = lines.iter().filter(|line| line.is_picked());
        picked.map(|line| line.id.clone()).collect()
    }

    /// Calls `changed` with the ids of what is picked, in its order, once the user changed that.
    pub fn connect_changed(&self, changed: impl Fn(Vec<String>) + 'static) {
        let changed: Rc<dyn Fn(Vec<String>)> = Rc::new(changed);
        self.imp().changed.replace(Some(changed));
    }

    /// The rows with their drag handles and check boxes. Alt and an arrow key move one.
    pub fn list(&self) -> &Reorder {
        &self.imp().list
    }

    /// The check box of `id`.
    pub fn check(&self, id: &str) -> Option<Check> {
        let lines = self.imp().lines.borrow();
        let line = lines.iter().find(|line| line.id == id);
        line.and_then(|line| line.check.clone())
    }

    fn line(&self, id: &str, name: &str) -> imp::Line {
        let handle = gtk::Image::from_icon_name("list-drag-handle-symbolic");
        handle.add_css_class("st-dim");
        handle.set_accessible_role(gtk::AccessibleRole::Presentation);
        if self
            .imp()
            .divider
            .get()
            .is_some_and(|divider| divider == id)
        {
            return divider(id, name, handle);
        }
        let check = Check::new(name);
        check.set_hexpand(true);
        check.connect_toggled(glib::clone!(
            #[weak(rename_to = whole)]
            self,
            #[to_owned]
            id,
            move |_| {
                if !whole.imp().showing.get() {
                    whole.toggled(&id);
                }
            }
        ));
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 10);
        row.append(&handle);
        row.append(&check);
        imp::Line {
            id: id.to_owned(),
            check: Some(check),
            handle,
            row,
        }
    }

    /// `id` goes to the end of what is picked, or back to its place among the others.
    fn toggled(&self, id: &str) {
        self.imp().list.finish();
        let picked = self.picked();
        let mut order: Vec<String> = picked.iter().filter(|one| *one != id).cloned().collect();
        if picked.iter().any(|one| one == id) {
            order.push(id.to_owned());
        }
        let count = order.len();
        let offered = self.imp().offered.borrow().clone();
        self.arrange(|one| {
            let first = order.iter().position(|picked| picked == one);
            let among = || offered.iter().position(|(id, _)| id == one);
            first.or_else(|| Some(count + among()?))
        });
        self.tell();
    }

    /// Puts the lines in the order of their `place`, those without one last.
    fn arrange(&self, place: impl Fn(&str) -> Option<usize>) {
        let imp = self.imp();
        let mut lines = imp.lines.borrow_mut();
        lines.sort_by_key(|line| place(&line.id).unwrap_or(usize::MAX));
        let rows: Vec<gtk::Widget> = lines.iter().map(|line| line.row.clone().upcast()).collect();
        let mut count = 0;
        for line in lines.iter() {
            let is_picked = line.is_picked();
            count += usize::from(is_picked);
            // It keeps its room, so the check boxes stay in line.
            line.handle.set_opacity(if is_picked { 1.0 } else { 0.0 });
        }
        drop(lines);
        imp.list.arrange(&rows);
        imp.list.set_movable(count);
    }

    fn tell(&self) {
        let changed = self.imp().changed.borrow().clone();
        if let Some(changed) = changed {
            changed(self.picked());
        }
    }
}

/// The line that divides the others: `name`, and a line beside it. It isn't dragged itself, so its
/// `handle` stays out of sight.
fn divider(id: &str, name: &str, handle: gtk::Image) -> imp::Line {
    let label = gtk::Label::new(Some(name));
    label.add_css_class("st-dim");
    let rule = gtk::Separator::new(gtk::Orientation::Horizontal);
    rule.set_hexpand(true);
    rule.set_valign(gtk::Align::Center);
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 10);
    row.add_css_class("divider");
    handle.set_visible(false);
    row.append(&handle);
    row.append(&label);
    row.append(&rule);
    imp::Line {
        id: id.to_owned(),
        check: None,
        handle,
        row,
    }
}
