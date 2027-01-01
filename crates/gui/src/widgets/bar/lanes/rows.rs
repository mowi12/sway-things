// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! What a lane draws: the row of an item, the card of a group with its members, and their texts.

use std::rc::Rc;

use gtk::prelude::*;
use gtk::{gdk, glib};
use sway_things_core::bar::groups::{self, Place};
use sway_things_core::bar::{Modules, catalog};

use super::drag::{DROP_TO_GROUP, drag_source};
use super::edit::rename;
use super::folding::GroupFold;
use super::menus::{add_keys, group_menu, item_menu, member_menu, popover};
use super::{Kind, Lane, lane_name};
use crate::i18n::{Msg, MsgPlural, msg, msg_plural, ntrf, tr, trf};
use crate::widgets::bar::preview::{group_title, item_missing, item_sample, item_title, spoken};
use crate::widgets::bar::{Ctx, dialog};
use crate::widgets::{RowLayout, message};
use sway_things_ui::badge::{self, Look};

/// How to move a row, for its tooltip and accessible description.
const HOW_TO_MOVE: Msg = msg!(
    "Drag to move it, or onto another item to make one pill of both. Alt+Up and Alt+Down move it, \
     also into and out of groups. Alt+Left and Alt+Right move it to the lane beside it. Delete \
     removes it, and Enter opens its settings."
);
/// A row's accessible name.
const ROW_NAME: Msg = msg!("{item}, {position} of {count} in {lane}");
/// A member row's accessible name.
const MEMBER_NAME: Msg = msg!("{item}, in group {group}, {position} of {count}");
/// A group's accessible name.
const GROUP_NAME: MsgPlural = msg_plural!(
    "Group {group} with {count} item, {position} of {total} in {lane}",
    "Group {group} with {count} items, {position} of {total} in {lane}"
);
/// The badge of a drawer's first member.
const ALWAYS: Msg = msg!("Always shown");
/// The badge of a drawer's other members.
const ON_HOVER: Msg = msg!("Shown on hover");
/// The name of the hint "Drop to group" in a row, to find it again.
const HINT: &str = "st-drop-hint";

/// Lets the name in `editable` be shortened where there is no room for it. Its tooltip is `text`,
/// after the whole name while that is shortened.
fn shorten(editable: &gtk::EditableLabel, text: &'static str) {
    editable.set_tooltip_text(Some(text));
    let Some(label) = label_in(editable.upcast_ref()) else {
        return;
    };
    label.set_ellipsize(gtk::pango::EllipsizeMode::End);
    let label = label.downgrade();
    editable.connect_query_tooltip(move |editable, _, _, _, tooltip| {
        let shortened = !editable.is_editing()
            && label
                .upgrade()
                .is_some_and(|label| label.layout().is_ellipsized());
        if shortened {
            tooltip.set_text(Some(&format!("{}\n{text}", editable.text())));
        }
        shortened
    });
}

/// The first label in `widget`, but none of its popovers (an editable label has a context menu).
fn label_in(widget: &gtk::Widget) -> Option<gtk::Label> {
    if widget.is::<gtk::Popover>() {
        return None;
    }
    if let Some(label) = widget.downcast_ref::<gtk::Label>() {
        return Some(label.clone());
    }
    let mut child = widget.first_child();
    while let Some(current) = child {
        if let Some(label) = label_in(&current) {
            return Some(label);
        }
        child = current.next_sibling();
    }
    None
}

/// The hint "Drop to group" of `row`, if it has one: in the texts of its content.
pub(super) fn hint_of(row: &gtk::ListBoxRow) -> Option<gtk::Widget> {
    let mut child = row.child()?.first_child();
    while let Some(current) = child {
        let mut inner = current.first_child();
        while let Some(widget) = inner {
            if widget.widget_name() == HINT {
                return Some(widget);
            }
            inner = widget.next_sibling();
        }
        child = current.next_sibling();
    }
    None
}

impl Lane {
    /// The row of item `name` at `place`, among `count` in its lane or group (`group`, its name
    /// and whether it is a drawer).
    #[expect(
        clippy::too_many_lines,
        reason = "the parts of one row, read best in order"
    )]
    pub(super) fn item_row(
        &self,
        ctx: &Rc<Ctx>,
        place: Place,
        count: usize,
        name: &str,
        modules: &Modules,
        group: Option<(&str, bool)>,
    ) -> gtk::ListBoxRow {
        let title = item_title(modules, name);
        let content = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        content.add_css_class("st-bar-item-row");
        let icon = gtk::Image::from_icon_name(catalog::icon(name));
        icon.set_accessible_role(gtk::AccessibleRole::Presentation);
        content.append(&icon);
        let texts = gtk::Box::new(gtk::Orientation::Vertical, 0);
        texts.set_hexpand(true);
        texts.set_valign(gtk::Align::Center);
        let label = gtk::Label::new(Some(&title));
        label.set_xalign(0.0);
        label.set_ellipsize(gtk::pango::EllipsizeMode::End);
        texts.append(&label);
        let missing = item_missing(&ctx.present(), name);
        let detail = match (
            &missing,
            item_sample(modules, name).map(|sample| spoken(&sample)),
        ) {
            (Some(reason), _) => Some(reason.clone()),
            (None, Some(sample)) if !sample.is_empty() && sample != title => Some(sample),
            _ => None,
        };
        if let Some(detail) = &detail {
            let sample = gtk::Label::new(Some(detail));
            sample.set_xalign(0.0);
            sample.set_ellipsize(gtk::pango::EllipsizeMode::End);
            sample.add_css_class(crate::style::DIM);
            sample.add_css_class("st-row-detail");
            texts.append(&sample);
        }
        // In a drawer: which members always show and which only on hover.
        let member = match place {
            Place::Member(_, _, member) => Some(member),
            Place::Lane(..) => None,
        };
        let badge = match (group, member) {
            (Some((_, true)), Some(0)) => Some(tr(ALWAYS)),
            (Some((_, true)), Some(_)) => Some(tr(ON_HOVER)),
            _ => None,
        };
        if let Some(badge) = badge {
            let label = gtk::Label::new(Some(badge));
            label.set_xalign(0.0);
            label.set_ellipsize(gtk::pango::EllipsizeMode::End);
            label.set_tooltip_text(Some(badge));
            label.add_css_class("st-bar-member-badge");
            label.add_css_class(crate::style::DIM);
            if member == Some(0) {
                label.add_css_class("st-bar-always");
            }
            texts.append(&label);
        }
        // Shown below the name while an item is dragged over the middle of this one.
        let hint = badge::badge(tr(DROP_TO_GROUP), None, Look::Accent);
        if let Some(label) = label_in(hint.upcast_ref()) {
            label.set_ellipsize(gtk::pango::EllipsizeMode::End);
        }
        hint.set_widget_name(HINT);
        hint.set_visible(false);
        texts.append(&hint);
        content.append(&texts);
        if missing.is_some() {
            let warning = message::icon(message::Kind::Warning);
            warning.set_tooltip_text(missing.as_deref());
            warning.update_property(&[gtk::accessible::Property::Label(
                missing.as_deref().unwrap_or_default(),
            )]);
            content.append(&warning);
        }
        let menu = gtk::MenuButton::new();
        menu.set_icon_name("view-more-symbolic");
        menu.set_has_frame(false);
        menu.set_valign(gtk::Align::Center);
        menu.set_tooltip_text(Some(tr(msg!("Item menu"))));
        menu.update_property(&[gtk::accessible::Property::Label(&trf(
            msg!("Menu of {item}"),
            &[("item", &title)],
        ))]);
        content.append(&menu);
        let row = gtk::ListBoxRow::new();
        // The pointer says a row can be picked up.
        row.set_cursor_from_name(Some("grab"));
        row.set_widget_name(name);
        row.set_child(Some(&content));
        row.set_tooltip_text(Some(tr(HOW_TO_MOVE)));
        let accessible = match (group, place) {
            (Some((group, _)), Place::Member(_, _, member)) => trf(
                MEMBER_NAME,
                &[
                    ("item", &title),
                    ("group", &group_title(group)),
                    ("position", &(member + 1)),
                    ("count", &count),
                ],
            ),
            (_, Place::Lane(_, index) | Place::Member(_, index, _)) => trf(
                ROW_NAME,
                &[
                    ("item", &title),
                    ("position", &(index + 1)),
                    ("count", &count),
                    ("lane", &lane_name(self.key)),
                ],
            ),
        };
        row.update_property(&[
            gtk::accessible::Property::Label(&accessible),
            gtk::accessible::Property::Description(tr(HOW_TO_MOVE)),
        ]);
        let entries = match group {
            Some((_, drawer)) => member_menu(place, count, name, drawer, &self.note),
            None => item_menu(place, count, name, &self.note),
        };
        menu.set_popover(Some(&popover(ctx, entries)));
        row.add_css_class("st-movable");
        drag_source(&row, &row, place, &self.folding.room);
        add_keys(ctx, &row, place, &self.note);
        row
    }

    /// The card of group `name` at `index` of `count` in the lane: its header (name, drawer,
    /// number of items, menu) and its members as rows.
    #[expect(
        clippy::too_many_lines,
        reason = "the parts of one card, read best in order"
    )]
    pub(super) fn group_card(
        &self,
        ctx: &Rc<Ctx>,
        index: usize,
        count: usize,
        name: &str,
        modules: &Modules,
    ) -> gtk::ListBoxRow {
        let place = Place::Lane(self.index, index);
        let definition = modules.definition(name).unwrap_or_default();
        let drawer = groups::drawer(&definition);
        let members = groups::members_of(modules, name);
        let title = group_title(name);
        let card = gtk::Box::new(gtk::Orientation::Vertical, 0);
        card.add_css_class("st-bar-group-card");
        crate::widgets::list::card(&card, crate::widgets::list::Card::Compact);
        // The chevron, the symbol and the name, then the count and the menu, which move below the
        // name where the lane is too narrow for both.
        let header = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        header.add_css_class("st-bar-group-header");
        let layout = RowLayout::default();
        layout.set_spacing(8, 0);
        header.set_layout_manager(Some(layout));
        let start = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        let end = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        header.append(&start);
        header.append(&end);
        let chevron = gtk::Button::from_icon_name("pan-down-symbolic");
        chevron.add_css_class("flat");
        chevron.add_css_class("st-bar-fold");
        chevron.set_valign(gtk::Align::Center);
        // The card's row says whether it is folded; ←/→ fold it with the keyboard.
        chevron.set_focusable(false);
        {
            let weak = Rc::downgrade(ctx);
            let me = self.me.clone();
            let id = name.to_owned();
            chevron.connect_clicked(move |_| {
                if let (Some(ctx), Some(lane)) = (weak.upgrade(), me.upgrade()) {
                    let open = lane.shows_open(&id);
                    lane.set_folded(&ctx, &id, open);
                }
            });
        }
        start.append(&chevron);
        let about = tr(if drawer.is_some() {
            msg!("A drawer, where the first item always shows and the others on hover")
        } else {
            msg!("One pill that always shows all its items")
        });
        let icon = gtk::Image::from_icon_name(if drawer.is_some() {
            "sidebar-show-symbolic"
        } else {
            "view-dual-symbolic"
        });
        icon.set_tooltip_text(Some(about));
        icon.update_property(&[gtk::accessible::Property::Label(about)]);
        start.append(&icon);
        let editable = gtk::EditableLabel::new(&title);
        editable.set_hexpand(true);
        editable.add_css_class("st-bar-group-name");
        editable.add_css_class("heading");
        shorten(&editable, tr(msg!("The group's name. Click to change it.")));
        editable.update_property(&[gtk::accessible::Property::Label(&trf(
            msg!("Name of group {group}"),
            &[("group", &title)],
        ))]);
        {
            let weak = Rc::downgrade(ctx);
            let group = name.to_owned();
            let shown = title.clone();
            editable.connect_editing_notify(move |editable| {
                if editable.is_editing() {
                    return;
                }
                let text = editable.text().trim().to_owned();
                if text.is_empty() || text == shown {
                    editable.set_text(&shown);
                    return;
                }
                if let Some(ctx) = weak.upgrade() {
                    rename(&ctx, &group, &text);
                }
            });
        }
        start.append(&editable);
        let items = gtk::Label::new(Some(&ntrf(
            msg_plural!("{count} item", "{count} items"),
            members.len(),
            &[("count", &members.len())],
        )));
        items.add_css_class(crate::style::DIM);
        items.add_css_class("st-row-detail");
        items.set_ellipsize(gtk::pango::EllipsizeMode::End);
        end.append(&items);
        let menu = gtk::MenuButton::new();
        menu.set_icon_name("view-more-symbolic");
        menu.set_has_frame(false);
        menu.set_valign(gtk::Align::Center);
        menu.set_tooltip_text(Some(tr(msg!("Group menu"))));
        menu.update_property(&[gtk::accessible::Property::Label(&trf(
            msg!("Menu of group {group}"),
            &[("group", &title)],
        ))]);
        menu.set_popover(Some(&popover(
            ctx,
            group_menu(
                place,
                count,
                name,
                drawer,
                members.len(),
                &self.note,
                &editable,
            ),
        )));
        end.append(&menu);
        card.append(&header);
        let inner = gtk::ListBox::new();
        inner.set_selection_mode(gtk::SelectionMode::None);
        inner.set_activate_on_single_click(false);
        inner.add_css_class("st-bar-group-list");
        inner.update_property(&[gtk::accessible::Property::Label(&trf(
            msg!("Items of group {group}"),
            &[("group", &title)],
        ))]);
        let empty = gtk::Label::new(Some(tr(msg!("No items. Drag items here."))));
        crate::widgets::text::wrap_centered(&empty);
        empty.add_css_class(crate::style::DIM);
        empty.add_css_class("st-bar-lane-empty");
        inner.set_placeholder(Some(&empty));
        for (member, member_name) in members.iter().enumerate() {
            let member_place = Place::Member(self.index, index, member);
            let row = self.item_row(
                ctx,
                member_place,
                members.len(),
                member_name,
                modules,
                Some((name, drawer.is_some())),
            );
            row.add_css_class("st-bar-member");
            inner.append(&row);
            self.rows
                .borrow_mut()
                .push((row, member_place, Kind::Member));
        }
        {
            let weak = Rc::downgrade(ctx);
            inner.connect_row_activated(move |_, row| {
                if let Some(ctx) = weak.upgrade() {
                    dialog::open(&ctx, row.upcast_ref(), &row.widget_name());
                }
            });
        }
        card.append(&inner);
        let row = gtk::ListBoxRow::new();
        row.add_css_class("st-bar-group-row");
        row.set_widget_name(name);
        row.set_child(Some(&card));
        row.set_cursor_from_name(Some("grab"));
        row.update_property(&[
            gtk::accessible::Property::Label(&ntrf(
                GROUP_NAME,
                members.len(),
                &[
                    ("group", &title),
                    ("count", &members.len()),
                    ("position", &(index + 1)),
                    ("total", &count),
                    ("lane", &lane_name(self.key)),
                ],
            )),
            gtk::accessible::Property::Description(&format!(
                "{} {}",
                tr(HOW_TO_MOVE),
                tr(if self.root.direction() == gtk::TextDirection::Rtl {
                    msg!("Right and Left, or Minus and Plus, fold and unfold it.")
                } else {
                    msg!("Left and Right, or Minus and Plus, fold and unfold it.")
                })
            )),
        ]);
        // Pointing at the group, or the focus in it, marks its pill in the preview and opens
        // its drawer there.
        let mark = |on: bool| {
            let weak = Rc::downgrade(ctx);
            let name = name.to_owned();
            move || {
                if let Some(ctx) = weak.upgrade() {
                    ctx.mark(on.then_some(name.as_str()));
                }
            }
        };
        let motion = gtk::EventControllerMotion::new();
        let enter = mark(true);
        motion.connect_enter(move |_, _, _| enter());
        let leave = mark(false);
        motion.connect_leave(move |_| leave());
        row.add_controller(motion);
        let focus = gtk::EventControllerFocus::new();
        let enter = mark(true);
        focus.connect_enter(move |_| enter());
        let leave = mark(false);
        focus.connect_leave(move |_| leave());
        row.add_controller(focus);
        drag_source(&row, &card, place, &self.folding.room);
        add_keys(ctx, &row, place, &self.note);
        self.fold_keys(ctx, &row, name);
        self.rows
            .borrow_mut()
            .push((row.clone(), place, Kind::Group));
        self.names.borrow_mut().push((name.to_owned(), editable));
        self.groups.borrow_mut().push(GroupFold {
            id: name.to_owned(),
            title: title.clone(),
            index,
            row: row.clone(),
            inner,
            chevron,
        });
        row
    }

    /// The keys that fold the card of group `name` on its `row`: ← folds and → unfolds (the
    /// other way round from right to left), − folds and + unfolds, as GTK's expanders do.
    fn fold_keys(&self, ctx: &Rc<Ctx>, row: &gtk::ListBoxRow, name: &str) {
        let keys = gtk::EventControllerKey::new();
        let weak = Rc::downgrade(ctx);
        let me = self.me.clone();
        let id = name.to_owned();
        keys.connect_key_pressed(move |controller, pressed, _, modifiers| {
            let (Some(ctx), Some(lane)) = (weak.upgrade(), me.upgrade()) else {
                return glib::Propagation::Proceed;
            };
            if !(modifiers
                & gtk::accelerator_get_default_mod_mask()
                & !gdk::ModifierType::SHIFT_MASK)
                .is_empty()
            {
                return glib::Propagation::Proceed;
            }
            // Only on the card itself: not while its name is edited or a member has the focus.
            let on_card = controller
                .widget()
                .and_then(|row| row.root())
                .and_then(|root| root.focus())
                .zip(controller.widget())
                .is_some_and(|(focus, row)| focus == row);
            if !on_card {
                return glib::Propagation::Proceed;
            }
            let rtl = controller
                .widget()
                .is_some_and(|row| row.direction() == gtk::TextDirection::Rtl);
            let fold = match pressed {
                gdk::Key::minus | gdk::Key::KP_Subtract => true,
                gdk::Key::plus | gdk::Key::KP_Add => false,
                gdk::Key::Left | gdk::Key::KP_Left => !rtl,
                gdk::Key::Right | gdk::Key::KP_Right => rtl,
                _ => return glib::Propagation::Proceed,
            };
            if lane.shows_open(&id) == fold {
                lane.set_folded(&ctx, &id, fold);
            }
            glib::Propagation::Stop
        });
        row.add_controller(keys);
    }
}
