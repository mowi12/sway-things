// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The row of a group of settings that render one sway directive together, like the five colors
//! of `client.focused`: the group's title, a summary of the members' values (a swatch per color),
//! the shared line of the sway config while `app.show_directives` is on, and a chevron. It
//! expands to the members' rows, indented below it, which don't repeat the line.
//!
//! The row is a button, so a click, `Enter` and `Space` fold and unfold it.

use std::cell::Cell;
use std::rc::Rc;

use gtk::prelude::*;
use gtk::subclass::prelude::*;
use gtk::{gdk, glib};
use sway_things_core::registry::{Kind, SettingGroup, Value};
use sway_things_ui::Unfold;

use super::SettingRow;
use super::list::list_row;
use super::setting_row::shows_directives;
use crate::i18n::{msg, tr, trf};
use crate::model::Model;
use crate::style;

/// The style class of a member's row.
pub const MEMBER: &str = "st-member";

/// A swatch of the summary and the color it shows.
type Swatch = (gtk::DrawingArea, Rc<Cell<gdk::RGBA>>);

mod imp {
    use std::cell::{OnceCell, RefCell};

    use gtk::glib;
    use gtk::prelude::*;
    use gtk::subclass::prelude::*;
    use sway_things_core::registry::SettingGroup;
    use sway_things_ui::glyph::Shape;
    use sway_things_ui::{Glyph, Unfold};

    use crate::model::Model;

    #[derive(Debug)]
    pub struct GroupRow {
        pub(super) group: OnceCell<SettingGroup>,
        pub(super) model: OnceCell<Model>,
        pub(super) members: OnceCell<Vec<super::SettingRow>>,
        /// The button the row is the child of.
        pub(super) button: gtk::Button,
        pub(super) title: gtk::Label,
        pub(super) line: gtk::Label,
        pub(super) summary: gtk::Box,
        pub(super) summary_text: gtk::Label,
        pub(super) swatches: RefCell<Vec<super::Swatch>>,
        pub(super) chevron: Glyph,
        /// The members' rows.
        pub(super) body: OnceCell<Unfold>,
    }

    impl Default for GroupRow {
        fn default() -> Self {
            Self {
                group: OnceCell::new(),
                model: OnceCell::new(),
                members: OnceCell::new(),
                button: gtk::Button::new(),
                title: gtk::Label::default(),
                line: gtk::Label::default(),
                summary: gtk::Box::default(),
                summary_text: gtk::Label::default(),
                swatches: RefCell::default(),
                chevron: Glyph::new(Shape::Chevron, 0.0),
                body: OnceCell::new(),
            }
        }
    }

    #[glib::object_subclass]
    impl ObjectSubclass for GroupRow {
        const NAME: &'static str = "StGroupRow";
        type Type = super::GroupRow;
        type ParentType = gtk::Widget;

        fn class_init(klass: &mut Self::Class) {
            klass.set_css_name("st-group-row");
            klass.set_layout_manager_type::<gtk::BoxLayout>();
        }
    }

    impl ObjectImpl for GroupRow {
        fn dispose(&self) {
            while let Some(child) = self.obj().first_child() {
                child.unparent();
            }
        }
    }

    impl WidgetImpl for GroupRow {}
}

glib::wrapper! {
    /// The expandable row of a group of settings.
    pub struct GroupRow(ObjectSubclass<imp::GroupRow>)
        @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl GroupRow {
    /// The row of `group`, with the rows of its `members`, collapsed. The members don't show the
    /// line of the sway config; the group shows it once.
    pub fn new(model: &Model, group: SettingGroup, members: Vec<SettingRow>) -> Self {
        let row: Self = glib::Object::new();
        let imp = row.imp();
        crate::cell::init(&imp.group, group);
        crate::cell::init(&imp.model, model.clone());
        for member in &members {
            member.set_grouped(true);
        }
        crate::cell::init(&imp.members, members);
        row.build();
        row.set_expanded(false);
        let reads = row
            .members()
            .iter()
            .filter_map(SettingRow::setting)
            .flat_map(super::setting_row::reads)
            .collect();
        model.connect_changed_reading(
            reads,
            glib::clone!(
                #[weak]
                row,
                move |_| row.refresh()
            ),
        );
        row.refresh();
        row
    }

    fn build(&self) {
        let imp = self.imp();
        let Some(group) = imp.group.get().copied() else {
            return;
        };
        let title = tr(group.title());
        imp.title.set_text(title);
        imp.title.add_css_class("st-row-title");
        imp.line.add_css_class("monospace");
        imp.line.add_css_class("st-row-detail");
        imp.line.add_css_class(style::DIM);
        let texts = gtk::Box::new(gtk::Orientation::Vertical, 3);
        texts.set_hexpand(true);
        texts.set_valign(gtk::Align::Center);
        for label in [&imp.title, &imp.line] {
            crate::widgets::text::wrap(label);
            texts.append(label);
        }

        imp.summary.set_spacing(4);
        imp.summary.set_valign(gtk::Align::Center);
        imp.summary_text.add_css_class(style::DIM);
        imp.summary.append(&imp.summary_text);
        let members = self.members();
        if members
            .iter()
            .filter_map(SettingRow::setting)
            .all(|setting| matches!(setting.kind(), Kind::Color { .. }))
        {
            imp.summary_text.set_visible(false);
            let swatches = members.iter().map(|_| swatch()).collect::<Vec<_>>();
            for (area, _) in &swatches {
                imp.summary.append(area);
            }
            imp.swatches.replace(swatches);
        }
        imp.chevron.set_valign(gtk::Align::Center);

        texts.set_parent(self);
        imp.summary.set_parent(self);
        imp.chevron.set_parent(self);
        if let Some(layout) = self.layout_manager().and_downcast::<gtk::BoxLayout>() {
            layout.set_spacing(12);
        }

        imp.button.set_child(Some(self));
        imp.button.add_css_class("flat");
        imp.button.add_css_class("st-group");
        imp.button
            .update_property(&[gtk::accessible::Property::Label(title)]);
        imp.button.connect_clicked(glib::clone!(
            #[weak(rename_to = row)]
            self,
            move |_| row.toggle()
        ));

        let body = gtk::Box::new(gtk::Orientation::Vertical, 0);
        for member in members {
            let item = gtk::Box::new(gtk::Orientation::Vertical, 0);
            item.add_css_class(MEMBER);
            item.append(member);
            body.append(&item);
        }
        crate::cell::init(&imp.body, Unfold::new(&body));
    }

    /// The button of the row, which takes the focus.
    pub fn button(&self) -> &gtk::Button {
        &self.imp().button
    }

    /// The row to put into a section list, with the members below the button.
    pub fn item(&self) -> gtk::ListBoxRow {
        let whole = gtk::Box::new(gtk::Orientation::Vertical, 0);
        whole.append(self.button());
        if let Some(body) = self.imp().body.get() {
            whole.append(body);
        }
        let item = list_row(&whole);
        item.add_css_class("st-group-item");
        item
    }

    /// The group of the row.
    pub fn group(&self) -> Option<SettingGroup> {
        self.imp().group.get().copied()
    }

    /// The rows of the members.
    pub fn members(&self) -> &[SettingRow] {
        self.imp().members.get().map_or(&[], Vec::as_slice)
    }

    /// Whether the members are shown.
    pub fn is_expanded(&self) -> bool {
        self.imp().body.get().is_some_and(Unfold::is_open)
    }

    /// Unfolds the members at once, for one of them that is shown next.
    pub fn expand_at_once(&self) {
        self.set_expanded(true);
        if let Some(body) = self.imp().body.get() {
            body.arrive();
        }
    }

    /// Unfolds the members or folds them away.
    pub fn set_expanded(&self, expanded: bool) {
        let imp = self.imp();
        if let Some(body) = imp.body.get() {
            body.set_open(expanded);
        }
        imp.chevron.set_level(if expanded { 1.0 } else { 0.0 });
        imp.button
            .update_state(&[gtk::accessible::State::Expanded(Some(expanded))]);
    }

    /// Expands the row if it is collapsed, and the other way round.
    pub fn toggle(&self) {
        self.set_expanded(!self.is_expanded());
    }

    /// The line of the sway config, if the row shows it.
    pub fn line(&self) -> Option<String> {
        let line = &self.imp().line;
        line.is_visible().then(|| line.text().to_string())
    }

    /// The colors of the swatches, in the order of the members.
    pub fn swatches(&self) -> Vec<gdk::RGBA> {
        self.imp()
            .swatches
            .borrow()
            .iter()
            .map(|(_, color)| color.get())
            .collect()
    }

    /// Shows the members' values and the line, for the device the members are for.
    pub fn refresh(&self) {
        let imp = self.imp();
        let Some(model) = imp.model.get() else {
            return;
        };
        let members = self.members();
        let views: Vec<_> = members
            .iter()
            .filter_map(|member| {
                let setting = member.setting()?;
                let view = model.view(setting, member.device().as_deref())?;
                Some((setting, view))
            })
            .collect();
        let line = views.first().and_then(|(_, view)| view.line.clone());
        imp.line.set_text(line.as_deref().unwrap_or_default());
        imp.line
            .set_visible(line.is_some() && shows_directives(model));

        let texts: Vec<String> = views
            .iter()
            .map(|(setting, view)| super::values::value_text(setting, &view.value))
            .collect();
        imp.summary_text.set_text(&texts.join(" · "));
        let named: Vec<String> = views
            .iter()
            .zip(&texts)
            .map(|((setting, _), text)| {
                // TRANSLATORS: A setting and its value, such as "Width 2", for screen readers.
                trf(
                    msg!("{setting} {value}"),
                    &[("setting", &tr(setting.title())), ("value", text)],
                )
            })
            .collect();
        imp.button
            .update_property(&[gtk::accessible::Property::Description(&named.join(", "))]);
        for ((area, color), (_, view)) in imp.swatches.borrow().iter().zip(&views) {
            if let Value::Color(value) = &view.value {
                if let Ok(rgba) = gdk::RGBA::parse(value.to_string()) {
                    color.set(rgba);
                    area.queue_draw();
                }
            }
            area.set_tooltip_text(Some(&view.value.to_string()));
        }
    }
}

/// A swatch of 16 by 16 pixels with rounded corners and a faint outline in the text color, so a
/// color close to the background still shows.
fn swatch() -> Swatch {
    let color = Rc::new(Cell::new(gdk::RGBA::TRANSPARENT));
    let area = gtk::DrawingArea::builder()
        .content_width(16)
        .content_height(16)
        .valign(gtk::Align::Center)
        .accessible_role(gtk::AccessibleRole::Presentation)
        .build();
    area.set_draw_func(glib::clone!(
        #[strong]
        color,
        move |area, cr, width, height| {
            let (width, height) = (f64::from(width), f64::from(height));
            let radius = 4.0;
            cr.new_sub_path();
            cr.arc(
                width - radius - 0.5,
                radius + 0.5,
                radius,
                -90f64.to_radians(),
                0.0,
            );
            cr.arc(
                width - radius - 0.5,
                height - radius - 0.5,
                radius,
                0.0,
                90f64.to_radians(),
            );
            cr.arc(
                radius + 0.5,
                height - radius - 0.5,
                radius,
                90f64.to_radians(),
                180f64.to_radians(),
            );
            cr.arc(
                radius + 0.5,
                radius + 0.5,
                radius,
                180f64.to_radians(),
                270f64.to_radians(),
            );
            cr.close_path();
            let fill = color.get();
            cr.set_source_rgba(
                f64::from(fill.red()),
                f64::from(fill.green()),
                f64::from(fill.blue()),
                f64::from(fill.alpha()),
            );
            crate::draw::done(cr.fill_preserve());
            let outline = area.color();
            cr.set_source_rgba(
                f64::from(outline.red()),
                f64::from(outline.green()),
                f64::from(outline.blue()),
                0.35,
            );
            cr.set_line_width(1.0);
            crate::draw::done(cr.stroke());
        }
    ));
    (area, color)
}

#[cfg(test)]
mod tests {
    use sway_things_core::registry::{Registry, Value};

    use crate::widgets::values::value_text;

    #[test]
    fn a_number_shows_its_unit_after_a_space() {
        let setting = |key| Registry::builtin().get(key).unwrap();
        assert_eq!(
            value_text(setting("cursor.hide_after"), &Value::Decimal(3.0)),
            "3 s"
        );
        assert_eq!(
            value_text(setting("cursor.size"), &Value::Integer(48)),
            "48 px"
        );
        assert_eq!(value_text(setting("cursor.hide"), &Value::Bool(true)), "On");
        assert_eq!(
            value_text(setting("cursor.theme"), &Value::Text("default".to_owned())),
            "Default"
        );
    }
}
