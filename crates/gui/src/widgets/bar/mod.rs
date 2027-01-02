// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The Bar page's own parts, which [`PageView`](super::PageView) adds to the rows built from the
//! registry:
//!
//! - above the rows: the preview of the bar with a text summary ([`preview`]), which stays in view
//!   while the page scrolls, the card of the bar program with how the bar runs ([`backend`], [`status`]), the dialog that sets one up ([`setup`]), which the window asks to keep ([`keep`]), and the one that goes back to an earlier bar ([`earlier`]);
//! - in place of the item lists' rows: three lanes of items ([`lanes`]), which move by
//!   dragging, with Alt and the arrow keys or from each item's menu, get items from the picker
//!   ([`picker`]) and open an item's settings ([`dialog`], [`script`] for a command of the
//!   user's);
//! - above the height: the sizes; above the colors: the presets as cards ([`presets`]);
//! - below the displays: a check button per display; below the text color: its contrast; below
//!   the status command: the files Sway Things writes ([`files`]).
//!
//! The parts share a [`Ctx`] while the page is built: the model, and the changes Ctrl+Z (or a
//! note's _Undo_, [`Toast`](super::note::Note)) takes back.

mod backend;
mod dialog;
mod earlier;
mod files;
mod fonts;
mod keep;
mod lanes;
mod mimic;
mod outcome;
mod picker;
mod presets;
mod preview;
mod script;
mod setup;
mod status;
mod thumb;

pub use self::keep::follow as ask_to_keep;

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use crate::model::BarChange;
use gtk::prelude::*;
use gtk::{gio, glib};
use sway_things_core::bar::catalog::Present;
use sway_things_core::bar::fresh::fresh;
use sway_things_core::bar::preview::{Scoped, UserCss};
use sway_things_core::bar::templates;
use sway_things_core::bar::{Modules, style};
use sway_things_core::notifications::Daemon;
use sway_things_core::registry::{Registry, Setting, Value, bar as keys};
use sway_things_core::theme;
use sway_things_core::view::Source;

use super::SettingRow;
use crate::i18n::{Msg, msg, tr, trf};
use crate::model::Model;
use crate::widgets::message;
use sway_things_ui::{Check, Segments};

/// One step Ctrl+Z takes back: the settings it changed with their values before, `None` where
/// nothing was stored.
type Step = Vec<(&'static str, Option<Value>)>;

/// The class of the item of the preview the lanes point at.
pub(crate) const MARKED: &str = "st-bar-marked";

/// What the parts of one Bar page share.
#[derive(Debug)]
pub(crate) struct Ctx {
    model: Model,
    /// The steps Ctrl+Z takes back, each with the module definitions before it, where it
    /// changed them too (groups).
    undo: RefCell<Vec<(Step, Option<Modules>)>>,
    anchors: RefCell<Vec<(&'static str, gtk::Widget)>>,
    /// The widget that says what happened to a screen reader: the lanes.
    voice: RefCell<glib::WeakRef<gtk::Widget>>,
    /// The items of the preview by name, to mark the one the lanes point at.
    shown: RefCell<Vec<(String, glib::WeakRef<gtk::Widget>)>>,
    /// The item the lanes point at (a group under the pointer or with the focus there).
    marked: RefCell<Option<String>>,
    /// The module definitions the parts show, read once until the main loop is idle.
    shown_modules: RefCell<Option<Rc<Modules>>>,
    /// The user's own stylesheet the parts show, read once like the module definitions.
    shown_user_css: RefCell<Option<Rc<Option<UserCss>>>>,
    /// The stylesheets of the preview and the looks as confined last, for
    /// [`BarController::preset_css`](crate::model::BarController::preset_css).
    scoped: RefCell<Scoped>,
    /// What the modules and the templates need that is there, checked off the main loop when
    /// the page is built ([`Ctx::check_present`]); everything counts as there before.
    present: RefCell<Rc<Present>>,
    /// The notification daemon in use, checked with it: which bell the picker offers.
    daemon: Cell<Option<Daemon>>,
    /// What draws again once that check is done.
    when_checked: WhenChecked,
}

/// The parts that draw again once [`Ctx::present`] was checked.
#[derive(Default)]
struct WhenChecked(RefCell<Vec<Rc<dyn Fn()>>>);

impl std::fmt::Debug for WhenChecked {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "WhenChecked({} parts)", self.0.borrow().len())
    }
}

thread_local! {
    /// The parts of the Bar page being built.
    static BUILDING: RefCell<Option<Rc<Ctx>>> = const { RefCell::new(None) };
}

impl Ctx {
    /// The context of the page being built, made on first use.
    fn current(model: &Model) -> Rc<Self> {
        BUILDING.with(|building| {
            building
                .borrow_mut()
                .get_or_insert_with(|| {
                    // What the parts show of the bar's files is read off the main context, and
                    // again after each change.
                    model.bar().follow();
                    let ctx = Rc::new(Self {
                        model: model.clone(),
                        undo: RefCell::new(Vec::new()),
                        anchors: RefCell::new(Vec::new()),
                        voice: RefCell::new(glib::WeakRef::new()),
                        shown: RefCell::new(Vec::new()),
                        marked: RefCell::new(None),
                        shown_modules: RefCell::new(None),
                        shown_user_css: RefCell::new(None),
                        scoped: RefCell::new(Scoped::default()),
                        present: RefCell::new(Rc::new(Present::default())),
                        daemon: Cell::new(None),
                        when_checked: WhenChecked::default(),
                    });
                    ctx.suggest();
                    // A bar that took the place of the user's own is kept in a banner of the
                    // window: from then on, Ctrl+Z takes it back.
                    let weak = Rc::downgrade(&ctx);
                    model.connect_changed(move |model| {
                        if let Some(ctx) = weak.upgrade()
                            && let Some(before) = model.bar().take_replaced()
                        {
                            ctx.remember_with(before.values, before.modules);
                        }
                    });
                    ctx
                })
                .clone()
        })
    }

    /// The model.
    pub(crate) fn model(&self) -> &Model {
        &self.model
    }

    /// The value of bar setting `key` in effect, or that of the bar suggested while none is set up.
    pub(crate) fn value(&self, key: &str) -> Option<Value> {
        if let Some(suggested) = self.model.bar().suggested()
            && let Some((_, Some(value))) = suggested.values.iter().find(|(name, _)| *name == key)
        {
            return Some(value.clone());
        }
        self.set_value(key)
    }

    /// The value of bar setting `key` in effect, as its row holds it.
    fn set_value(&self, key: &str) -> Option<Value> {
        let setting = Registry::builtin().get(key)?;
        self.model.view(setting, None).map(|view| view.value)
    }

    /// The list of setting `key`.
    pub(crate) fn list(&self, key: &str) -> Vec<String> {
        match self.value(key) {
            Some(Value::List(items)) => items,
            _ => Vec::new(),
        }
    }

    /// Why setting `key` can't be changed now, if it can't.
    pub(crate) fn locked(&self, key: &str) -> Option<String> {
        let setting = Registry::builtin().get(key)?;
        self.model
            .view(setting, None)
            .and_then(|view| view.locked.map(|locked| locked.text().translated()))
    }

    /// Whether the settings can be written: the include line is there.
    pub(crate) fn writable(&self) -> bool {
        self.model.status().is_some_and(|status| status.is_active())
    }

    /// What `keys` hold now, to take a change of them back.
    pub(crate) fn snapshot(&self, keys: &[&'static str]) -> Step {
        keys.iter()
            .filter_map(|key| {
                let setting = Registry::builtin().get(key)?;
                let view = self.model.view(setting, None)?;
                let stored = matches!(view.source, Source::Stored { .. });
                Some((*key, stored.then_some(view.value)))
            })
            .collect()
    }

    /// Remembers `step` for Ctrl+Z.
    pub(crate) fn remember(&self, step: Step) {
        self.remember_with(step, None);
    }

    /// Remembers `step` for Ctrl+Z, with `modules`, the module definitions before it.
    pub(crate) fn remember_with(&self, step: Step, modules: Option<Modules>) {
        // The _Undo_ of a note takes the last change back, which is this one now.
        if let Some(part) = self.voice.borrow().upgrade() {
            super::note::close(&part);
        }
        let mut undo = self.undo.borrow_mut();
        undo.push((step, modules));
        // A long session of changes needs no endless history.
        if undo.len() > 50 {
            undo.remove(0);
        }
    }

    /// Takes the last change back. Says whether there was one. Not while a new bar waits to be
    /// kept, as only _Revert_ takes that back.
    pub(crate) fn undo(&self) -> bool {
        if self.model.bar().trial().is_some() {
            return false;
        }
        let Some((step, modules)) = self.undo.borrow_mut().pop() else {
            return false;
        };
        self.model.bar().apply(BarChange {
            values: step,
            modules,
        });
        true
    }

    /// Lets `widget` say what happens on the page to a screen reader.
    pub(crate) fn set_voice(&self, widget: &impl IsA<gtk::Widget>) {
        self.voice.replace(widget.as_ref().downgrade());
    }

    /// Says `text` to a screen reader.
    pub(crate) fn announce(&self, text: &str) {
        if let Some(widget) = self.voice.borrow().upgrade() {
            sway_things_ui::announce(&widget, text, gtk::AccessibleAnnouncementPriority::Medium);
        }
    }

    /// The module definitions of the bar as last read or stored; none while `bar.jsonc` can't
    /// be read or before it was read.
    pub(crate) fn modules(&self) -> Modules {
        if let Some(suggested) = self.model.bar().suggested() {
            return suggested.modules.clone();
        }
        self.model
            .bar()
            .modules()
            .and_then(Result::ok)
            .unwrap_or_default()
    }

    /// The module definitions the parts show when the model changed, like [`Self::modules`]
    /// but read once for all of them: kept until the main loop turns to its next source,
    /// before anything else runs. A change of the page reads them with [`Self::modules`].
    pub(crate) fn shown_modules(self: &Rc<Self>) -> Rc<Modules> {
        self.kept(|ctx| &ctx.shown_modules, Self::modules)
    }

    /// The user's own stylesheet the parts show when the model changed, read once for all of
    /// them like [`Self::shown_modules`].
    pub(crate) fn shown_user_css(self: &Rc<Self>) -> Rc<Option<UserCss>> {
        self.kept(|ctx| &ctx.shown_user_css, |ctx| ctx.model.bar().user_css())
    }

    /// The stylesheets as confined last, for [`BarController::preset_css`](crate::model::BarController::preset_css) and
    /// [`BarController::preview_css`](crate::model::BarController::preview_css).
    pub(crate) fn scoped(&self) -> std::cell::RefMut<'_, Scoped> {
        self.scoped.borrow_mut()
    }

    /// What the modules and the templates need that is there, as far as checked.
    pub(crate) fn present(&self) -> Rc<Present> {
        Rc::clone(&self.present.borrow())
    }

    /// The notification daemon in use, as far as checked.
    pub(crate) fn daemon(&self) -> Option<Daemon> {
        self.daemon.get()
    }

    /// Checks off the main loop what the modules of the catalog and the templates need, then
    /// draws the parts that show it again.
    fn check_present(self: &Rc<Self>) {
        let chosen = crate::widgets::notifications::chosen(self.model());
        let checking = gio::spawn_blocking(move || {
            (
                Present::check(templates::programs()),
                Daemon::in_use(chosen),
            )
        });
        let weak = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            let Ok((present, daemon)) = checking.await else {
                glib::g_warning!("sway-things", "Bar: checking what the modules need stopped");
                return;
            };
            let Some(ctx) = weak.upgrade() else { return };
            ctx.present.replace(Rc::new(present));
            ctx.daemon.set(daemon);
            ctx.suggest();
            let again: Vec<_> = ctx.when_checked.0.borrow().clone();
            for refresh in again {
                refresh();
            }
        });
    }

    /// Has the page show the bar a user would start with while none is set up.
    fn suggest(&self) {
        let bar = self.model.bar();
        if let Some(files) = bar.waybar_files() {
            let none = Modules::default();
            bar.suggest(fresh(&self.present(), self.daemon(), &none, &files));
        }
    }

    /// What `cell` of the context keeps, else what `read` reads, kept until the main loop turns
    /// to its next source.
    fn kept<T: 'static>(
        self: &Rc<Self>,
        cell: fn(&Self) -> &RefCell<Option<Rc<T>>>,
        read: impl FnOnce(&Self) -> T,
    ) -> Rc<T> {
        if let Some(kept) = cell(self).borrow().as_ref() {
            return Rc::clone(kept);
        }
        let value = Rc::new(read(self));
        cell(self).replace(Some(Rc::clone(&value)));
        let weak = Rc::downgrade(self);
        glib::idle_add_local_full(glib::Priority::HIGH, move || {
            if let Some(ctx) = weak.upgrade() {
                cell(&ctx).replace(None);
            }
            glib::ControlFlow::Break
        });
        value
    }

    /// Notes the items the preview shows now, by name.
    pub(crate) fn set_shown(&self, shown: Vec<(String, gtk::Widget)>) {
        self.shown.replace(
            shown
                .into_iter()
                .map(|(name, widget)| (name, widget.downgrade()))
                .collect(),
        );
        let marked = self.marked.borrow().clone();
        self.mark(marked.as_deref());
    }

    /// Marks item `name` in the preview (a drawer opens), or with `None` none.
    pub(crate) fn mark(&self, name: Option<&str>) {
        self.marked.replace(name.map(ToOwned::to_owned));
        for (shown, widget) in self.shown.borrow().iter() {
            if let Some(widget) = widget.upgrade() {
                let on = Some(shown.as_str()) == name;
                if on {
                    widget.add_css_class(MARKED);
                } else {
                    widget.remove_css_class(MARKED);
                }
                if let Some(revealer) = mimic::drawer_of(&widget) {
                    revealer.set_reveal_child(on);
                }
            }
        }
    }

    /// Lets `widget` stand for the row of `key`, which the page doesn't show.
    fn anchor(&self, key: &'static str, widget: &impl IsA<gtk::Widget>) {
        self.anchors
            .borrow_mut()
            .push((key, widget.as_ref().clone()));
    }
}

/// Adds the parts above the rows to `body`: the caption of the preview and the card of the bar
/// program, and Ctrl+Z for the changes of the page. Returns the preview, which goes above and
/// stays in view, as nearly everything on the page changes it.
pub fn before(model: &Model, body: &gtk::Box) -> gtk::Widget {
    BUILDING.with(|building| building.replace(None));
    let ctx = Ctx::current(model);
    ctx.check_present();
    let preview = preview::Preview::new(&ctx);
    body.append(preview.caption());
    body.append(&fonts::warnings(&ctx));
    let card = backend::card(&ctx);
    body.append(&card);
    ctx.anchor(keys::BACKEND, &card);
    for part in [body, preview.widget()] {
        let shortcuts = gtk::ShortcutController::new();
        let weak = Rc::downgrade(&ctx);
        shortcuts.add_shortcut(gtk::Shortcut::new(
            gtk::ShortcutTrigger::parse_string("<Control>z"),
            Some(gtk::CallbackAction::new(move |_, _| {
                if weak.upgrade().is_some_and(|ctx| ctx.undo()) {
                    glib::Propagation::Stop
                } else {
                    glib::Propagation::Proceed
                }
            })),
        ));
        part.add_controller(shortcuts);
    }
    // While a new bar waits, only the banner decides: a change made now would be lost on Revert.
    follow(
        model,
        body,
        glib::clone!(
            #[weak]
            model,
            #[weak]
            body,
            move || {
                let waits = model.bar().trial().is_some();
                body.set_sensitive(!waits);
                body.set_tooltip_text(super::note::why_greyed_out(waits));
            }
        ),
    );
    // The page keeps its parts' context as long as it lives.
    let keep = RefCell::new(Some(ctx));
    body.connect_destroy(move |_| drop(keep.take()));
    preview.widget().clone().upcast()
}

/// The widgets that stand for the rows the page doesn't show, once it is built.
pub fn finish() -> Vec<(&'static str, gtk::Widget)> {
    BUILDING
        .with(|building| building.borrow_mut().take())
        .map(|ctx| ctx.anchors.take())
        .unwrap_or_default()
}

/// Whether the page shows setting `key` in a way of its own instead of its row.
pub fn is_hidden(key: &str) -> bool {
    matches!(
        key,
        keys::BACKEND
            | keys::TAKE_OVER
            | keys::MODULES_LEFT
            | keys::MODULES_CENTER
            | keys::MODULES_RIGHT
    )
}

/// The widgets the Bar page shows above `row`.
pub fn above(model: &Model, row: &SettingRow) -> Vec<gtk::Widget> {
    let Some(setting) = row.setting() else {
        return Vec::new();
    };
    let ctx = Ctx::current(model);
    // Blur says that it needs SwayFX, which a missing row can't.
    if setting.key() != keys::BLUR {
        shown_while_it_matters(&ctx, row);
    }
    match setting.key() {
        keys::HEIGHT => vec![sizes(&ctx)],
        keys::THEME => vec![presets::Presets::new(&ctx).widget().clone().upcast()],
        _ => Vec::new(),
    }
}

/// Whether setting `key` changes the bar that is set up now. Without one the settings of both
/// programs count, so the page shows what there is to set.
fn matters(ctx: &Ctx, key: &str) -> bool {
    let registry = Registry::builtin();
    let Some(needs) = registry.get(key).and_then(Setting::dependency) else {
        return true;
    };
    // As the rows hold it, not as a bar suggested has it.
    let Some(value) = ctx.set_value(needs.key) else {
        return true;
    };
    let no_bar =
        needs.key == keys::BACKEND && matches!(&value, Value::Choice(program) if program == "none");
    no_bar || (needs.when.holds(&value) && matters(ctx, needs.key))
}

/// Shows `row`, once in its list, only while its setting [matters]; a group goes with its
/// members, which all depend on the same setting.
fn shown_while_it_matters(ctx: &Rc<Ctx>, row: &SettingRow) {
    let Some(key) = row.setting().map(Setting::key) else {
        return;
    };
    let apply = {
        let weak = Rc::downgrade(ctx);
        let row = row.downgrade();
        move || {
            let (Some(ctx), Some(row)) = (weak.upgrade(), row.upgrade()) else {
                return;
            };
            let shown = matters(&ctx, key);
            if let Some(place) = row.parent() {
                place.set_visible(shown);
            }
            // In a group the list item holds the group's row and all its members.
            if let Some(item) = row.ancestor(gtk::ListBoxRow::static_type()) {
                item.set_visible(shown);
            }
        }
    };
    let on_parent = apply.clone();
    row.connect_parent_notify(move |_| on_parent());
    // The members of a group are put into its item after they have a parent.
    let on_root = apply.clone();
    row.connect_root_notify(move |_| on_root());
    follow(ctx.model(), row, apply);
}

/// The widgets the Bar page shows below `row`.
pub fn below(model: &Model, row: &SettingRow) -> Vec<gtk::Widget> {
    let Some(setting) = row.setting() else {
        return Vec::new();
    };
    let ctx = Ctx::current(model);
    match setting.key() {
        keys::MODULES_LEFT => {
            let lanes = lanes::Lanes::new(&ctx);
            for key in [
                keys::MODULES_LEFT,
                keys::MODULES_CENTER,
                keys::MODULES_RIGHT,
            ] {
                ctx.anchor(key, lanes.widget());
            }
            vec![lanes.widget().clone().upcast()]
        }
        keys::OUTPUTS => vec![outputs(model, row)],
        keys::TEXT => vec![contrast(&ctx)],
        keys::STATUS_COMMAND => vec![files::row(&ctx)],
        _ => Vec::new(),
    }
}

/// Like [`follow`], and calls `refresh` again once [`Ctx::present`] was checked: for a part
/// that shows whether its items can work here.
#[track_caller]
pub(crate) fn follow_present(
    ctx: &Rc<Ctx>,
    widget: &impl IsA<gtk::Widget>,
    refresh: impl Fn() + 'static,
) {
    let refresh: Rc<dyn Fn()> = Rc::new(refresh);
    let weak = widget.as_ref().downgrade();
    let again = Rc::clone(&refresh);
    ctx.when_checked.0.borrow_mut().push(Rc::new(move || {
        if weak.upgrade().is_some() {
            again();
        }
    }));
    follow(ctx.model(), widget, move || refresh());
}

/// Calls `refresh` now and whenever `model` changes, while `widget` exists.
#[track_caller]
pub(crate) fn follow(model: &Model, widget: &impl IsA<gtk::Widget>, refresh: impl Fn() + 'static) {
    refresh();
    let weak = widget.as_ref().downgrade();
    let handler = Rc::new(RefCell::new(None));
    let id = model.connect_changed(move |_| {
        if weak.upgrade().is_some() {
            refresh();
        }
    });
    handler.replace(Some(id));
    widget.as_ref().connect_destroy(glib::clone!(
        #[weak]
        model,
        move |_| {
            if let Some(id) = handler.take() {
                model.disconnect(id);
            }
        }
    ));
}

/// The list a list setting's row shows.
pub(crate) fn list_of(row: &SettingRow) -> Vec<String> {
    match row.value() {
        Some(Value::List(items)) => items,
        _ => Vec::new(),
    }
}

/// A check button per display, connected or named in the list, below the displays row: the
/// bar shows on those checked, or on all while none is.
fn outputs(model: &Model, row: &SettingRow) -> gtk::Widget {
    let flow = gtk::FlowBox::new();
    flow.set_selection_mode(gtk::SelectionMode::None);
    flow.set_max_children_per_line(4);
    flow.set_row_spacing(4);
    flow.set_column_spacing(12);
    flow.add_css_class("st-bar-outputs");
    flow.update_property(&[gtk::accessible::Property::Label(tr(msg!(
        "Displays that show the bar"
    )))]);
    let updating = Rc::new(std::cell::Cell::new(false));
    let refresh = glib::clone!(
        #[weak]
        flow,
        #[weak]
        row,
        #[weak]
        model,
        #[strong]
        updating,
        move || {
            updating.set(true);
            while let Some(child) = flow.first_child() {
                flow.remove(&child);
            }
            let chosen = list_of(&row);
            let mut names: Vec<String> = model
                .outputs()
                .map(|outputs| {
                    outputs
                        .iter()
                        .filter(|output| output.is_connected())
                        .map(|output| output.name().to_owned())
                        .collect()
                })
                .unwrap_or_default();
            for name in &chosen {
                if !names.contains(name) {
                    names.push(name.clone());
                }
            }
            flow.set_visible(!names.is_empty());
            for name in names {
                let check = Check::new(&name);
                check.set_active(chosen.contains(&name));
                check.set_sensitive(row.locked().is_none());
                check.connect_toggled(glib::clone!(
                    #[weak]
                    row,
                    #[strong]
                    updating,
                    move |check| {
                        if updating.get() {
                            return;
                        }
                        let mut list = list_of(&row);
                        list.retain(|item| *item != name);
                        if check.is_active() {
                            list.push(name.clone());
                        }
                        row.change(Value::List(list));
                    }
                ));
                flow.append(&check);
            }
            updating.set(false);
        }
    );
    follow(model, &flow, refresh);
    flow.upcast()
}

/// A size of the bar: its height and the size of its text, in pixels.
struct Size {
    title: Msg,
    height: i64,
    text: u32,
}

/// The sizes above the height.
const SIZES: [Size; 4] = [
    Size {
        title: msg!("Small"),
        height: 24,
        text: 11,
    },
    Size {
        title: msg!("Medium"),
        height: 30,
        text: 13,
    },
    Size {
        title: msg!("Large"),
        height: 38,
        text: 16,
    },
    Size {
        title: msg!("Huge"),
        height: 48,
        text: 20,
    },
];

/// The sizes: each sets the height and the size of the font together, which
/// is what makes a bar easy to read.
fn sizes(ctx: &Rc<Ctx>) -> gtk::Widget {
    let title = gtk::Label::new(Some(tr(msg!("Size"))));
    title.set_xalign(0.0);
    let subtitle = gtk::Label::new(Some(tr(msg!("The height and the text size together"))));
    crate::widgets::text::wrap(&subtitle);
    subtitle.add_css_class(crate::style::DIM);
    subtitle.add_css_class("st-row-detail");
    let texts = gtk::Box::new(gtk::Orientation::Vertical, 2);
    texts.set_hexpand(true);
    texts.append(&title);
    texts.append(&subtitle);
    texts.append(&reason(ctx, keys::HEIGHT));
    let sizes = Segments::new(&SIZES.each_ref().map(|size| tr(size.title)));
    sizes.set_valign(gtk::Align::Center);
    sizes.update_property(&[gtk::accessible::Property::Label(tr(msg!("Size")))]);
    let weak = Rc::downgrade(ctx);
    sizes.connect_picked(move |_, picked| {
        let size = usize::try_from(picked)
            .ok()
            .and_then(|picked| SIZES.get(picked));
        let (Some(ctx), Some(size)) = (weak.upgrade(), size) else {
            return;
        };
        let font = match ctx.value(keys::FONT) {
            Some(Value::Text(font)) => font,
            _ => String::new(),
        };
        ctx.remember(ctx.snapshot(&[keys::HEIGHT, keys::FONT]));
        ctx.model()
            .set(keys::HEIGHT, None, Value::Integer(size.height));
        ctx.model().set(
            keys::FONT,
            None,
            Value::Text(style::font_with_size(&font, Some(size.text))),
        );
    });
    let line = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    line.add_css_class("st-bar-sizes");
    line.append(&texts);
    line.append(&sizes);
    let weak = Rc::downgrade(ctx);
    follow(ctx.model(), &line, move || {
        let Some(ctx) = weak.upgrade() else { return };
        let current = size_of(&ctx);
        sizes.show(current.and_then(|(height, text)| nearest_size(height, text)));
        sizes.set_sensitive(ctx.locked(keys::HEIGHT).is_none() && ctx.writable());
    });
    line.upcast()
}

/// Why the part for setting `key` is gray, as its row says it, while it is.
fn reason(ctx: &Rc<Ctx>, key: &'static str) -> gtk::Label {
    let label = gtk::Label::new(None);
    crate::widgets::text::wrap(&label);
    label.set_xalign(0.0);
    label.add_css_class(crate::style::DIM);
    label.add_css_class("st-row-detail");
    let (weak, shown) = (Rc::downgrade(ctx), label.clone());
    follow(ctx.model(), &label, move || {
        let Some(ctx) = weak.upgrade() else { return };
        // Without the include line, the window says so once.
        let why = ctx.locked(key).filter(|_| ctx.writable());
        shown.set_visible(why.is_some());
        shown.set_text(why.as_deref().unwrap_or_default());
    });
    label
}

/// The size of [`SIZES`] a bar `height` pixels high with text of `text` pixels has, or is close
/// to: the looks have heights of their own. A `height` of 0 fits the bar to its items, so only
/// the text counts. None for a bar of quite other sizes.
fn nearest_size(height: i64, text: u32) -> Option<usize> {
    let away = |size: &Size| {
        let height = if height == 0 {
            0
        } else {
            size.height.abs_diff(height)
        };
        (height, size.text.abs_diff(text))
    };
    SIZES
        .iter()
        .enumerate()
        .map(|(index, size)| (index, away(size)))
        .filter(|(_, (height, text))| *height <= 4 && *text <= 2)
        .min_by_key(|(_, away)| *away)
        .map(|(index, _)| index)
}

/// The height and the text size in pixels the bar has now, if its height is set.
fn size_of(ctx: &Ctx) -> Option<(i64, u32)> {
    let Some(Value::Integer(height)) = ctx.value(keys::HEIGHT) else {
        return None;
    };
    let Some(Value::Text(font)) = ctx.value(keys::FONT) else {
        return None;
    };
    let size = style::font_size_px(&font).unwrap_or(f64::from(style::TEXT_SIZE));
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "a font size in pixels, checked to be in range"
    )]
    let size = (size > 0.0 && size < 1000.0).then(|| size.round() as u32)?;
    Some((height, size))
}

/// The contrast of the text on the bar's background below the text color, with a warning where
/// it is hard to read.
fn contrast(ctx: &Rc<Ctx>) -> gtk::Widget {
    let label = gtk::Label::new(None);
    let message = message::wrap(message::Kind::Warning, &label);
    let line = message::notes();
    line.append(&message);
    let weak = Rc::downgrade(ctx);
    let shown = line.clone();
    follow(ctx.model(), &line, move || {
        let Some(ctx) = weak.upgrade() else { return };
        let custom = matches!(ctx.value(keys::THEME), Some(Value::Choice(id)) if id == "custom");
        let Some(look) = ctx.model().bar().look(None).filter(|_| custom) else {
            shown.set_visible(false);
            return;
        };
        shown.set_visible(true);
        let ratio = format!("{:.1}", contrast_ratio(&look));
        let readable = contrast_ratio(&look) >= 4.5;
        message::show_as(
            &label,
            if readable {
                message::Kind::Plain
            } else {
                message::Kind::Warning
            },
        );
        label.set_text(&if readable {
            trf(READABLE, &[("ratio", &ratio)])
        } else {
            trf(UNREADABLE, &[("ratio", &ratio)])
        });
    });
    line.upcast()
}

/// The contrast of readable text.
const READABLE: Msg = msg!("Text on the background: {ratio}:1, easy to read");
/// The contrast of text that is hard to read.
const UNREADABLE: Msg = msg!(
    "Text on the background: {ratio}:1, hard to read. Pick a lighter text or a darker \
     background, or the other way round."
);

/// The contrast of `look`'s text on its background, the background laid over black where it is
/// transparent (a dark wallpaper is the common case).
pub(crate) fn contrast_ratio(look: &style::Look) -> f64 {
    let rgb = |color: sway_things_core::command::Color| {
        let [red, green, blue] = color.channels();
        theme::Rgb::from_u8(red, green, blue)
    };
    let background = look.colors.background;
    let alpha = f64::from(background.alpha().unwrap_or(0xff)) / 255.0 * look.opacity;
    let fill = theme::Rgb::from_u8(0, 0, 0).under(rgb(background), alpha.clamp(0.0, 1.0));
    theme::ratio(rgb(look.colors.text), fill)
}
