// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! A font picker: every font in its own letters, its style and its size, with a sample.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use gtk::prelude::*;
use gtk::subclass::prelude::*;
use gtk::{glib, pango};

use crate::number::{self, number};
use crate::swap::{Swap, Way};
use crate::{Search, appear, choices};

/// The names of its parts, translated by the caller.
#[derive(Debug, Clone, Copy)]
pub struct Names<'a> {
    /// In the empty search field.
    pub search: &'a str,
    /// Of the cross that clears it.
    pub clear: &'a str,
    /// Of the list of fonts.
    pub fonts: &'a str,
    /// Of the choice between Regular, Bold and the like.
    pub style: &'a str,
    /// Of the field with the size.
    pub size: &'a str,
    /// Of the buttons beside it.
    pub steps: number::Names<'a>,
    /// A sentence that shows the font.
    pub sample: &'a str,
    /// What the list says if no font has such a name.
    pub nothing: &'a str,
}

/// The smallest and the largest size, in points.
const SIZES: (f64, f64) = (6.0, 72.0);

mod imp {
    use std::cell::{Cell, OnceCell, RefCell};

    use gtk::subclass::prelude::*;
    use gtk::{glib, pango};

    use super::Sample;

    pub type Changed = Box<dyn Fn(&pango::FontDescription)>;

    pub struct Parts {
        pub list: gtk::ListView,
        pub selection: gtk::SingleSelection,
        pub styles: gtk::DropDown,
        pub size: gtk::SpinButton,
        pub sample: Sample,
        pub families: Vec<pango::FontFamily>,
    }

    #[derive(Default)]
    pub struct FontPicker {
        pub parts: OnceCell<Parts>,
        pub font: RefCell<pango::FontDescription>,
        /// The styles of the font, in the order of their names in the list.
        pub faces: RefCell<Vec<pango::FontDescription>>,
        /// While it shows a font, its parts report nothing.
        pub shows: Cell<bool>,
        pub changed: RefCell<Vec<Changed>>,
        /// Told when it is shown another font.
        pub shown: RefCell<Vec<Changed>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for FontPicker {
        const NAME: &'static str = "StFontPicker";
        type Type = super::FontPicker;
        type ParentType = gtk::Box;
    }

    impl ObjectImpl for FontPicker {}
    impl WidgetImpl for FontPicker {}
    impl BoxImpl for FontPicker {}
}

glib::wrapper! {
    /// The picker. In CSS it is `.st-font-picker`.
    pub struct FontPicker(ObjectSubclass<imp::FontPicker>)
        @extends gtk::Box, gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget, gtk::Orientable;
}

impl FontPicker {
    /// A picker at `font`, such as `Inter Bold 11`, with all fonts or only those whose letters are
    /// all as wide.
    pub fn new(names: Names, font: &pango::FontDescription, monospace: bool) -> Self {
        let picker: Self = glib::Object::builder()
            .property("orientation", gtk::Orientation::Vertical)
            .build();
        picker.add_css_class("st-font-picker");
        let mut families = picker.pango_context().list_families();
        families.retain(|family| !monospace || family.is_monospace());
        families.sort_by_key(|family| family.name().to_lowercase());

        let search = Search::new(&[names.search], names.clear);
        let (list, selection) = list(&families, search.entry());
        list.update_property(&[gtk::accessible::Property::Label(names.fonts)]);
        let nothing = gtk::Label::new(Some(names.nothing));
        nothing.add_css_class("st-dim");
        let stack = gtk::Stack::new();
        stack.add_child(
            &gtk::ScrolledWindow::builder()
                .hscrollbar_policy(gtk::PolicyType::Never)
                .min_content_height(216)
                .child(&list)
                .build(),
        );
        stack.add_child(&nothing);
        selection.connect_items_changed(glib::clone!(
            #[weak]
            stack,
            #[weak]
            nothing,
            move |selection, _, _, _| {
                let shown = if selection.n_items() == 0 {
                    Some(nothing.upcast::<gtk::Widget>())
                } else {
                    stack.first_child()
                };
                if let Some(shown) = shown {
                    stack.set_visible_child(&shown);
                }
            }
        ));

        let styles = gtk::DropDown::builder().hexpand(true).build();
        choices(&styles);
        styles.update_property(&[gtk::accessible::Property::Label(names.style)]);
        let size = gtk::SpinButton::with_range(SIZES.0, SIZES.1, 1.0);
        size.set_width_chars(3);
        size.update_property(&[gtk::accessible::Property::Label(names.size)]);
        let line = gtk::Box::new(gtk::Orientation::Horizontal, 10);
        line.append(&styles);
        line.append(&number(&size, names.steps));
        let sample = Sample::new(names.sample);
        picker.append(&search);
        picker.append(&stack);
        picker.append(&line);
        picker.append(&sample);

        selection.connect_selected_item_notify(glib::clone!(
            #[weak]
            picker,
            move |_| picker.pick_family()
        ));
        styles.connect_selected_notify(glib::clone!(
            #[weak]
            picker,
            move |styles| {
                let index = usize::try_from(styles.selected()).unwrap_or(usize::MAX);
                let face = picker.imp().faces.borrow().get(index).cloned();
                if let Some(face) = face {
                    picker.change(face);
                }
            }
        ));
        size.connect_value_changed(glib::clone!(
            #[weak]
            picker,
            move |_| {
                let font = picker.font();
                picker.change(font);
            }
        ));
        picker.imp().parts.get_or_init(|| imp::Parts {
            list,
            selection,
            styles,
            size,
            sample,
            families,
        });
        picker.set_font(font);
        picker
    }

    /// The font that is picked, with its size.
    pub fn font(&self) -> pango::FontDescription {
        self.imp().font.borrow().clone()
    }

    /// Shows `font` and tells nobody.
    pub fn set_font(&self, font: &pango::FontDescription) {
        let imp = self.imp();
        let Some(parts) = imp.parts.get() else {
            return;
        };
        let was_showing = imp.shows.replace(true);
        parts
            .size
            .set_value(f64::from(font.size()) / f64::from(pango::SCALE));
        imp.font.replace(font.clone());
        let name = font.family().unwrap_or_default().to_lowercase();
        let place = (0..parts.selection.n_items()).find(|index| {
            name_at(&parts.selection, *index).is_some_and(|at| at.to_lowercase() == name)
        });
        parts
            .selection
            .set_selected(place.unwrap_or(gtk::INVALID_LIST_POSITION));
        self.show_styles();
        self.show_sample();
        imp.shows.set(was_showing);
        for shown in imp.shown.borrow().iter() {
            shown(font);
        }
    }

    /// Scrolls to the font that is picked.
    pub fn reveal(&self) {
        if let Some(parts) = self.imp().parts.get() {
            let place = parts.selection.selected();
            if place != gtk::INVALID_LIST_POSITION {
                parts
                    .list
                    .scroll_to(place, gtk::ListScrollFlags::NONE, None);
            }
        }
    }

    /// Calls `changed` with each font the user picks.
    pub fn connect_changed(&self, changed: impl Fn(&pango::FontDescription) + 'static) {
        self.imp().changed.borrow_mut().push(Box::new(changed));
    }

    fn pick_family(&self) {
        let imp = self.imp();
        let Some(parts) = imp.parts.get().filter(|_| !imp.shows.get()) else {
            return;
        };
        let Some(name) = name_at(&parts.selection, parts.selection.selected()) else {
            return;
        };
        // The same style, if the new font has it.
        let mut font = self.font();
        font.set_family(&name);
        let before = imp.font.replace(font.clone());
        let was_showing = imp.shows.replace(true);
        self.show_styles();
        imp.shows.set(was_showing);
        // Only now it changes, and says so.
        imp.font.replace(before);
        let index = usize::try_from(parts.styles.selected()).unwrap_or(usize::MAX);
        let face = imp.faces.borrow().get(index).cloned();
        self.change(face.unwrap_or(font));
    }

    /// Lists the styles of the font, with the one nearest to it selected.
    fn show_styles(&self) {
        let imp = self.imp();
        let Some(parts) = imp.parts.get() else {
            return;
        };
        let font = self.font();
        let family = font.family().unwrap_or_default();
        let faces: Vec<pango::FontFace> = parts
            .families
            .iter()
            .find(|known| known.name().eq_ignore_ascii_case(&family))
            .map(ListModelExtManual::iter::<pango::FontFace>)
            .map(|faces| faces.filter_map(Result::ok).collect())
            .unwrap_or_default();
        let names: Vec<_> = faces.iter().map(FontFaceExt::face_name).collect();
        let names: Vec<&str> = names.iter().map(glib::GString::as_str).collect();
        let fonts: Vec<_> = faces.iter().map(FontFaceExt::describe).collect();
        let distance = |face: &pango::FontDescription| {
            let weight =
                |font: &pango::FontDescription| glib::translate::IntoGlib::into_glib(font.weight());
            (
                face.style() != font.style(),
                face.stretch() != font.stretch(),
                weight(face).abs_diff(weight(&font)),
            )
        };
        let nearest = (0_u32..)
            .zip(&fonts)
            .min_by_key(|(_, face)| distance(face))
            .map_or(gtk::INVALID_LIST_POSITION, |(index, _)| index);
        imp.faces.replace(fonts);
        parts.styles.set_model(Some(&gtk::StringList::new(&names)));
        parts.styles.set_selected(nearest);
        parts.styles.set_sensitive(names.len() > 1);
    }

    /// Takes the family and the style of `face`, with the size of the field.
    fn change(&self, mut face: pango::FontDescription) {
        let imp = self.imp();
        let Some(parts) = imp.parts.get().filter(|_| !imp.shows.get()) else {
            return;
        };
        #[expect(clippy::cast_possible_truncation, reason = "at most 72 points")]
        let size = (parts.size.value() * f64::from(pango::SCALE)).round() as i32;
        face.set_size(size);
        if *imp.font.borrow() == face {
            return;
        }
        imp.font.replace(face.clone());
        self.show_sample();
        for changed in imp.changed.borrow().iter() {
            changed(&face);
        }
    }

    fn show_sample(&self) {
        if let Some(parts) = self.imp().parts.get() {
            parts.sample.set_font(&self.font());
        }
    }
}

fn in_font(font: &pango::FontDescription) -> pango::AttrList {
    let attributes = pango::AttrList::new();
    attributes.insert(pango::AttrFontDesc::new(font));
    attributes
}

fn name_at(selection: &gtk::SingleSelection, place: u32) -> Option<glib::GString> {
    let item = selection.item(place).and_downcast::<gtk::StringObject>()?;
    Some(item.string())
}

/// Gives the rows their own letters, one after the other and only where they are seen. To load a
/// font takes a few milliseconds, and the list keeps some hundred rows ready.
#[derive(Clone, Default)]
struct OwnLetters {
    waiting: Rc<RefCell<Vec<glib::WeakRef<gtk::Label>>>>,
    running: Rc<Cell<bool>>,
}

impl OwnLetters {
    fn add(&self, label: &gtk::Label) {
        let mut waiting = self.waiting.borrow_mut();
        waiting.retain(|other| other.upgrade().is_some_and(|other| other != *label));
        waiting.push(label.downgrade());
        drop(waiting);
        self.run();
    }

    fn run(&self) {
        if self.running.replace(true) {
            return;
        }
        let letters = self.clone();
        // After the frame is drawn, so that scrolling and typing come first.
        glib::idle_add_local_full(glib::Priority::LOW, move || {
            let next = letters.take_seen();
            if let Some(label) = &next {
                let mut font = pango::FontDescription::new();
                font.set_family(&label.text());
                label.set_attributes(Some(&in_font(&font)));
                return glib::ControlFlow::Continue;
            }
            letters.running.set(false);
            glib::ControlFlow::Break
        });
    }

    /// The first row that is seen and still waits.
    fn take_seen(&self) -> Option<gtk::Label> {
        let mut waiting = self.waiting.borrow_mut();
        let place = waiting
            .iter()
            .position(|label| label.upgrade().is_some_and(|label| is_seen(&label)))?;
        waiting.swap_remove(place).upgrade()
    }
}

/// Whether any of `label` is in the visible part of its list.
fn is_seen(label: &gtk::Label) -> bool {
    let list = label.ancestor(gtk::ListView::static_type());
    let Some(list) = list.filter(|_| label.is_mapped()) else {
        return false;
    };
    #[expect(clippy::cast_precision_loss, reason = "the height of a list in pixels")]
    let high = list.height() as f32;
    label
        .compute_bounds(&list)
        .is_some_and(|bounds| bounds.y() < high && bounds.y() + bounds.height() > 0.0)
}

/// The list of the fonts whose names hold what is typed into `search`.
fn list(
    families: &[pango::FontFamily],
    search: &gtk::SearchEntry,
) -> (gtk::ListView, gtk::SingleSelection) {
    let names: Vec<_> = families.iter().map(FontFamilyExt::name).collect();
    let names: Vec<&str> = names.iter().map(glib::GString::as_str).collect();
    let text = gtk::PropertyExpression::new(
        gtk::StringObject::static_type(),
        gtk::Expression::NONE,
        "string",
    );
    let filter = gtk::StringFilter::builder()
        .expression(&text)
        .ignore_case(true)
        .match_mode(gtk::StringFilterMatchMode::Substring)
        .build();
    search
        .bind_property("text", &filter, "search")
        .sync_create()
        .build();
    let found = gtk::FilterListModel::new(Some(gtk::StringList::new(&names)), Some(filter));
    let selection = gtk::SingleSelection::builder()
        .autoselect(false)
        .can_unselect(true)
        .model(&found)
        .build();
    let rows = gtk::SignalListItemFactory::new();
    rows.connect_setup(|_, item| {
        if let Some(item) = item.downcast_ref::<gtk::ListItem>() {
            let label = gtk::Label::builder()
                .xalign(0.0)
                .ellipsize(pango::EllipsizeMode::End)
                .build();
            item.set_child(Some(&label));
        }
    });
    let own_letters = OwnLetters::default();
    let letters = own_letters.clone();
    rows.connect_bind(move |_, item| {
        let Some(item) = item.downcast_ref::<gtk::ListItem>() else {
            return;
        };
        let name = item.item().and_downcast::<gtk::StringObject>();
        let label = item.child().and_downcast::<gtk::Label>();
        if let (Some(name), Some(label)) = (name, label) {
            label.set_attributes(None);
            label.set_label(&name.string());
            letters.add(&label);
        }
    });
    let list = gtk::ListView::builder()
        .model(&selection)
        .factory(&rows)
        .build();
    list.add_css_class("st-choices");
    list.connect_vadjustment_notify(move |list| {
        if let Some(adjustment) = list.vadjustment() {
            let letters = own_letters.clone();
            adjustment.connect_value_changed(move |_| letters.run());
        }
    });
    (list, selection)
}

mod sample {
    use gtk::prelude::*;
    use gtk::subclass::prelude::*;
    use gtk::{gdk, glib, graphene, gsk};

    /// How much of the end fades out.
    const FADES: f32 = 72.0;

    #[derive(Default)]
    pub struct Sample {
        pub label: gtk::Label,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Sample {
        const NAME: &'static str = "StSample";
        type Type = super::Sample;
        type ParentType = gtk::Widget;

        fn class_init(klass: &mut Self::Class) {
            klass.set_css_name("st-sample");
        }
    }

    impl ObjectImpl for Sample {
        fn constructed(&self) {
            self.parent_constructed();
            self.label.set_parent(&*self.obj());
            self.obj().set_overflow(gtk::Overflow::Hidden);
        }

        fn dispose(&self) {
            self.label.unparent();
        }
    }

    #[expect(clippy::cast_precision_loss, reason = "pixels of a line of text")]
    impl WidgetImpl for Sample {
        fn measure(&self, _: gtk::Orientation, _: i32) -> (i32, i32, i32, i32) {
            // Its size is that of the CSS, whatever the font.
            (0, 0, -1, -1)
        }

        fn size_allocate(&self, width: i32, height: i32, _: i32) {
            let (_, wide, _, _) = self.label.measure(gtk::Orientation::Horizontal, -1);
            let (_, high, _, _) = self.label.measure(gtk::Orientation::Vertical, -1);
            let mirrored = self.obj().direction() == gtk::TextDirection::Rtl;
            let x = if mirrored { width - wide } else { 0 };
            let place = graphene::Point::new(x as f32, (height - high) as f32 / 2.0);
            let place = gsk::Transform::new().translate(&place);
            self.label.allocate(wide, high, -1, Some(place));
        }

        fn snapshot(&self, snapshot: &gtk::Snapshot) {
            let sample = self.obj();
            let (wide, high) = (sample.width() as f32, sample.height() as f32);
            if self.label.width() <= sample.width() {
                sample.snapshot_child(&self.label, snapshot);
                return;
            }
            // More of it goes on beyond the end.
            let mirrored = sample.direction() == gtk::TextDirection::Rtl;
            let (from, to) = if mirrored {
                (FADES, 0.0)
            } else {
                (wide - FADES, wide)
            };
            snapshot.push_mask(gsk::MaskMode::Alpha);
            snapshot.append_linear_gradient(
                &graphene::Rect::new(0.0, 0.0, wide, high),
                &graphene::Point::new(from, 0.0),
                &graphene::Point::new(to, 0.0),
                &[
                    gsk::ColorStop::new(0.0, gdk::RGBA::BLACK),
                    gsk::ColorStop::new(1.0, gdk::RGBA::TRANSPARENT),
                ],
            );
            snapshot.pop();
            sample.snapshot_child(&self.label, snapshot);
            snapshot.pop();
        }
    }
}

glib::wrapper! {
    /// A line in a font, which fades out where it goes on. In CSS it is `st-sample`.
    pub struct Sample(ObjectSubclass<sample::Sample>)
        @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl Sample {
    fn new(text: &str) -> Self {
        let sample: Self = glib::Object::new();
        sample.imp().label.set_label(text);
        sample
    }

    fn set_font(&self, font: &pango::FontDescription) {
        self.imp().label.set_attributes(Some(&in_font(font)));
    }
}

/// A button that says the font of `picker` in that font and opens it below.
pub fn font_button(picker: &FontPicker, name: &str) -> gtk::MenuButton {
    let label = Swap::default();
    label.set_max_width_chars(24);
    let show = |label: &Swap, font: &pango::FontDescription| {
        // In its letters, but as large as every button.
        let mut shown = font.clone();
        shown.unset_fields(pango::FontMask::SIZE);
        label.show_text(&font.to_str(), Some(&in_font(&shown)), Way::Fade);
    };
    show(&label, &picker.font());
    let popover = gtk::Popover::builder()
        .child(picker)
        .has_arrow(false)
        .build();
    // The button gets wider with a longer text, but its end stays where it is.
    label.keep_still(&popover);
    appear(&popover);
    popover.connect_map(glib::clone!(
        #[weak]
        picker,
        move |_| picker.reveal()
    ));
    let button = gtk::MenuButton::builder()
        .child(&label)
        .popover(&popover)
        .build();
    button.update_property(&[gtk::accessible::Property::Label(name)]);
    let follow = glib::clone!(
        #[weak]
        label,
        move |font: &pango::FontDescription| show(&label, font)
    );
    picker
        .imp()
        .shown
        .borrow_mut()
        .push(Box::new(follow.clone()));
    picker.connect_changed(follow);
    button
}
