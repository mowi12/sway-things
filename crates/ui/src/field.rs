// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! What everything to type in has in common: once it has the focus, its outline closes around it,
//! and opens again when Enter takes what was typed.
//! GTK's own fields do the work, this only draws the line over them.

use gtk::glib;
use gtk::prelude::*;
use gtk::subclass::prelude::*;

/// Which corners of a field are as round as those of a control. The others touch a button that
/// belongs to it, and are nearly square.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Corners {
    /// All of them.
    #[default]
    All,
    /// Those on the left.
    Left,
}

mod imp {
    use std::cell::{Cell, RefCell};

    use gtk::prelude::*;
    use gtk::subclass::prelude::*;
    use gtk::{glib, gsk};

    use super::Corners;
    use crate::motion::{self, Spring, Ticker};
    use crate::outline::{Line, close_around};
    use crate::taken;

    /// How far around a field that is wrong the line goes, so that its red edge can be seen too.
    const AROUND: f32 = 4.0;

    pub struct Field {
        pub child: RefCell<Option<gtk::Widget>>,
        pub corners: Cell<Corners>,
        /// Whether the line shows without the focus.
        pub held: Cell<bool>,
        /// Whether Enter took what was typed.
        pub taken: Cell<bool>,
        line: Line,
        /// 1 while it has the focus, and while the line is around the red edge.
        focus: Cell<Spring>,
        around: Cell<Spring>,
        ticker: Ticker,
    }

    impl Default for Field {
        fn default() -> Self {
            Self {
                child: RefCell::default(),
                corners: Cell::default(),
                held: Cell::default(),
                taken: Cell::default(),
                line: Line::default(),
                focus: Cell::new(Spring::new(0.0, motion::MOVE)),
                around: Cell::new(Spring::new(0.0, motion::STATE)),
                ticker: Ticker::default(),
            }
        }
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Field {
        const NAME: &'static str = "StField";
        type Type = super::Field;
        type ParentType = gtk::Widget;

        fn class_init(klass: &mut Self::Class) {
            klass.set_css_name("st-field");
        }
    }

    impl ObjectImpl for Field {
        fn constructed(&self) {
            self.parent_constructed();
            let field = self.obj();
            self.line.set_parent(&*field);
            field.connect_state_flags_changed(|field, before| {
                let changed = field.state_flags() ^ before;
                if changed.contains(gtk::StateFlags::FOCUS_WITHIN) {
                    field.set_taken(false);
                    field.imp().follow();
                }
            });
            taken::follow(
                &*field,
                glib::clone!(
                    #[weak]
                    field,
                    move |taken| field.set_taken(taken)
                ),
            );
        }

        fn dispose(&self) {
            self.line.unparent();
            if let Some(child) = self.child.take() {
                child.unparent();
            }
        }
    }

    impl WidgetImpl for Field {
        fn request_mode(&self) -> gtk::SizeRequestMode {
            let child = self.child.borrow();
            child
                .as_ref()
                .map_or(gtk::SizeRequestMode::ConstantSize, WidgetExt::request_mode)
        }

        fn compute_expand(&self, hexpand: &mut bool, vexpand: &mut bool) {
            if let Some(child) = self.child.borrow().as_ref() {
                *hexpand = child.compute_expand(gtk::Orientation::Horizontal);
                *vexpand = child.compute_expand(gtk::Orientation::Vertical);
            }
        }

        fn measure(&self, orientation: gtk::Orientation, for_size: i32) -> (i32, i32, i32, i32) {
            let child = self.child.borrow();
            child
                .as_ref()
                .map_or((0, 0, -1, -1), |child| child.measure(orientation, for_size))
        }

        fn size_allocate(&self, width: i32, height: i32, baseline: i32) {
            self.line.allocate();
            if let Some(child) = self.child.borrow().as_ref() {
                child.allocate(width, height, baseline, None::<gsk::Transform>);
            }
        }

        #[expect(clippy::cast_possible_truncation, reason = "a part of an outline")]
        fn snapshot(&self, snapshot: &gtk::Snapshot) {
            let field = self.obj();
            let child = self.child.borrow();
            let Some(child) = child.as_ref() else {
                return;
            };
            field.snapshot_child(child, snapshot);
            let Some(area) = child.compute_bounds(&*field) else {
                return;
            };
            let out = self.around.get().value().clamp(0.0, 1.0) as f32 * AROUND;
            let (round, small) = self.line.radii();
            let radii = match self.corners.get() {
                Corners::All => [round; 4],
                Corners::Left => [round, small, small, round],
            };
            let part = self.focus.get().value().clamp(0.0, 1.0) as f32;
            close_around(
                snapshot,
                &area.inset_r(-out, -out),
                radii.map(|radius| radius + out),
                part,
                &self.line.color(),
            );
        }

        fn unmap(&self) {
            for way in [&self.focus, &self.around] {
                let mut spring = way.get();
                spring.jump(spring.target());
                way.set(spring);
            }
            self.parent_unmap();
        }

        fn grab_focus(&self) -> bool {
            let child = self.child.borrow().clone();
            child.is_some_and(|child| child.grab_focus())
        }
    }

    impl Field {
        /// Follows the focus, and whether what is typed is wrong.
        pub fn follow(&self) {
            let field = self.obj();
            let has_focus = field.state_flags().contains(gtk::StateFlags::FOCUS_WITHIN);
            let child = self.child.borrow();
            let is_wrong = child
                .as_ref()
                .is_some_and(|child| child.has_css_class("error"));
            // What is wrong has to be typed again.
            let taken = self.taken.get() && !is_wrong;
            taken::mark(&*field, taken);
            let moves = field.is_mapped() && motion::enabled(&*field);
            for (way, on) in [
                (&self.focus, (has_focus && !taken) || self.held.get()),
                (&self.around, is_wrong),
            ] {
                let target = if on { 1.0 } else { 0.0 };
                let mut spring = way.get();
                if moves {
                    spring.aim(target);
                } else {
                    spring.jump(target);
                }
                way.set(spring);
            }
            field.queue_draw();
            if !moves {
                return;
            }
            self.ticker.run(&*field, |field, passed| {
                let imp = field.imp();
                let mut rests = true;
                for way in [&imp.focus, &imp.around] {
                    let mut spring = way.get();
                    spring.step(passed);
                    rests &= spring.at_rest();
                    way.set(spring);
                }
                field.queue_draw();
                if rests {
                    glib::ControlFlow::Break
                } else {
                    glib::ControlFlow::Continue
                }
            });
        }
    }
}

glib::wrapper! {
    /// A field with its outline. In CSS it is `st-field`.
    pub struct Field(ObjectSubclass<imp::Field>)
        @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl Field {
    /// `child`, which can be typed in. While it has the class `error`, the outline goes around its
    /// red edge.
    pub fn new(child: &impl IsA<gtk::Widget>) -> Self {
        Self::with_corners(child, Corners::All)
    }

    /// The same for a field whose `corners` aren't all round.
    pub fn with_corners(child: &impl IsA<gtk::Widget>, corners: Corners) -> Self {
        let field: Self = glib::Object::new();
        let child = child.as_ref();
        let imp = field.imp();
        imp.corners.set(corners);
        child.set_parent(&field);
        child.connect_css_classes_notify(glib::clone!(
            #[weak]
            field,
            move |_| field.imp().follow()
        ));
        imp.child.replace(Some(child.clone()));
        field
    }

    /// What can be typed in.
    pub fn child(&self) -> Option<gtk::Widget> {
        self.imp().child.borrow().clone()
    }

    /// Whether what was typed is taken: the outline and the cursor go until the next key or click.
    pub(crate) fn set_taken(&self, taken: bool) {
        if self.imp().taken.replace(taken) != taken {
            self.imp().follow();
        }
    }

    /// Shows the outline also without the focus, to show what that looks like.
    pub fn hold(&self, held: bool) {
        self.imp().held.set(held);
        self.imp().follow();
    }
}

/// A field for several lines of `buffer`, at least `high` pixels high, which `name` names for
/// screen readers. In CSS its text is `textview.st-lines`.
pub fn lines(buffer: &gtk::TextBuffer, name: &str, high: i32) -> Field {
    let view = gtk::TextView::builder()
        .buffer(buffer)
        .wrap_mode(gtk::WrapMode::WordChar)
        .accepts_tab(false)
        .left_margin(12)
        .right_margin(12)
        .top_margin(8)
        .bottom_margin(8)
        .height_request(high)
        .build();
    view.add_css_class("st-lines");
    view.update_property(&[gtk::accessible::Property::Label(name)]);
    Field::new(&view)
}
