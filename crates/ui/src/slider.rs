// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! A slider whose handle is a tag with the value on it, as on a bar. A double click on the tag, or
//! typing a number, makes it a field. It can have a mark, such as for the default, that
//! [holds](crate::detent) the handle.

use gtk::prelude::*;
use gtk::subclass::prelude::*;
use gtk::{gdk, glib};

use crate::track;

mod imp {
    use std::cell::{Cell, OnceCell};

    use gtk::prelude::*;
    use gtk::subclass::prelude::*;
    use gtk::{glib, graphene, gsk};

    use crate::detent::Detent;
    use crate::motion::{self, Spring, Ticker};
    use crate::track;

    /// The room between the value and the ends of the handle, in pixels, as on a bar.
    const BESIDE: i32 = 9;
    /// How far the handle reaches beyond its place in the track, on both sides together. The
    /// stylesheet has it as a negative margin, and GTK adds it to the width that is asked for.
    const BEYOND: i32 = 14;

    pub struct Slider {
        pub scale: OnceCell<gtk::Scale>,
        /// Makes the text of a value.
        pub text: OnceCell<Box<dyn Fn(f64) -> String>>,
        /// The value, on the handle.
        pub tag: gtk::Label,
        /// The value of the mark.
        pub mark: Cell<Option<f64>>,
        /// The step of a handle that is dragged, if it isn't that of the keys.
        pub step: Cell<Option<f64>>,
        /// The range the handle goes over, and the one of the values that can be typed.
        pub range: Cell<(f64, f64)>,
        pub limits: Cell<Option<(f64, f64)>>,
        /// 1 while the handle covers the mark.
        covers: Cell<Spring>,
        /// 1 while the handle is at the mark, and the ring that goes out from it then.
        at_mark: Cell<Spring>,
        ring: Cell<Spring>,
        /// The field in the tag, while a value is typed.
        pub field: gtk::Text,
        pub types: Cell<bool>,
        /// Whether the wheel changes it without the focus.
        pub scrolls_always: Cell<bool>,
        /// Their colors are those of the mark.
        off: gtk::Box,
        on: gtk::Box,
        ticker: Ticker,
    }

    impl Default for Slider {
        fn default() -> Self {
            let tag = gtk::Label::builder()
                .accessible_role(gtk::AccessibleRole::Presentation)
                .can_target(false)
                .build();
            tag.add_css_class("st-tag");
            let field = gtk::Text::builder().xalign(0.5).visible(false).build();
            field.add_css_class("st-tag-field");
            let color = |class: &str| {
                let part = gtk::Box::new(gtk::Orientation::Horizontal, 0);
                part.add_css_class(class);
                part.set_can_target(false);
                part
            };
            Self {
                scale: OnceCell::new(),
                text: OnceCell::new(),
                tag,
                mark: Cell::default(),
                step: Cell::default(),
                range: Cell::default(),
                limits: Cell::default(),
                covers: Cell::new(Spring::new(0.0, motion::LEAD)),
                at_mark: Cell::new(Spring::new(0.0, motion::LEAD)),
                ring: Cell::new(Spring::new(1.0, motion::RING)),
                field,
                types: Cell::default(),
                scrolls_always: Cell::default(),
                off: color("st-mark"),
                on: color("st-mark-on"),
                ticker: Ticker::default(),
            }
        }
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Slider {
        const NAME: &'static str = "StSlider";
        type Type = super::Slider;
        type ParentType = gtk::Widget;

        fn class_init(klass: &mut Self::Class) {
            klass.set_css_name("st-slider");
        }
    }

    impl ObjectImpl for Slider {
        fn constructed(&self) {
            self.parent_constructed();
            self.off.set_parent(&*self.obj());
            self.on.set_parent(&*self.obj());
        }

        fn dispose(&self) {
            self.off.unparent();
            self.on.unparent();
            self.tag.unparent();
            self.field.unparent();
            if let Some(scale) = self.scale.get() {
                scale.unparent();
            }
        }
    }

    impl WidgetImpl for Slider {
        fn measure(&self, orientation: gtk::Orientation, for_size: i32) -> (i32, i32, i32, i32) {
            self.scale
                .get()
                .map_or((0, 0, -1, -1), |scale| scale.measure(orientation, for_size))
        }

        #[expect(
            clippy::cast_precision_loss,
            reason = "places of the parts of a control in pixels"
        )]
        fn size_allocate(&self, width: i32, height: i32, _: i32) {
            let Some(scale) = self.scale.get() else {
                return;
            };
            scale.allocate(width, height, -1, None);
            self.follow_cover();
            self.off.allocate(0, 0, -1, None);
            self.on.allocate(0, 0, -1, None);
            let (from, to) = scale.slider_range();
            let center = scale
                .compute_point(
                    &*self.obj(),
                    &graphene::Point::new((from + to) as f32 / 2.0, 0.0),
                )
                .map_or(0.0, |point| point.x());
            let put = |part: &gtk::Widget, least: i32| {
                let (_, wide, _, _) = part.measure(gtk::Orientation::Horizontal, -1);
                let (_, high, _, _) = part.measure(gtk::Orientation::Vertical, -1);
                let wide = wide.max(least);
                let place =
                    graphene::Point::new(center - wide as f32 / 2.0, (height - high) as f32 / 2.0);
                let place = gsk::Transform::new().translate(&place);
                part.allocate(wide, high, -1, Some(place));
            };
            put(self.tag.upcast_ref(), 0);
            if self.types.get() {
                put(self.field.upcast_ref(), to - from);
            }
        }

        fn snapshot(&self, snapshot: &gtk::Snapshot) {
            let slider = self.obj();
            self.draw_mark(snapshot);
            if let Some(scale) = self.scale.get() {
                slider.snapshot_child(scale, snapshot);
            }
            let part: &gtk::Widget = if self.types.get() {
                self.field.upcast_ref()
            } else {
                self.tag.upcast_ref()
            };
            slider.snapshot_child(part, snapshot);
        }

        fn map(&self) {
            // The font is known now.
            self.make_room();
            self.parent_map();
        }

        fn unmap(&self) {
            self.settle();
            self.parent_unmap();
        }

        fn grab_focus(&self) -> bool {
            self.scale.get().is_some_and(WidgetExt::grab_focus)
        }
    }

    impl Slider {
        /// Makes the handle as wide as its value needs, with the same room beside each of them.
        pub fn make_room(&self) {
            let (Some(scale), Some(text)) = (self.scale.get(), self.text.get()) else {
                return;
            };
            let Some(handle) = track::handle(scale) else {
                return;
            };
            let text = text(scale.value());
            let wide = self.tag.create_pango_layout(Some(&text)).pixel_size().0;
            // The stylesheet has the least width.
            handle.set_width_request(wide + 2 * BESIDE - BEYOND);
        }

        /// Where the handle has its middle at `value`, in pixels from the start of the slider.
        pub fn place(&self, value: f64) -> Option<f64> {
            let scale = self.scale.get()?;
            Some(track::place(scale, value)? + self.start()?)
        }

        /// Where the scale starts in it.
        fn start(&self) -> Option<f64> {
            let start = graphene::Point::zero();
            let start = self.scale.get()?.compute_point(&*self.obj(), &start)?;
            Some(f64::from(start.x()))
        }

        /// The value at the mark, if the handle is held there instead of at `to`. All places are
        /// those on the scale.
        pub fn held(&self, taken: Option<f64>, to: f64) -> Option<f64> {
            let scale = self.scale.get()?;
            let step = self.step.get();
            let step = step.unwrap_or_else(|| scale.adjustment().step_increment());
            let Some(mark) = self.mark.get() else {
                return track::value(scale, to, step);
            };
            let (start, end) = track::ends(scale)?;
            let detent = Detent {
                mark: track::place(scale, mark)?,
                start,
                end,
            };
            let handle = match taken {
                Some(taken) => detent.dragged(taken, to),
                None => detent.handle(to),
            };
            // The mark needn't be a whole step.
            if (handle - detent.mark).abs() < 0.5 {
                Some(mark)
            } else {
                track::value(scale, handle, step)
            }
        }

        /// Whether a press at `x` is on the handle. Elsewhere it brings the handle there.
        pub fn is_on_handle(&self, x: f64) -> bool {
            self.handle().is_some_and(|handle| {
                let (start, wide) = (f64::from(handle.x()), f64::from(handle.width()));
                (start..=start + wide).contains(&x)
            })
        }

        /// Where the handle is drawn.
        fn handle(&self) -> Option<graphene::Rect> {
            track::handle(self.scale.get()?)?.compute_bounds(&*self.obj())
        }

        /// The mark crosses the track. Behind the handle it gets longer, so that it looks out above
        /// and below, and at the mark itself it has another color.
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_precision_loss,
            reason = "pixels of a small control"
        )]
        fn draw_mark(&self, snapshot: &gtk::Snapshot) {
            let Some(place) = self.mark.get().and_then(|mark| self.place(mark)) else {
                return;
            };
            let place = place as f32;
            let middle = self.obj().height() as f32 / 2.0;
            let at_mark = self.at_mark.get().value().clamp(0.0, 1.0) as f32;
            let covers = self.covers.get().value().clamp(0.0, 1.0) as f32;
            let (off, on) = (self.off.color(), self.on.color());
            let ring = self.ring.get().value().clamp(0.0, 1.0) as f32;
            let handle = self.handle();
            if let Some(handle) = handle.as_ref().filter(|_| ring < 0.99) {
                // It leaves the edge of the handle in its shape.
                let around = handle.inset_r(-12.0 * ring, -12.0 * ring);
                let round = around.height().min(around.width()) / 2.0;
                let path = gsk::PathBuilder::new();
                path.add_rounded_rect(&gsk::RoundedRect::from_rect(around, round));
                let color = on.with_alpha(on.alpha() * 0.6 * (1.0 - ring));
                snapshot.append_stroke(&path.to_path(), &gsk::Stroke::new(3.0), &color);
            }
            let long = handle.map_or(28.0, |handle| handle.height() + 10.0);
            let wide = 2.0 + 0.5 * covers.max(at_mark) + 0.5 * at_mark;
            let high = 15.0 + (long - 15.0) * covers.max(at_mark);
            let line = graphene::Rect::new(place - wide / 2.0, middle - high / 2.0, wide, high);
            snapshot.push_rounded_clip(&gsk::RoundedRect::from_rect(line, wide / 2.0));
            snapshot.append_color(&off, &line);
            snapshot.append_color(&on.with_alpha(on.alpha() * at_mark), &line);
            snapshot.pop();
        }

        fn settle(&self) {
            for way in [&self.at_mark, &self.covers, &self.ring] {
                let mut spring = way.get();
                spring.jump(spring.target());
                way.set(spring);
            }
        }

        /// Follows whether the handle covers the mark.
        pub fn follow_cover(&self) {
            let slider = self.obj();
            let place = |value: f64| self.place(value);
            let value = self.scale.get().map(RangeExt::value);
            let mark = self.mark.get().and_then(place);
            let (Some(handle), Some(mark), Some(middle)) =
                (self.handle(), mark, value.and_then(place))
            else {
                return;
            };
            let covers = (middle - mark).abs() <= f64::from(handle.width()) / 2.0 + 2.0;
            let target = if covers { 1.0 } else { 0.0 };
            let mut way = self.covers.get();
            if (way.target() - target).abs() < 0.5 {
                return;
            }
            if slider.is_mapped() && motion::enabled(&*slider) {
                way.aim(target);
                self.covers.set(way);
                self.go();
            } else {
                way.jump(target);
                self.covers.set(way);
            }
        }

        /// Follows whether the handle is at the mark.
        pub fn follow_mark(&self) {
            let slider = self.obj();
            let (Some(scale), Some(mark)) = (self.scale.get(), self.mark.get()) else {
                return;
            };
            let whole = scale.adjustment().upper() - scale.adjustment().lower();
            let there = (scale.value() - mark).abs() <= whole.abs() * 1e-6;
            let mut at_mark = self.at_mark.get();
            let was_there = at_mark.target() >= 1.0;
            if was_there == there {
                return;
            }
            at_mark.aim(if there { 1.0 } else { 0.0 });
            self.at_mark.set(at_mark);
            if there {
                let mut ring = self.ring.get();
                ring.jump(0.0);
                ring.aim(1.0);
                self.ring.set(ring);
            }
            if slider.is_mapped() && motion::enabled(&*slider) {
                self.go();
            } else {
                self.settle();
                slider.queue_draw();
            }
        }

        fn go(&self) {
            self.ticker.run(&*self.obj(), |slider, passed| {
                let imp = slider.imp();
                let mut rests = true;
                for way in [&imp.at_mark, &imp.covers, &imp.ring] {
                    let mut spring = way.get();
                    spring.step(passed);
                    rests &= spring.at_rest();
                    way.set(spring);
                }
                slider.queue_allocate();
                slider.queue_draw();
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
    /// The slider. In CSS it is `st-slider`, with GTK's `scale` and `.st-tag` in it.
    pub struct Slider(ObjectSubclass<imp::Slider>)
        @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl Slider {
    /// `scale` with a tag as its handle, whose text for a value `text` makes.
    pub fn new(scale: &gtk::Scale, text: impl Fn(f64) -> String + 'static) -> Self {
        let slider: Self = glib::Object::new();
        let imp = slider.imp();
        scale.set_parent(&slider);
        imp.tag.set_parent(&slider);
        imp.scale.get_or_init(|| scale.clone());
        let adjustment = scale.adjustment();
        imp.range.set((adjustment.lower(), adjustment.upper()));
        imp.text.get_or_init(|| Box::new(text));
        slider.say();
        slider.make_typed();
        slider.scroll_by_steps();
        slider.follow_pointer(scale);
        scale.connect_value_changed(glib::clone!(
            #[weak]
            slider,
            move |_| {
                let imp = slider.imp();
                imp.follow_mark();
                imp.follow_cover();
                slider.say();
            }
        ));
        slider
    }

    /// The same over the values from `least` to `most`, in steps of `step`. The keys and the wheel
    /// may take larger ones: the increments of its [`scale`](Self::scale).
    pub fn over(
        (least, most): (f64, f64),
        step: f64,
        text: impl Fn(f64) -> String + 'static,
    ) -> Self {
        let scale = gtk::Scale::with_range(gtk::Orientation::Horizontal, least, most, step);
        scale.set_draw_value(false);
        let slider = Self::new(&scale, text);
        slider.imp().step.set(Some(step));
        slider
    }

    /// Puts the text of the value on the handle and tells it screen readers. It does so by itself
    /// for a new value: this is for a text that depends on something else too.
    pub fn say(&self) {
        let imp = self.imp();
        if let (Some(text), Some(scale)) = (imp.text.get(), imp.scale.get()) {
            let text = text(scale.value());
            imp.tag.set_text(&text);
            scale.update_property(&[gtk::accessible::Property::ValueText(&text)]);
            imp.make_room();
        }
    }

    /// GTK's scale in it, which has the value and tells when it changes.
    pub fn scale(&self) -> &gtk::Scale {
        self.imp().scale.get_or_init(gtk::Scale::default)
    }

    /// The value.
    pub fn value(&self) -> f64 {
        self.scale().value()
    }

    /// Names it `name` for screen readers.
    pub fn set_name_for_readers(&self, name: &str) {
        self.scale()
            .update_property(&[gtk::accessible::Property::Label(name)]);
        self.imp()
            .field
            .update_property(&[gtk::accessible::Property::Label(name)]);
    }

    /// Lets values from `least` to `most` be typed, which may be more than the handle goes over.
    pub fn set_limits(&self, least: f64, most: f64) {
        self.imp().limits.set(Some((least, most)));
    }

    /// Has the handle go from `least` to `most`, or further if the value is beyond them.
    pub fn set_range(&self, least: f64, most: f64) {
        self.imp().range.set((least, most));
        self.reach(self.value());
        self.imp().follow_mark();
        self.queue_allocate();
    }

    /// Shows `value`. The track gets longer for one beyond its range, and is as long as before
    /// with the next one within it. What it shows already changes nothing, so a handle that is
    /// dragged isn't disturbed by the answer to it.
    pub fn show(&self, value: f64) {
        if (self.value() - value).abs() > 1e-9 {
            self.reach(value);
            self.scale().set_value(value);
        }
    }

    /// Makes the track long enough for `value`.
    fn reach(&self, value: f64) {
        let (least, most) = self.imp().range.get();
        self.scale().set_range(least.min(value), most.max(value));
    }

    /// Lets the wheel change it without the focus: for what is changed in passing, such as a volume.
    pub fn scroll_always(&self) {
        self.imp().scrolls_always.set(true);
    }

    /// A notch of the wheel is one step. GTK would take ten of them. It needs the focus, or
    /// scrolling a page would change what the pointer comes across.
    fn scroll_by_steps(&self) {
        let wheel = gtk::EventControllerScroll::new(
            gtk::EventControllerScrollFlags::BOTH_AXES | gtk::EventControllerScrollFlags::DISCRETE,
        );
        wheel.set_propagation_phase(gtk::PropagationPhase::Capture);
        wheel.connect_scroll(glib::clone!(
            #[weak(rename_to = slider)]
            self,
            #[upgrade_or]
            glib::Propagation::Proceed,
            move |_, across, down| {
                let imp = slider.imp();
                if let Some(scale) = imp.scale.get() {
                    if !imp.scrolls_always.get() && !scale.is_focus() {
                        return glib::Propagation::Proceed;
                    }
                    let step = scale.adjustment().step_increment();
                    scale.set_value(scale.value() + (across - down) * step);
                }
                glib::Propagation::Stop
            }
        ));
        self.add_controller(wheel);
        // Passed on, a notch goes to what scrolls around it, not to GTK's own handler.
        crate::wheel::ignore(self.scale());
    }

    /// Lets a double click on the tag, Enter or the first digit make it a field.
    fn make_typed(&self) {
        let field = &self.imp().field;
        field.set_parent(self);
        let click = gtk::GestureClick::new();
        click.set_propagation_phase(gtk::PropagationPhase::Capture);
        click.connect_released(glib::clone!(
            #[weak(rename_to = slider)]
            self,
            move |_, presses, x, _| {
                let imp = slider.imp();
                if presses == 2 && imp.is_on_handle(x) {
                    slider.begin_typing(None);
                }
            }
        ));
        self.add_controller(click);
        let keys = gtk::EventControllerKey::new();
        keys.set_propagation_phase(gtk::PropagationPhase::Capture);
        keys.connect_key_pressed(glib::clone!(
            #[weak(rename_to = slider)]
            self,
            #[upgrade_or]
            glib::Propagation::Proceed,
            move |_, key, _, state| {
                let is_command =
                    state.intersects(gdk::ModifierType::CONTROL_MASK | gdk::ModifierType::ALT_MASK);
                if slider.is_typing() {
                    if key == gdk::Key::Escape {
                        slider.end_typing(false);
                        return glib::Propagation::Stop;
                    }
                    return glib::Propagation::Proceed;
                }
                let sign = key.to_unicode();
                let sign =
                    sign.filter(|sign| sign.is_ascii_digit() || matches!(sign, '-' | '.' | ','));
                if is_command {
                    return glib::Propagation::Proceed;
                }
                if sign.is_some() || matches!(key, gdk::Key::Return | gdk::Key::KP_Enter) {
                    slider.begin_typing(sign);
                    return glib::Propagation::Stop;
                }
                glib::Propagation::Proceed
            }
        ));
        self.add_controller(keys);
        field.connect_activate(glib::clone!(
            #[weak(rename_to = slider)]
            self,
            move |_| slider.end_typing(true)
        ));
        field.connect_has_focus_notify(glib::clone!(
            #[weak(rename_to = slider)]
            self,
            move |field| {
                if !field.has_focus() {
                    slider.end_typing(true);
                }
            }
        ));
    }

    /// Whether a value is typed into the tag now.
    pub fn is_typing(&self) -> bool {
        self.imp().types.get()
    }

    /// Makes the handle a field with the value, as a double click on it does.
    pub fn type_value(&self) {
        self.begin_typing(None);
    }

    /// Makes the tag a field, with the value or with the first `sign` of a new one.
    fn begin_typing(&self, sign: Option<char>) {
        let imp = self.imp();
        let text = sign.map_or_else(|| imp.tag.text().to_string(), String::from);
        imp.field.set_text(&text);
        imp.types.set(true);
        imp.field.set_visible(true);
        self.add_css_class("st-typing");
        imp.field.grab_focus();
        if sign.is_some() {
            imp.field.set_position(-1);
        } else {
            imp.field.select_region(0, -1);
        }
        self.queue_allocate();
    }

    /// Makes the field the tag again, and takes its value if `takes` and if it is a number.
    fn end_typing(&self, takes: bool) {
        let imp = self.imp();
        // It loses the focus when it goes, which ends it as well.
        if !imp.types.replace(false) {
            return;
        }
        let had_focus = imp.field.has_focus();
        let text = imp.field.text();
        imp.field.set_visible(false);
        self.remove_css_class("st-typing");
        self.queue_allocate();
        let Some(scale) = imp.scale.get() else {
            return;
        };
        if had_focus {
            scale.grab_focus();
        }
        if let Some(value) = number_in(&text).filter(|_| takes) {
            let (least, most) = imp.limits.get().unwrap_or_else(|| imp.range.get());
            self.show(value.clamp(least, most));
        }
    }

    /// Marks `value`, such as the default, which holds a handle that is dragged over it. The keys
    /// and the wheel don't feel it.
    pub fn set_mark(&self, value: impl Into<Option<f64>>) {
        let imp = self.imp();
        imp.mark.set(value.into());
        imp.follow_mark();
        self.queue_draw();
    }

    /// Lets the handle go where the pointer goes, but holds it at the mark for a while.
    fn follow_pointer(&self, scale: &gtk::Scale) {
        track::follow_pointer(
            scale,
            glib::clone!(
                #[weak(rename_to = slider)]
                self,
                #[upgrade_or]
                None,
                move |taken, to| slider.imp().held(taken, to)
            ),
        );
    }
}

/// The number at the start of `text`, which may have a comma and a unit.
fn number_in(text: &str) -> Option<f64> {
    let text = text.trim().replace(',', ".").replace('\u{2212}', "-");
    let end = text
        .find(|sign: char| !(sign.is_ascii_digit() || matches!(sign, '.' | '-' | '+')))
        .unwrap_or(text.len());
    let number: f64 = text.get(..end)?.parse().ok()?;
    number.is_finite().then_some(number)
}

#[cfg(test)]
mod tests {
    use super::number_in;

    #[test]
    fn a_typed_value_may_have_a_comma_and_a_unit() {
        for (text, expected) in [
            ("0.25", Some(0.25)),
            (" -0,5 ", Some(-0.5)),
            ("\u{2212}1", Some(-1.0)),
            ("80 %", Some(80.0)),
            ("80%", Some(80.0)),
            (".5", Some(0.5)),
            ("", None),
            ("-", None),
            ("1.2.3", None),
            ("fast", None),
        ] {
            assert_eq!(number_in(text), expected, "{text:?}");
        }
    }
}
