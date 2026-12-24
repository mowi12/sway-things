// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The XKB options of the Keyboard page, below the row of the options setting: the common ones
//! as drop-downs and a switch ([`common`]), and [`OptionBrowser`], every option of the XKB rules
//! by group, with a search.
//!
//! They all change the one list of options, through the row of the options setting
//! ([`SettingRow::change`]), so each change goes through the safety net and a refusal shows at
//! that row. Options they don't know stay in the list as they are.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use gtk::glib;
use gtk::prelude::*;
use gtk::subclass::prelude::*;
use sway_things_core::registry::Value;
use sway_things_ui::{Check, Radio, Switch};

use super::SettingRow;
use super::rows::{follow, plain_row};
use crate::i18n::{Msg, msg, tr};
use crate::model::Model;
use crate::xkb;

/// What the Caps Lock key can do, and the option for it.
const CAPS_LOCK: &[(Msg, Option<&str>)] = &[
    // TRANSLATORS: What the Caps Lock key does: what it says on it.
    (msg!("Caps Lock"), None),
    (msg!("Ctrl"), Some("ctrl:nocaps")),
    (msg!("Escape"), Some("caps:escape")),
    (msg!("Swap with Escape"), Some("caps:swapescape")),
    (msg!("Off"), Some("caps:none")),
];

/// The option that swaps the left Ctrl and Alt keys.
const SWAP_CTRL_ALT: &str = "ctrl:swap_lalt_lctl";

/// The options of the row of the options setting.
fn options(row: &SettingRow) -> Vec<String> {
    match row.value() {
        Some(Value::List(options)) => options,
        _ => Vec::new(),
    }
}

/// Changes the options of `row` to `new`, if that is a change.
fn set_options(row: &SettingRow, new: Vec<String>) {
    if new != options(row) {
        row.change(Value::List(new));
    }
}

/// The rows for the common options: what Caps Lock does, swapping Ctrl and Alt, the Compose key
/// and the shortcut that switches layouts.
pub fn common(model: &Model, row: &SettingRow) -> Vec<gtk::Widget> {
    let caps: Vec<(String, Option<String>)> = CAPS_LOCK
        .iter()
        .map(|(label, option)| (tr(*label).to_owned(), option.map(str::to_owned)))
        .collect();
    let known_caps: Vec<String> = caps
        .iter()
        .filter_map(|(_, option)| option.clone())
        .collect();
    vec![
        choice_row(
            model,
            row,
            tr(msg!("Caps Lock key")),
            tr(msg!("What the Caps Lock key does")),
            caps,
            move |option| known_caps.iter().any(|known| known == option),
        ),
        swap_row(model, row),
        choice_row(
            model,
            row,
            tr(msg!("Compose key")),
            tr(msg!(
                "Starts a sequence that types a special character, for example Compose, ', e for é"
            )),
            group_choices("compose", tr(msg!("Off"))),
            |option| option.starts_with("compose:"),
        ),
        choice_row(
            model,
            row,
            tr(msg!("Switch layouts with")),
            tr(msg!("The keys that switch to the next layout")),
            // TRANSLATORS: No keys switch the layout.
            group_choices("grp", tr(msg!("None"))),
            |option| option.starts_with("grp:"),
        ),
    ]
}

/// The choices of the XKB option group `group`: `none` first, then its options.
fn group_choices(group: &str, none: &str) -> Vec<(String, Option<String>)> {
    std::iter::once((none.to_owned(), None))
        .chain(
            xkb::rules()
                .options_of(group)
                .iter()
                .filter(|option| !option.extra)
                .map(|option| (option.shown().to_owned(), Some(option.name.clone()))),
        )
        .collect()
}

/// A row with a drop-down that picks one option of those `owns` (or none): the others stay.
fn choice_row(
    model: &Model,
    row: &SettingRow,
    title: &str,
    subtitle: &str,
    choices: Vec<(String, Option<String>)>,
    owns: impl Fn(&str) -> bool + 'static,
) -> gtk::Widget {
    let labels: Vec<&str> = choices.iter().map(|(label, _)| label.as_str()).collect();
    let labels = gtk::StringList::new(&labels);
    let dropdown = gtk::DropDown::new(
        Some(labels.clone()),
        Some(gtk::PropertyExpression::new(
            gtk::StringObject::static_type(),
            gtk::Expression::NONE,
            "string",
        )),
    );
    dropdown.set_enable_search(true);
    dropdown.set_search_match_mode(gtk::StringFilterMatchMode::Substring);
    dropdown.set_valign(gtk::Align::Center);
    dropdown.update_property(&[gtk::accessible::Property::Label(title)]);
    let options_of: Rc<RefCell<Vec<Option<String>>>> = Rc::new(RefCell::new(
        choices.into_iter().map(|(_, option)| option).collect(),
    ));
    let owns = Rc::new(owns);
    let updating = Rc::new(Cell::new(false));

    dropdown.connect_selected_notify(glib::clone!(
        #[weak]
        row,
        #[strong]
        options_of,
        #[strong]
        owns,
        #[strong]
        updating,
        move |dropdown| {
            if updating.get() {
                return;
            }
            let Some(chosen) = usize::try_from(dropdown.selected())
                .ok()
                .and_then(|index| options_of.borrow().get(index).cloned())
            else {
                return;
            };
            let mut new: Vec<String> = options(&row)
                .into_iter()
                .filter(|option| !owns(option))
                .collect();
            new.extend(chosen);
            set_options(&row, new);
        }
    ));

    let refresh = glib::clone!(
        #[weak]
        row,
        #[weak]
        dropdown,
        move || {
            let current = options(&row).into_iter().find(|option| owns(option));
            updating.set(true);
            let index = {
                let known = options_of
                    .borrow()
                    .iter()
                    .position(|option| *option == current);
                known.unwrap_or_else(|| {
                    // An option the rules don't list: shown by its name.
                    let name = current.clone().unwrap_or_default();
                    labels.append(&name);
                    options_of.borrow_mut().push(current.clone());
                    options_of.borrow().len() - 1
                })
            };
            if let Ok(index) = u32::try_from(index) {
                dropdown.set_selected(index);
            }
            updating.set(false);
            lock(&[dropdown.upcast_ref()], row.locked().as_deref());
        }
    );
    follow(model, row, refresh);
    plain_row(title, Some(subtitle), &dropdown).upcast()
}

/// The row with the switch that swaps the left Ctrl and Alt keys.
fn swap_row(model: &Model, row: &SettingRow) -> gtk::Widget {
    let title = tr(msg!("Swap left Ctrl and Alt"));
    let switch = Switch::new();
    switch.update_property(&[gtk::accessible::Property::Label(title)]);
    switch.connect_state_set(glib::clone!(
        #[weak]
        row,
        #[upgrade_or]
        glib::Propagation::Proceed,
        move |_, on| {
            let mut new: Vec<String> = options(&row)
                .into_iter()
                .filter(|option| option != SWAP_CTRL_ALT)
                .collect();
            if on {
                new.push(SWAP_CTRL_ALT.to_owned());
            }
            set_options(&row, new);
            glib::Propagation::Proceed
        }
    ));
    let refresh = glib::clone!(
        #[weak]
        row,
        #[weak]
        switch,
        move || {
            let on = options(&row).iter().any(|option| option == SWAP_CTRL_ALT);
            switch.set_state(on);
            lock(&[switch.upcast_ref()], row.locked().as_deref());
        }
    );
    follow(model, row, refresh);
    plain_row(
        title,
        Some(tr(msg!("For keyboards with Ctrl where others have Alt"))),
        &switch,
    )
    .upcast()
}

/// Makes `widgets` insensitive with `reason` as tooltip, or sensitive without one.
fn lock(widgets: &[&gtk::Widget], reason: Option<&str>) {
    for widget in widgets {
        widget.set_sensitive(reason.is_none());
        widget.set_tooltip_text(reason);
    }
}

/// What turns an option on: a check box, or a radio button if the options of its group exclude
/// each other.
#[derive(Debug, Clone)]
pub enum Pick {
    /// Any number of the group.
    Any(Check),
    /// One of the group.
    One(Radio),
}

impl Pick {
    /// The button itself.
    pub fn widget(&self) -> &gtk::Widget {
        match self {
            Self::Any(check) => check.upcast_ref(),
            Self::One(radio) => radio.upcast_ref(),
        }
    }

    /// Whether it is on.
    pub fn is_active(&self) -> bool {
        match self {
            Self::Any(check) => check.is_active(),
            Self::One(radio) => radio.is_active(),
        }
    }

    /// Turns it on or off.
    pub fn set_active(&self, on: bool) {
        match self {
            Self::Any(check) => check.set_active(on),
            Self::One(radio) => radio.set_active(on),
        }
    }

    /// Calls `toggled` with whether it is on now, each time that changes.
    fn connect_toggled(&self, toggled: impl Fn(bool) + 'static) {
        match self {
            Self::Any(check) => check.connect_toggled(move |check| toggled(check.is_active())),
            Self::One(radio) => radio.connect_toggled(move |radio| toggled(radio.is_active())),
        };
    }
}

/// An option of the browser: its button, its name and its group.
#[derive(Debug)]
struct OptionCheck {
    check: Pick,
    name: String,
    description: String,
    extra: bool,
    group: usize,
}

/// A group of the browser.
#[derive(Debug)]
struct Group {
    expander: gtk::Expander,
    label: String,
    /// The "None" choice of a group whose options exclude each other.
    none: Option<Radio>,
}

mod imp {
    use std::cell::{Cell, OnceCell, RefCell};

    use gtk::glib;
    use gtk::prelude::*;
    use gtk::subclass::prelude::*;

    use crate::model::Model;
    use crate::widgets::SettingRow;

    #[derive(Debug, Default)]
    pub struct OptionBrowser {
        pub(super) row: OnceCell<SettingRow>,
        pub(super) model: OnceCell<Model>,
        pub(super) expander: gtk::Expander,
        pub(super) search: gtk::SearchEntry,
        pub(super) groups_box: gtk::Box,
        pub(super) groups: RefCell<Vec<super::Group>>,
        pub(super) checks: RefCell<Vec<super::OptionCheck>>,
        /// Set while the check buttons show the options, so that isn't sent as a change.
        pub(super) updating: Cell<bool>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for OptionBrowser {
        const NAME: &'static str = "StOptionBrowser";
        type Type = super::OptionBrowser;
        type ParentType = gtk::Widget;

        fn class_init(klass: &mut Self::Class) {
            klass.set_css_name("st-option-browser");
            klass.set_layout_manager_type::<gtk::BinLayout>();
        }
    }

    impl ObjectImpl for OptionBrowser {
        fn dispose(&self) {
            while let Some(child) = self.obj().first_child() {
                child.unparent();
            }
        }
    }

    impl WidgetImpl for OptionBrowser {}
}

glib::wrapper! {
    /// Every XKB option of the rules, by group, with a search.
    pub struct OptionBrowser(ObjectSubclass<imp::OptionBrowser>)
        @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl OptionBrowser {
    /// The browser for the row of the options setting, `row`. Its groups are built when it is
    /// first opened.
    pub fn new(model: &Model, row: &SettingRow) -> Self {
        let browser: Self = glib::Object::new();
        let imp = browser.imp();
        crate::cell::init(&imp.row, row.clone());
        crate::cell::init(&imp.model, model.clone());

        imp.search
            .set_placeholder_text(Some(tr(msg!("Search options"))));
        imp.search
            .update_property(&[gtk::accessible::Property::Label("Search options")]);
        imp.search.connect_search_changed(glib::clone!(
            #[weak]
            browser,
            move |_| browser.filter()
        ));
        imp.groups_box.set_orientation(gtk::Orientation::Vertical);
        imp.groups_box.set_spacing(4);
        let content = gtk::Box::new(gtk::Orientation::Vertical, 10);
        content.set_margin_top(10);
        content.append(&imp.search);
        content.append(&imp.groups_box);

        let title = gtk::Label::new(Some(tr(msg!("All XKB options"))));
        title.add_css_class("st-row-title");
        imp.expander.set_label_widget(Some(&title));
        imp.expander.set_child(Some(&content));
        imp.expander.connect_expanded_notify(glib::clone!(
            #[weak]
            browser,
            move |expander| {
                if expander.is_expanded() {
                    browser.build_groups();
                }
            }
        ));
        imp.expander.set_parent(&browser);

        follow(
            model,
            row,
            glib::clone!(
                #[weak]
                browser,
                move || browser.refresh()
            ),
        );
        browser
    }

    /// The expander that opens the browser.
    pub fn expander(&self) -> &gtk::Expander {
        &self.imp().expander
    }

    /// The check button of the option `name`, once the browser was opened.
    pub fn check(&self, name: &str) -> Option<Pick> {
        self.imp()
            .checks
            .borrow()
            .iter()
            .find(|check| check.name == name)
            .map(|check| check.check.clone())
    }

    /// Builds the groups of the XKB rules, once.
    fn build_groups(&self) {
        let imp = self.imp();
        if !imp.groups.borrow().is_empty() {
            return;
        }
        let mut groups = Vec::new();
        let mut checks = Vec::new();
        for (index, group) in xkb::rules().option_groups.iter().enumerate() {
            let list = gtk::Box::new(gtk::Orientation::Vertical, 2);
            list.set_margin_start(18);
            list.set_margin_bottom(6);
            let none = (!group.multiple).then(|| {
                let none = Radio::new(tr(msg!("None")), None);
                none.connect_toggled(glib::clone!(
                    #[weak(rename_to = browser)]
                    self,
                    move |none| {
                        if none.is_active() {
                            browser.choose(index, None);
                        }
                    }
                ));
                list.append(&none);
                none
            });
            for option in &group.options {
                let check = match &none {
                    Some(none) => Pick::One(Radio::new(option.shown(), Some(none))),
                    None => Pick::Any(Check::new(option.shown())),
                };
                check.widget().set_tooltip_text(Some(&option.name));
                let name = option.name.clone();
                check.connect_toggled(glib::clone!(
                    #[weak(rename_to = browser)]
                    self,
                    move |on| browser.toggled(index, &name, on)
                ));
                list.append(check.widget());
                checks.push(OptionCheck {
                    check,
                    name: option.name.clone(),
                    // Search matches the English description and the one shown.
                    description: format!("{}\n{}", option.label(), option.shown()).to_lowercase(),
                    extra: option.extra,
                    group: index,
                });
            }
            let expander = crate::widgets::collapse::expander(group.item.shown());
            expander.set_child(Some(&list));
            imp.groups_box.append(&expander);
            groups.push(Group {
                expander,
                label: format!("{}\n{}", group.item.label(), group.item.shown()).to_lowercase(),
                none,
            });
        }
        imp.groups.replace(groups);
        imp.checks.replace(checks);
        self.refresh();
        self.filter();
    }

    /// An option was turned on or off by the user.
    fn toggled(&self, group: usize, name: &str, on: bool) {
        let imp = self.imp();
        if imp.updating.get() {
            return;
        }
        let exclusive = imp
            .groups
            .borrow()
            .get(group)
            .is_some_and(|group| group.none.is_some());
        if exclusive {
            // Turning one on turns the one before off; that toggle sends nothing.
            if on {
                self.choose(group, Some(name));
            }
            return;
        }
        let Some(row) = imp.row.get() else { return };
        let mut new: Vec<String> = options(row)
            .into_iter()
            .filter(|option| option != name)
            .collect();
        if on {
            new.push(name.to_owned());
        }
        set_options(row, new);
    }

    /// Picks `name` (or with `None`, no option) in the group at `group`, whose options exclude
    /// each other.
    fn choose(&self, group: usize, name: Option<&str>) {
        let imp = self.imp();
        if imp.updating.get() {
            return;
        }
        let Some(row) = imp.row.get() else { return };
        let of_group: Vec<String> = imp
            .checks
            .borrow()
            .iter()
            .filter(|check| check.group == group)
            .map(|check| check.name.clone())
            .collect();
        let mut new: Vec<String> = options(row)
            .into_iter()
            .filter(|option| !of_group.contains(option))
            .collect();
        new.extend(name.map(str::to_owned));
        set_options(row, new);
    }

    /// Shows the options in effect and whether they can be changed.
    fn refresh(&self) {
        let imp = self.imp();
        let Some(row) = imp.row.get() else { return };
        let current = options(row);
        imp.updating.set(true);
        let checks = imp.checks.borrow();
        for check in checks.iter() {
            check.check.set_active(current.contains(&check.name));
        }
        for (index, group) in imp.groups.borrow().iter().enumerate() {
            if let Some(none) = &group.none {
                let any = checks
                    .iter()
                    .any(|check| check.group == index && current.contains(&check.name));
                if !any {
                    none.set_active(true);
                }
            }
        }
        imp.updating.set(false);
        let reason = row.locked();
        imp.groups_box.set_sensitive(reason.is_none());
        imp.groups_box.set_tooltip_text(reason.as_deref());
    }

    /// Shows the groups and options that match the search; without one, all but the exotic
    /// options. While searching, the groups with a match are open.
    fn filter(&self) {
        let imp = self.imp();
        let query = imp.search.text().trim().to_lowercase();
        let checks = imp.checks.borrow();
        for (index, group) in imp.groups.borrow().iter().enumerate() {
            let group_matches = !query.is_empty() && group.label.contains(&query);
            let mut any = false;
            for check in checks.iter().filter(|check| check.group == index) {
                let shown = if query.is_empty() {
                    !check.extra
                } else {
                    group_matches
                        || check.name.to_lowercase().contains(&query)
                        || check.description.contains(&query)
                };
                check.check.widget().set_visible(shown);
                any |= shown;
            }
            group.expander.set_visible(any);
            if !query.is_empty() && any {
                group.expander.set_expanded(true);
            }
        }
    }
}
