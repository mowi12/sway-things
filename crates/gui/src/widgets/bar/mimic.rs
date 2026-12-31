// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The preview's waybar: the widgets waybar builds, with its names and classes, so the bar's own
//! stylesheet draws them, over a slice of the wallpaper.
//!
//! waybar puts each module in a `widget` (an event box) in the box of its lane
//! (`.modules-left`); a module is a label named after it (`#clock`, `#custom-media`, with the part
//! after `#` as its class), the workspaces a box of buttons, a group a box named after it with
//! the `widget`s of its members; a drawer has all but its first member in a revealer, which opens
//! while the pointer is over it or while the lanes point at the group. Items that only show while something happens (the binding mode, the
//! privacy dots) are left out, as on a quiet desktop. A command of the user's never runs here:
//! its item shows its format, or its name.
//!
//! The stylesheet ([`sway_things_core::bar::preview`]) is loaded into a provider of the preview
//! above the user's own `gtk.css`, after a rule that takes every property of the preview's
//! widgets back to its initial value, so neither the app's theme nor the user's GTK theme reaches
//! them; what GTK 4 can't parse is skipped quietly.

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use gtk::prelude::*;
use gtk::subclass::prelude::*;
use gtk::{gio, glib};
use sway_things_core::bar::catalog::Present;
use sway_things_core::bar::preview::css_name;
use sway_things_core::bar::{Modules, catalog, groups, kind_of, modules::members};
use sway_things_core::home;
use sway_things_core::registry::wallpaper::IMAGE;
use sway_things_core::registry::{Registry, Value};
use sway_things_core::wallpaper::{self, COLLECTION};

use super::preview::{OPENS, has_icon_glyph, item_drawn, item_missing, item_title, spoken};
use super::{Ctx, dialog};
use crate::i18n::trf;

/// The class waybar gives the widget of every module; a group's box has none.
const MODULE: &str = "module";
/// How deep groups in groups are followed.
const MAX_DEPTH: u8 = 8;

mod imp {
    use std::cell::{Cell, RefCell};

    use gtk::glib;
    use gtk::prelude::*;
    use gtk::subclass::prelude::*;

    /// A module's `widget`, as waybar's event box is named in CSS.
    #[derive(Debug, Default)]
    pub struct ModuleBox {
        /// The module's name.
        pub module: RefCell<String>,
        /// What it shows, in words.
        pub shown: RefCell<String>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for ModuleBox {
        const NAME: &'static str = "StBarModule";
        type Type = super::ModuleBox;
        type ParentType = gtk::Box;

        fn class_init(class: &mut Self::Class) {
            class.set_css_name("widget");
        }
    }

    impl ObjectImpl for ModuleBox {}

    // A box only passes the focus on to its children; an item of the preview takes it itself,
    // so Tab goes from item to item.
    impl WidgetImpl for ModuleBox {
        fn grab_focus(&self) -> bool {
            let widget = self.obj();
            if !widget.is_focusable() {
                return self.parent_grab_focus();
            }
            match widget.root() {
                Some(root) => {
                    root.set_focus(Some(&*widget));
                    widget.is_focus()
                }
                None => false,
            }
        }

        fn focus(&self, direction: gtk::DirectionType) -> bool {
            let widget = self.obj();
            if !widget.is_focusable() {
                return self.parent_focus(direction);
            }
            !widget.is_focus() && self.grab_focus()
        }
    }
    impl BoxImpl for ModuleBox {}

    #[derive(Debug, Default)]
    pub struct TurnedLabel {
        /// What it shows.
        pub text: RefCell<String>,
        /// Whether it is read upward, else downward.
        pub upward: Cell<bool>,
    }

    impl TurnedLabel {
        /// The text as it is drawn, and its width and height before it is turned.
        fn layout(&self) -> (gtk::pango::Layout, i32, i32) {
            let layout = self.obj().create_pango_layout(Some(&self.text.borrow()));
            let (width, height) = layout.pixel_size();
            (layout, width, height)
        }
    }

    #[glib::object_subclass]
    impl ObjectSubclass for TurnedLabel {
        const NAME: &'static str = "StBarTurnedLabel";
        type Type = super::TurnedLabel;
        type ParentType = gtk::Widget;

        fn class_init(class: &mut Self::Class) {
            class.set_css_name("label");
        }
    }

    impl ObjectImpl for TurnedLabel {}

    impl WidgetImpl for TurnedLabel {
        fn measure(&self, orientation: gtk::Orientation, _: i32) -> (i32, i32, i32, i32) {
            let (_, width, height) = self.layout();
            let size = if orientation == gtk::Orientation::Vertical {
                width
            } else {
                height
            };
            (size, size, -1, -1)
        }

        fn snapshot(&self, snapshot: &gtk::Snapshot) {
            let widget = self.obj();
            let (layout, width, height) = self.layout();
            #[expect(clippy::cast_precision_loss, reason = "the size of a label")]
            let half = |size: i32| size as f32 / 2.0;
            snapshot.save();
            snapshot.translate(&gtk::graphene::Point::new(
                half(widget.width()),
                half(widget.height()),
            ));
            snapshot.rotate(if self.upward.get() { -90.0 } else { 90.0 });
            snapshot.translate(&gtk::graphene::Point::new(-half(width), -half(height)));
            snapshot.append_layout(&layout, &widget.color());
            snapshot.restore();
        }
    }
}

glib::wrapper! {
    /// A module's `widget` in the preview: a box named `widget` in CSS.
    pub struct ModuleBox(ObjectSubclass<imp::ModuleBox>)
        @extends gtk::Box, gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget, gtk::Orientable;
}

impl ModuleBox {
    /// An empty `widget` for module `name`.
    fn new(name: &str) -> Self {
        let widget: Self = glib::Object::new();
        widget.imp().module.replace(name.to_owned());
        widget
    }

    /// The name of its module.
    pub(super) fn module(&self) -> String {
        self.imp().module.borrow().clone()
    }

    /// What it shows, in words.
    fn shown(&self) -> String {
        self.imp().shown.borrow().clone()
    }
}

glib::wrapper! {
    /// A text turned by 90 degrees, which GTK 4's own label can't be: a `label` in CSS, whose
    /// font, color and padding it takes as GTK 3 gives them to a label with an angle.
    pub struct TurnedLabel(ObjectSubclass<imp::TurnedLabel>)
        @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl TurnedLabel {
    /// `text`, read upward or downward.
    fn new(text: &str, upward: bool) -> Self {
        let label: Self = glib::Object::new();
        label.imp().text.replace(text.to_owned());
        label.imp().upward.set(upward);
        label
    }
}

/// The rule before the bar's stylesheet: every property of the preview's widgets at its initial
/// value (inherited ones from the root), as in a waybar without a GTK theme.
pub(super) fn reset(root: &str) -> String {
    format!(".{root}, .{root} * {{ all: unset; }}\n")
}

/// The rule after it: the item with the keyboard focus, and the one whose row is under the
/// pointer, are outlined in the color of the bar's text, inside their place, since the bar ends
/// right above and below it.
pub(super) fn focus_ring(root: &str) -> String {
    format!(
        ".{root} widget:focus-visible {{ outline: 2px solid currentColor; \
         outline-offset: -2px; border-radius: 12px; }}\n\
         .{root} widget.{marked} {{ outline: 2px solid currentColor; \
         outline-offset: -2px; border-radius: 12px; }}\n",
        marked = super::MARKED
    )
}

/// A provider for the preview's stylesheet, above the user's own `gtk.css`, removed again when
/// `widget` is destroyed. What GTK 4 can't parse in it is skipped without a warning.
pub(super) fn provider_for(widget: &impl IsA<gtk::Widget>) -> gtk::CssProvider {
    let provider = gtk::CssProvider::new();
    provider.connect_parsing_error(|provider, _, _| {
        provider.stop_signal_emission_by_name("parsing-error");
    });
    if let Some(display) = gtk::gdk::Display::default() {
        gtk::style_context_add_provider_for_display(&display, &provider, crate::style::USERS_BAR);
    }
    let removed = provider.clone();
    widget.as_ref().connect_destroy(move |_| {
        if let Some(display) = gtk::gdk::Display::default() {
            gtk::style_context_remove_provider_for_display(&display, &removed);
        }
    });
    provider
}

/// The `widget` of item `name` of a lane, with whether an icon font is missing for it; `None`
/// where waybar shows nothing on a quiet desktop. A click on it, or Enter, opens the settings of
/// the item there: in a group those of the member, between the members those of the group.
/// `along` is the direction of the bar.
pub(super) fn item(
    ctx: &Rc<Ctx>,
    modules: &Modules,
    name: &str,
    along: gtk::Orientation,
) -> Option<(ModuleBox, bool)> {
    let mut iconless = false;
    let (widget, _) = module(&ctx.present(), modules, name, (along, 0), &mut iconless)?;
    make_button(ctx, modules, &widget);
    let click = gtk::GestureClick::new();
    click.set_button(gtk::gdk::BUTTON_PRIMARY);
    let weak = Rc::downgrade(ctx);
    // One gesture for the whole item, so that a drag pans a wide bar from any of them.
    click.connect_released(move |gesture, _, x, y| {
        let (Some(ctx), Some(widget)) = (weak.upgrade(), gesture.widget()) else {
            return;
        };
        let hit = widget
            .pick(x, y, gtk::PickFlags::DEFAULT)
            .and_then(|hit| {
                hit.clone()
                    .downcast::<ModuleBox>()
                    .ok()
                    .or_else(|| hit.ancestor(ModuleBox::static_type()).and_downcast())
            })
            .or_else(|| widget.downcast::<ModuleBox>().ok());
        if let Some(hit) = hit {
            dialog::open(&ctx, hit.upcast_ref(), &hit.module());
        }
    });
    widget.add_controller(click);
    Some((widget, iconless))
}

/// Has the keyboard reach `widget` and open its settings, or if it is a group, its members.
fn make_button(ctx: &Rc<Ctx>, modules: &Modules, widget: &ModuleBox) {
    let (name, shown) = (widget.module(), widget.shown());
    let title = item_title(modules, &name);
    let shown = if shown.is_empty() {
        title.clone()
    } else {
        shown
    };
    let described = trf(OPENS, &[("item", &title), ("value", &shown)]);
    widget.set_tooltip_text(Some(&described));
    let members = modules_in(widget.upcast_ref());
    if !members.is_empty() {
        widget.set_accessible_role(gtk::AccessibleRole::Group);
        widget.update_property(&[gtk::accessible::Property::Label(&title)]);
        for member in &members {
            make_button(ctx, modules, member);
        }
        return;
    }
    widget.set_focusable(true);
    widget.set_accessible_role(gtk::AccessibleRole::Button);
    widget.update_property(&[gtk::accessible::Property::Label(&described)]);
    let keys = gtk::EventControllerKey::new();
    let weak = Rc::downgrade(ctx);
    keys.connect_key_pressed(move |controller, key, _, _| {
        use gtk::gdk::Key;
        if matches!(
            key,
            Key::Return | Key::KP_Enter | Key::space | Key::KP_Space
        ) {
            if let (Some(ctx), Some(widget)) = (weak.upgrade(), controller.widget()) {
                dialog::open(&ctx, &widget, &name);
            }
            return glib::Propagation::Stop;
        }
        glib::Propagation::Proceed
    });
    widget.add_controller(keys);
}

/// The modules in `widget`, without those in them.
fn modules_in(widget: &gtk::Widget) -> Vec<ModuleBox> {
    let mut found = Vec::new();
    let mut child = widget.first_child();
    while let Some(current) = child {
        child = current.next_sibling();
        match current.downcast::<ModuleBox>() {
            Ok(module) => found.push(module),
            Err(other) => found.extend(modules_in(&other)),
        }
    }
    found
}

/// A waybar window of the bar's items `lanes` (left, center, right), at the top, drawn by the
/// rules of the class `class`: what a card of a look shows, built as the preview builds it, but
/// not to be clicked. `spacing` is waybar's space between items, `height` its height.
pub(super) fn mini_bar(
    present: &Present,
    modules: &Modules,
    lanes: [&[String]; 3],
    class: &str,
    spacing: i32,
    height: i32,
) -> gtk::Box {
    let root = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    root.add_css_class(class);
    root.add_css_class("top");
    root.add_css_class("st-bar-picture");
    root.set_can_target(false);
    root.set_size_request(-1, height);
    let center = gtk::CenterBox::new();
    center.set_hexpand(true);
    let mut iconless = false;
    let boxes = [
        (lanes[0], "modules-left"),
        (lanes[1], "modules-center"),
        (lanes[2], "modules-right"),
    ]
    .map(|(names, lane)| {
        let items = gtk::Box::new(gtk::Orientation::Horizontal, spacing);
        items.add_css_class(lane);
        for name in names {
            if let Some((widget, _)) = module(
                present,
                modules,
                name,
                (gtk::Orientation::Horizontal, 0),
                &mut iconless,
            ) {
                items.append(&widget);
            }
        }
        items
    });
    let [left, middle, right] = boxes;
    center.set_start_widget(Some(&left));
    center.set_center_widget(Some(&middle));
    center.set_end_widget(Some(&right));
    root.append(&center);
    root
}

/// The `widget` of module `name` and the text it shows, in a box in the direction `along`, at
/// `depth` in groups; none for one that can't work here, as `present` says.
fn module(
    present: &Present,
    modules: &Modules,
    name: &str,
    (along, depth): (gtk::Orientation, u8),
    iconless: &mut bool,
) -> Option<(ModuleBox, String)> {
    let kind = kind_of(name);
    if depth > MAX_DEPTH
        || item_missing(present, name).is_some()
        || matches!(kind, "sway/mode" | "privacy")
    {
        return None;
    }
    let definition = modules.definition(name);
    let (id, class) = css_name(name);
    let outer = ModuleBox::new(name);
    // Its content fills the bar across.
    outer.set_orientation(along);
    let (content, shown): (gtk::Widget, String) = if kind.starts_with("group/") {
        group(
            present,
            modules,
            definition.as_ref(),
            (along, depth),
            iconless,
        )
    } else {
        match kind {
            "sway/workspaces" => workspaces(definition.as_ref(), along, iconless),
            "tray" => {
                let spacing = definition
                    .as_ref()
                    .and_then(|definition| definition.get("spacing")?.as_i64())
                    .and_then(|spacing| i32::try_from(spacing.clamp(0, 64)).ok())
                    .unwrap_or(0);
                let size = icon_size(definition.as_ref(), "icon-size");
                let tray = gtk::Box::new(along, spacing);
                tray.add_css_class(MODULE);
                // Two apps: signs no other item of the bar has.
                for icon in ["st-app-window-symbolic", "mail-unread-symbolic"] {
                    let image = gtk::Image::from_icon_name(icon);
                    image.set_pixel_size(size);
                    tray.append(&image);
                }
                (tray.upcast(), String::new())
            }
            "image" => {
                // Its picture comes from a path or a command, which the preview doesn't read.
                let holder = gtk::Box::new(gtk::Orientation::Horizontal, 0);
                holder.add_css_class(MODULE);
                let image = gtk::Image::from_icon_name("pan-start-symbolic");
                image.set_pixel_size(icon_size(definition.as_ref(), "size"));
                holder.append(&image);
                (holder.upcast(), String::new())
            }
            _ => {
                let text = if kind.starts_with("custom/") {
                    catalog::custom_sample(name, definition.as_ref())
                } else {
                    item_drawn(modules, name).unwrap_or_else(|| item_title(modules, name))
                };
                // A module without text (an alert while all is well) is hidden, as in waybar.
                if text.is_empty() {
                    return None;
                }
                let label = turned_or_flat(&text, definition.as_ref(), iconless);
                label.add_css_class(MODULE);
                if let Some(classes) = catalog::custom_classes(name) {
                    for class in classes {
                        label.add_css_class(class);
                    }
                }
                if kind == "battery" {
                    label.add_css_class("discharging");
                    if let Some(state) = battery_state(definition.as_ref(), &text) {
                        label.add_css_class(&state);
                    }
                }
                (label, spoken(&text))
            }
        }
    };
    content.set_widget_name(&id);
    if let Some(class) = class {
        content.add_css_class(&class);
    }
    outer.append(&content);
    outer.imp().shown.replace(shown.clone());
    Some((outer, shown))
}

/// A group's box with the `widget`s of its members (at `depth`) and the text they show, as waybar
/// builds it: a drawer puts all members but the first in a revealer with the class `drawer`,
/// before the first one when it opens toward the left, and gives them its children's class. The
/// drawer opens while the pointer is over the group.
fn group(
    present: &Present,
    modules: &Modules,
    definition: Option<&serde_json::Map<String, serde_json::Value>>,
    (around, depth): (gtk::Orientation, u8),
    iconless: &mut bool,
) -> (gtk::Widget, String) {
    use gtk::Orientation::{Horizontal, Vertical};
    // Without an orientation, waybar puts the members across what the group is in.
    let along = match definition.and_then(|definition| definition.get("orientation")?.as_str()) {
        Some("inherit") => around,
        Some("horizontal") => Horizontal,
        Some("vertical") => Vertical,
        _ if around == Vertical => Horizontal,
        _ => Vertical,
    };
    let group = gtk::Box::new(along, 0);
    let members = definition.map(members).unwrap_or_default();
    let drawer = definition.and_then(groups::drawer);
    let mut words = Vec::new();
    let mut add = |into: &gtk::Box, member: &str, class: Option<&str>| {
        if let Some((widget, text)) = module(present, modules, member, (along, depth + 1), iconless)
        {
            if let Some(class) = class {
                widget.add_css_class(class);
            }
            into.append(&widget);
            if !text.is_empty() {
                words.push(text);
            }
        }
    };
    let Some(drawer) = drawer else {
        for member in &members {
            add(&group, member, None);
        }
        return (group.upcast(), words.join(" "));
    };
    let class = definition
        .and_then(|definition| definition.get("drawer")?.get("children-class")?.as_str())
        .unwrap_or(groups::CHILDREN_CLASS)
        .to_owned();
    let revealer = gtk::Revealer::new();
    revealer.add_css_class("drawer");
    revealer.set_transition_type(match (along, drawer.to_left) {
        (Vertical, true) => gtk::RevealerTransitionType::SlideUp,
        (Vertical, false) => gtk::RevealerTransitionType::SlideDown,
        (_, true) => gtk::RevealerTransitionType::SlideLeft,
        (_, false) => gtk::RevealerTransitionType::SlideRight,
    });
    revealer.set_transition_duration(drawer.duration.min(groups::MAX_DURATION));
    let hidden = gtk::Box::new(along, 0);
    revealer.set_child(Some(&hidden));
    let leader = gtk::Box::new(along, 0);
    if let Some(first) = members.first() {
        add(&leader, first, None);
    }
    for member in members.iter().skip(1) {
        add(&hidden, member, Some(&class));
    }
    if drawer.to_left {
        group.append(&revealer);
    }
    while let Some(child) = leader.first_child() {
        leader.remove(&child);
        group.append(&child);
    }
    if !drawer.to_left {
        group.append(&revealer);
    }
    let motion = gtk::EventControllerMotion::new();
    {
        let revealer = revealer.downgrade();
        motion.connect_enter(move |_, _, _| {
            if let Some(revealer) = revealer.upgrade() {
                revealer.set_reveal_child(true);
            }
        });
    }
    {
        let revealer = revealer.downgrade();
        motion.connect_leave(move |motion| {
            let marked = motion
                .widget()
                .and_then(|widget| widget.parent())
                .is_some_and(|outer| outer.has_css_class(super::MARKED));
            if let Some(revealer) = revealer.upgrade() {
                revealer.set_reveal_child(marked);
            }
        });
    }
    group.add_controller(motion);
    (group.upcast(), words.join(" "))
}

/// The revealer of the drawer of item `widget` of the preview (its `widget` box), if it is one.
pub(super) fn drawer_of(widget: &gtk::Widget) -> Option<gtk::Revealer> {
    let group = widget.first_child()?;
    let mut child = group.first_child();
    while let Some(current) = child {
        if let Ok(revealer) = current.clone().downcast::<gtk::Revealer>() {
            return Some(revealer);
        }
        child = current.next_sibling();
    }
    None
}

/// The workspaces: three buttons, the first one focused, each as the definition's format shows
/// it; with what they show.
fn workspaces(
    definition: Option<&serde_json::Map<String, serde_json::Value>>,
    along: gtk::Orientation,
    iconless: &mut bool,
) -> (gtk::Widget, String) {
    let workspaces = gtk::Box::new(along, 0);
    workspaces.add_css_class(MODULE);
    let mut words = Vec::new();
    for (index, number) in ["1", "2", "3"].into_iter().enumerate() {
        let focused = index == 0;
        let text = catalog::workspace_label(definition, number, focused);
        let button = gtk::Button::new();
        button.set_child(Some(&label(&text, iconless)));
        button.set_can_target(false);
        button.set_focusable(false);
        if focused {
            button.add_css_class("focused");
            button.add_css_class("visible");
        }
        workspaces.append(&button);
        words.push(text);
    }
    (workspaces.upcast(), spoken(&words.join(" ")))
}

/// A label of the preview showing `text` as plain text; notes in `iconless` when its icon glyphs
/// can't be drawn.
fn label(text: &str, iconless: &mut bool) -> gtk::Label {
    let label = gtk::Label::new(Some(text));
    if has_icon_glyph(text) {
        *iconless |= label.create_pango_layout(Some(text)).unknown_glyphs_count() > 0;
    }
    label
}

/// The label of a module that shows `text`, turned and justified as its definition says
/// (`rotate`, `justify`).
fn turned_or_flat(
    text: &str,
    definition: Option<&serde_json::Map<String, serde_json::Value>>,
    iconless: &mut bool,
) -> gtk::Widget {
    let option = |key: &str| definition.and_then(|definition| definition.get(key));
    let label = label(text, iconless);
    let upward = match option("rotate").and_then(serde_json::Value::as_u64) {
        Some(90) => true,
        Some(270) => false,
        _ => {
            if let Some(justify) = option("justify").and_then(|justify| justify.as_str()) {
                crate::widgets::text::justify_like_waybar(&label, justify);
            }
            return label.upcast();
        }
    };
    TurnedLabel::new(text, upward).upcast()
}

/// The icon size option `key` of a definition, 16 by default.
fn icon_size(definition: Option<&serde_json::Map<String, serde_json::Value>>, key: &str) -> i32 {
    definition
        .and_then(|definition| definition.get(key)?.as_i64())
        .and_then(|size| i32::try_from(size.clamp(8, 64)).ok())
        .unwrap_or(16)
}

/// The class of the state a battery showing `text` (its first number, the charge) is in, as
/// waybar picks it: of the `states` whose value is at least the charge, the lowest.
fn battery_state(
    definition: Option<&serde_json::Map<String, serde_json::Value>>,
    text: &str,
) -> Option<String> {
    let digits: String = text
        .chars()
        .skip_while(|char| !char.is_ascii_digit())
        .take_while(char::is_ascii_digit)
        .collect();
    let charge: i64 = digits.parse().ok()?;
    definition?
        .get("states")?
        .as_object()?
        .iter()
        .filter_map(|(state, value)| Some((state, value.as_i64()?)))
        .filter(|(_, value)| *value >= charge)
        .min_by_key(|(_, value)| *value)
        .map(|(state, _)| state.clone())
}

thread_local! {
    /// The wallpapers read so far, by path; `None` for one that can't be read.
    static WALLPAPERS: RefCell<HashMap<PathBuf, Option<gtk::gdk_pixbuf::Pixbuf>>> =
        RefCell::new(HashMap::new());
}

/// The picture the wallpaper settings show on every output, if one is known: the current picture
/// of its collection, or its image.
pub(super) fn wallpaper_picture(ctx: &Ctx) -> Option<PathBuf> {
    let registry = Registry::builtin();
    let text = |key| match ctx.model().view(registry.get(key)?, None)?.value {
        Value::Text(text) if !text.is_empty() => Some(text),
        _ => None,
    };
    if text(COLLECTION).is_some() {
        let state = ctx.model().state()?;
        return wallpaper::current(&state.paths().wallpaper_link(None));
    }
    text(IMAGE).map(|image| home::expand(&image, Some(&glib::home_dir())))
}

/// Draws `picture` in `area` as the top (or with `bottom`, the bottom) of a screen as wide as
/// the area, which the picture covers as swaybg's `fill` does; the area is hidden, so the
/// stand-in shows, without a picture or while it is read.
pub(super) fn draw_wallpaper(area: &gtk::DrawingArea, picture: Option<&Path>, bottom: bool) {
    let Some(path) = picture.map(Path::to_path_buf) else {
        area.set_visible(false);
        return;
    };
    let draw = move |area: &gtk::DrawingArea, pixbuf: Option<gtk::gdk_pixbuf::Pixbuf>| {
        let Some(pixbuf) = pixbuf else {
            area.set_visible(false);
            return;
        };
        area.set_visible(true);
        area.set_draw_func(move |_, cairo, width, height| {
            let (width, height) = (f64::from(width), f64::from(height));
            // A screen of 16:9 as wide as the area.
            let screen = width * 9.0 / 16.0;
            let (picture_width, picture_height) = (
                f64::from(pixbuf.width().max(1)),
                f64::from(pixbuf.height().max(1)),
            );
            let scale = (width / picture_width).max(screen / picture_height);
            let x = (width - picture_width * scale) / 2.0;
            let mut y = (screen - picture_height * scale) / 2.0;
            if bottom {
                y += height - screen;
            }
            cairo.translate(x, y);
            cairo.scale(scale, scale);
            cairo.set_source_pixbuf(&pixbuf, 0.0, 0.0);
            crate::draw::done(cairo.paint());
        });
        area.queue_draw();
    };
    let known = WALLPAPERS.with(|cache| cache.borrow().get(&path).cloned());
    if let Some(pixbuf) = known {
        draw(area, pixbuf);
        return;
    }
    area.set_visible(false);
    let weak = area.downgrade();
    glib::spawn_future_local(async move {
        let read = {
            let path = path.clone();
            gio::spawn_blocking(move || {
                let pixbuf =
                    gtk::gdk_pixbuf::Pixbuf::from_file_at_scale(&path, 1920, 1920, true).ok()?;
                Some((
                    pixbuf.width(),
                    pixbuf.height(),
                    pixbuf.rowstride(),
                    pixbuf.has_alpha(),
                    pixbuf.read_pixel_bytes(),
                ))
            })
            .await
        };
        let pixbuf = read
            .ok()
            .flatten()
            .map(|(width, height, stride, alpha, bytes)| {
                gtk::gdk_pixbuf::Pixbuf::from_bytes(
                    &bytes,
                    gtk::gdk_pixbuf::Colorspace::Rgb,
                    alpha,
                    8,
                    width,
                    height,
                    stride,
                )
            });
        WALLPAPERS.with(|cache| cache.borrow_mut().insert(path, pixbuf.clone()));
        if let Some(area) = weak.upgrade() {
            draw(&area, pixbuf);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_battery_is_in_the_lowest_state_above_its_charge() {
        let definition = serde_json::json!({"states": {"good": 95, "warning": 30, "critical": 10}});
        let definition = definition.as_object();
        assert_eq!(battery_state(definition, "80%"), Some("good".to_owned()));
        assert_eq!(
            battery_state(definition, "x 25 %"),
            Some("warning".to_owned())
        );
        assert_eq!(battery_state(definition, "100%"), None);
        assert_eq!(battery_state(None, "80%"), None);
    }
}
