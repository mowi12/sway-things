// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The Power & Battery page: the power mode, live from power-profiles-daemon (or tuned-ppd), the
//! computer's batteries with their charge limit, live from UPower, and what logind does with the
//! lid and the power button ([`logind`]), read only. The Lock Screen page ([`LockScreenPage`]):
//! locking, turning the screens off and suspending after a while with swayidle ([`idle`]) and
//! the lock screen's look ([`lock_screen`]), rows of the settings Sway Things stores.
//!
//! Sway Things stores nothing of the power mode and the batteries: the daemons keep the profile
//! and the limit, and polkit lets the active session change both without a password. Names,
//! reasons and app IDs come from the daemons and are only ever shown as plain label text.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

use gtk::glib;
use gtk::prelude::*;
use gtk::subclass::prelude::*;
use sway_things_core::power::{
    Battery, Bus, Error, PowerProfiles, Profile, Profiles, State, Upower,
};
use sway_things_core::registry::{Registry, Value};

use self::idle::IdleSection;
use self::lock_screen::LockScreenSection;
use self::logind::LogindSection;
use crate::i18n::{msg, msg_plural, ntrf, tr, trf};
use crate::model::Model;
use crate::style;
use crate::widgets::list::{heading, hint, list_row, row, section, set_hint};
use crate::widgets::live::follow_changes;
use crate::widgets::message;

/// How long to collect a burst of changes before reading a daemon again.
const THROTTLE: Duration = Duration::from_millis(100);

mod idle;
mod limit;
mod lock_screen;
mod logind;
mod preview;

mod imp {
    use std::cell::OnceCell;

    use gtk::glib;
    use gtk::prelude::*;
    use gtk::subclass::prelude::*;

    #[derive(Default)]
    pub struct PowerBatteryPage {
        /// The only child: the sections, one below the other.
        pub content: gtk::Box,
        pub(super) profiles: OnceCell<super::ProfileSection>,
        pub(super) batteries: OnceCell<super::BatterySection>,
        pub(super) logind: OnceCell<super::LogindSection>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for PowerBatteryPage {
        const NAME: &'static str = "StPowerBatteryPage";
        type Type = super::PowerBatteryPage;
        type ParentType = gtk::Widget;

        fn class_init(klass: &mut Self::Class) {
            klass.set_css_name("st-power-battery");
            klass.set_layout_manager_type::<gtk::BinLayout>();
        }
    }

    impl ObjectImpl for PowerBatteryPage {
        fn constructed(&self) {
            self.parent_constructed();
            self.content.set_orientation(gtk::Orientation::Vertical);
            self.content.set_parent(&*self.obj());
        }

        fn dispose(&self) {
            self.content.unparent();
        }
    }

    impl WidgetImpl for PowerBatteryPage {}

    #[derive(Default)]
    pub struct LockScreenPage {
        /// The only child: the sections, one below the other.
        pub content: gtk::Box,
        pub(super) idle: OnceCell<super::IdleSection>,
        pub(super) lock_screen: OnceCell<super::LockScreenSection>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for LockScreenPage {
        const NAME: &'static str = "StLockScreenPage";
        type Type = super::LockScreenPage;
        type ParentType = gtk::Widget;

        fn class_init(klass: &mut Self::Class) {
            klass.set_css_name("st-lock-screen");
            klass.set_layout_manager_type::<gtk::BinLayout>();
        }
    }

    impl ObjectImpl for LockScreenPage {
        fn constructed(&self) {
            self.parent_constructed();
            self.content.set_orientation(gtk::Orientation::Vertical);
            self.content.set_parent(&*self.obj());
        }

        fn dispose(&self) {
            self.content.unparent();
        }
    }

    impl WidgetImpl for LockScreenPage {}
}

glib::wrapper! {
    /// The power mode, the batteries and what logind does with the lid and the power button, live
    /// from their daemons.
    pub struct PowerBatteryPage(ObjectSubclass<imp::PowerBatteryPage>)
        @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl PowerBatteryPage {
    /// The page with power-profiles-daemon, UPower and logind on `bus`, which it connects to
    /// right away and follows. `model`, if there is one, says whether locking is on and whether
    /// the Displays page turns the panel off with the lid, for the notes of the lid.
    pub fn new(bus: &Bus, model: Option<&Model>) -> Self {
        let page: Self = glib::Object::new();
        let content = &page.imp().content;
        let profiles = ProfileSection::new(content, true);
        profiles.follow(bus.clone());
        crate::cell::init(&page.imp().profiles, profiles);
        let batteries = BatterySection::new(content);
        batteries.follow(bus.clone());
        crate::cell::init(&page.imp().batteries, batteries);
        let weak = model.map(Model::downgrade);
        let locks = move || {
            weak.as_ref()
                .and_then(glib::WeakRef::upgrade)
                .is_some_and(|model| idle::settings_of(&model).on)
        };
        let weak = model.map(Model::downgrade);
        let lid_on = move || {
            weak.as_ref()
                .and_then(glib::WeakRef::upgrade)
                .is_some_and(|model| {
                    Registry::builtin()
                        .get(sway_things_core::outputs::lid::ENABLED)
                        .and_then(|setting| model.view(setting, None))
                        .is_some_and(|view| view.value == Value::Bool(true))
                })
        };
        crate::cell::init(
            &page.imp().logind,
            LogindSection::new(content, bus, false, locks, lid_on),
        );
        page
    }

    /// The Power Mode section, for tests.
    pub fn profile_section(&self) -> Option<&ProfileSection> {
        self.imp().profiles.get()
    }

    /// The Battery section, for tests.
    pub fn battery_section(&self) -> Option<&BatterySection> {
        self.imp().batteries.get()
    }

    /// The Lid and Power Button section, for tests.
    pub fn logind_section(&self) -> Option<&LogindSection> {
        self.imp().logind.get()
    }
}

glib::wrapper! {
    /// Locking, turning the screens off and suspending after a while, and the lock screen's look:
    /// rows of the settings Sway Things stores.
    pub struct LockScreenPage(ObjectSubclass<imp::LockScreenPage>)
        @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl LockScreenPage {
    /// The page with the rows of the settings it stores from `model`.
    pub fn new(model: &Model) -> Self {
        let page: Self = glib::Object::new();
        let content = &page.imp().content;
        crate::cell::init(&page.imp().idle, IdleSection::new(content, model));
        crate::cell::init(
            &page.imp().lock_screen,
            LockScreenSection::new(content, model),
        );
        page
    }

    /// The rows of the settings the page stores, for search and deep links.
    pub fn rows(&self) -> Vec<crate::widgets::SettingRow> {
        let imp = self.imp();
        let mut rows = imp.idle.get().map(IdleSection::rows).unwrap_or_default();
        rows.extend(
            imp.lock_screen
                .get()
                .map(LockScreenSection::rows)
                .unwrap_or_default(),
        );
        rows
    }

    /// The Lock and Turn Off section, for tests.
    pub fn idle_section(&self) -> Option<&IdleSection> {
        self.imp().idle.get()
    }

    /// The Style section, for tests.
    pub fn lock_screen_section(&self) -> Option<&LockScreenSection> {
        self.imp().lock_screen.get()
    }
}

/// A label for the subtitle of a row.
fn subtitle() -> gtk::Label {
    let label = gtk::Label::new(None);
    label.add_css_class(style::DIM);
    label
}

/// A label for a note or an error under a section, hidden until it has a text.
fn note(error: bool) -> gtk::Label {
    let label = crate::widgets::text::wrapped("");
    label.set_margin_top(8);
    label.set_visible(false);
    if !error {
        label.add_css_class(style::DIM);
    }
    label
}

/// `duration` in hours and minutes, such as "1 h 25 min".
fn duration(duration: Duration) -> String {
    let minutes = duration.as_secs().div_ceil(60);
    let (hours, minutes) = (minutes / 60, minutes % 60);
    if hours == 0 {
        // TRANSLATORS: A time left, in minutes, such as "25 min".
        trf(msg!("{minutes} min"), &[("minutes", &minutes.to_string())])
    } else {
        trf(
            // TRANSLATORS: A time left, such as "1 h 25 min".
            msg!("{hours} h {minutes} min"),
            &[
                ("hours", &hours.to_string()),
                ("minutes", &minutes.to_string()),
            ],
        )
    }
}

/// The Power Mode section: a slider with a stop per profile, saving power on battery, and why
/// performance is reduced or which apps hold a profile.
#[derive(Clone)]
pub struct ProfileSection {
    inner: Rc<ProfileInner>,
}

struct ProfileInner {
    list: gtk::ListBox,
    /// Shown instead of the list while the daemon isn't there.
    missing: gtk::Label,
    /// The slider with a stop per profile the computer offers, from the least power on the left.
    scale: gtk::Scale,
    /// What the profile at the slider does.
    description: gtk::Label,
    /// The names of the stops under the slider: the first at the left edge, the last at the
    /// right, the others centered, so none sticks out of the row.
    names: gtk::Box,
    /// The profiles at the slider's stops, as last shown.
    stops: RefCell<Vec<Profile>>,
    /// The profile the daemon has, as last shown, so a stop moved back to it sends nothing.
    active: Cell<Option<Profile>>,
    aware_row: gtk::ListBoxRow,
    aware: gtk::Switch,
    /// Why performance is reduced, and the apps that hold a profile.
    notes: gtk::Label,
    /// Why the last change failed.
    error: gtk::Label,
    profiles: RefCell<Option<PowerProfiles>>,
    /// Set while the buttons are moved to the daemon's state, so that isn't taken for a change.
    updating: Cell<bool>,
    tasks: RefCell<Vec<glib::JoinHandle<()>>>,
}

impl Drop for ProfileInner {
    fn drop(&mut self) {
        for task in self.tasks.take() {
            task.abort();
        }
    }
}

impl ProfileSection {
    /// The section, appended to `content`; `first` if it is the first section.
    fn new(content: &gtk::Box, first: bool) -> Self {
        let title = tr(msg!("Power Mode"));
        content.append(&heading(title, first));
        let list = gtk::ListBox::new();
        section(&list, title);
        let missing = gtk::Label::new(None);
        hint(&missing);
        let scale = gtk::Scale::with_range(gtk::Orientation::Horizontal, 0.0, 2.0, 1.0);
        scale.set_draw_value(false);
        // Whole numbers only: the slider snaps to the stops while it is dragged.
        scale.set_round_digits(0);
        scale.set_digits(0);
        scale.set_hexpand(true);
        scale.set_margin_start(8);
        scale.set_margin_end(8);
        scale.update_property(&[gtk::accessible::Property::Label(tr(msg!("Power mode")))]);
        let description = subtitle();
        let mode = gtk::Box::new(gtk::Orientation::Vertical, 6);
        mode.append(&row(
            &gtk::Label::new(Some(tr(msg!("Power mode")))),
            &description,
            &[],
        ));
        mode.append(&scale);
        let names = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        names.set_homogeneous(true);
        names.set_margin_start(8);
        names.set_margin_end(8);
        mode.append(&names);
        list.append(&list_row(&mode));
        let aware = gtk::Switch::new();
        aware.set_valign(gtk::Align::Center);
        let aware_title = tr(msg!("Save power on battery"));
        aware.update_property(&[gtk::accessible::Property::Label(aware_title)]);
        let aware_subtitle = subtitle();
        aware_subtitle.set_text(tr(msg!(
            "Lowers the power use by itself while the computer runs on battery"
        )));
        let aware_row = list_row(&row(
            &gtk::Label::new(Some(aware_title)),
            &aware_subtitle,
            &[aware.upcast_ref()],
        ));
        list.append(&aware_row);
        let inner = Rc::new(ProfileInner {
            list,
            missing,
            scale,
            description,
            names,
            stops: RefCell::default(),
            active: Cell::new(None),
            aware_row,
            aware,
            notes: note(false),
            error: note(true),
            profiles: RefCell::default(),
            updating: Cell::new(false),
            tasks: RefCell::default(),
        });
        content.append(&inner.missing);
        content.append(&inner.list);
        content.append(&inner.notes);
        content.append(&message::wrap(message::Kind::Error, &inner.error));
        let weak = Rc::downgrade(&inner);
        inner.scale.connect_value_changed(move |scale| {
            let Some(inner) = weak.upgrade() else {
                return;
            };
            let Some(profile) = stop(&inner.stops.borrow(), scale.value()) else {
                return;
            };
            inner.description.set_text(tr(profile.description()));
            scale.update_property(&[gtk::accessible::Property::ValueText(tr(profile.title()))]);
            if !inner.updating.get() && inner.active.get() != Some(profile) {
                Self { inner }.set_profile(profile);
            }
        });
        let weak = Rc::downgrade(&inner);
        inner.aware.connect_state_set(move |_, on| {
            if let Some(inner) = weak.upgrade() {
                if !inner.updating.get() {
                    Self { inner }.set_battery_aware(on);
                }
            }
            glib::Propagation::Stop
        });
        let section = Self { inner };
        section.show(Err(Error::Unavailable(msg!("Connecting…").into())));
        section
    }

    /// Connects to the daemon on `bus` and follows it until the section goes.
    fn follow(&self, bus: Bus) {
        let weak = Rc::downgrade(&self.inner);
        let task = glib::spawn_future_local(async move {
            let profiles = match PowerProfiles::connect(&bus).await {
                Ok(profiles) => profiles,
                Err(error) => {
                    if let Some(inner) = weak.upgrade() {
                        Self { inner }.show(Err(error));
                    }
                    return;
                }
            };
            if let Some(inner) = weak.upgrade() {
                inner.profiles.replace(Some(profiles.clone()));
            }
            let changes = profiles.changes().await;
            if !refresh_profiles(&weak).await {
                return;
            }
            if let Ok(changes) = changes {
                follow_changes(changes, THROTTLE, || refresh_profiles(&weak)).await;
            }
        });
        self.inner.tasks.borrow_mut().push(task);
    }

    /// Switches to `profile`, then shows what the daemon has.
    fn set_profile(&self, profile: Profile) {
        self.change(move |profiles| async move { profiles.set_profile(profile).await });
    }

    /// Turns saving power on battery on or off, then shows what the daemon has.
    fn set_battery_aware(&self, on: bool) {
        self.change(move |profiles| async move { profiles.set_battery_aware(on).await });
    }

    /// Sends a change through `send`; a failure shows under the section.
    fn change<F, R>(&self, send: F)
    where
        F: FnOnce(PowerProfiles) -> R + 'static,
        R: std::future::Future<Output = Result<(), Error>>,
    {
        let Some(profiles) = self.inner.profiles.borrow().clone() else {
            return;
        };
        let weak = Rc::downgrade(&self.inner);
        let task = glib::spawn_future_local(async move {
            let result = send(profiles).await;
            let Some(inner) = weak.upgrade() else {
                return;
            };
            set_hint(
                &inner.error,
                result
                    .err()
                    .map(|error| error.text().translated())
                    .as_deref(),
            );
            refresh_profiles(&weak).await;
        });
        self.inner.tasks.borrow_mut().push(task);
    }

    /// Puts a stop on the slider per profile in `available`, with its name under it.
    fn set_stops(&self, available: &[Profile]) {
        let inner = &self.inner;
        inner.scale.clear_marks();
        while let Some(child) = inner.names.first_child() {
            inner.names.remove(&child);
        }
        let last = available.len().saturating_sub(1);
        for (index, profile) in available.iter().enumerate() {
            inner
                .scale
                .add_mark(index_value(index), gtk::PositionType::Bottom, None);
            let name = gtk::Label::new(Some(tr(profile.title())));
            name.add_css_class(style::DIM);
            name.set_ellipsize(gtk::pango::EllipsizeMode::End);
            name.set_xalign(if index == 0 {
                0.0
            } else if index == last {
                1.0
            } else {
                0.5
            });
            inner.names.append(&name);
        }
        inner.scale.set_range(0.0, index_value(last.max(1)));
        inner.stops.replace(available.to_vec());
    }

    /// Shows what the daemon reports, or why it can't be read.
    fn show(&self, read: Result<Profiles, Error>) {
        let inner = &self.inner;
        inner.updating.set(true);
        match read {
            Ok(profiles) => {
                inner.list.set_visible(true);
                set_hint(&inner.missing, None);
                if *inner.stops.borrow() != profiles.available {
                    self.set_stops(&profiles.available);
                }
                inner.active.set(profiles.active);
                let at = profiles
                    .active
                    .and_then(|active| profiles.available.iter().position(|p| *p == active));
                inner
                    .scale
                    .set_sensitive(at.is_some() && profiles.available.len() > 1);
                if let Some(index) = at {
                    inner.scale.set_value(index_value(index));
                }
                if let Some(active) = profiles.active {
                    inner.description.set_text(tr(active.description()));
                    inner
                        .scale
                        .update_property(&[gtk::accessible::Property::ValueText(tr(
                            active.title()
                        ))]);
                }
                inner
                    .aware_row
                    .set_visible(profiles.battery_aware.is_some());
                inner
                    .aware
                    .set_state(profiles.battery_aware.unwrap_or(false));
                inner
                    .aware
                    .set_active(profiles.battery_aware.unwrap_or(false));
                let mut notes = Vec::new();
                if let Some(degraded) = profiles.degraded_text() {
                    notes.push(degraded.translated());
                }
                for hold in &profiles.holds {
                    let profile = hold.profile.map_or("", |profile| tr(profile.title()));
                    notes.push(if hold.reason.is_empty() {
                        trf(
                            // TRANSLATORS: An app keeps a power mode while it runs, such as
                            // "com.example.Game keeps Performance on".
                            msg!("{app} keeps {profile} on"),
                            &[("app", &hold.app), ("profile", &profile)],
                        )
                    } else {
                        trf(
                            // TRANSLATORS: As above, with the app's reason, such as
                            // "com.example.Game keeps Performance on: Playing".
                            msg!("{app} keeps {profile} on: {reason}"),
                            &[
                                ("app", &hold.app),
                                ("profile", &profile),
                                ("reason", &hold.reason),
                            ],
                        )
                    });
                }
                set_hint(
                    &inner.notes,
                    (!notes.is_empty()).then(|| notes.join("\n")).as_deref(),
                );
            }
            Err(Error::Unavailable(_)) => {
                inner.list.set_visible(false);
                set_hint(
                    &inner.missing,
                    Some(tr(msg!(
                        "Switching the power mode needs power-profiles-daemon or tuned-ppd, which \
                         isn't running"
                    ))),
                );
                set_hint(&inner.notes, None);
            }
            Err(error) => {
                set_hint(&inner.error, Some(&error.text().translated()));
            }
        }
        inner.updating.set(false);
    }

    /// The profiles at the slider's stops and which one it is at, for tests.
    pub fn shown(&self) -> Vec<(Profile, bool)> {
        if !self.inner.list.is_visible() {
            return Vec::new();
        }
        let at = stop(&self.inner.stops.borrow(), self.inner.scale.value());
        self.inner
            .stops
            .borrow()
            .iter()
            .map(|profile| (*profile, Some(*profile) == at))
            .collect()
    }

    /// Moves the slider to `profile`, as a drag does, for tests.
    pub fn choose(&self, profile: Profile) {
        let index = self.inner.stops.borrow().iter().position(|p| *p == profile);
        if let Some(index) = index {
            self.inner.scale.set_value(index_value(index));
        }
    }

    /// The switch _Save power on battery_ if it shows, for tests.
    pub fn battery_aware(&self) -> Option<gtk::Switch> {
        self.inner
            .aware_row
            .is_visible()
            .then(|| self.inner.aware.clone())
    }

    /// The texts shown under the section: why the daemon is missing, the notes and the error;
    /// for tests.
    pub fn texts(&self) -> Vec<String> {
        [&self.inner.missing, &self.inner.notes, &self.inner.error]
            .into_iter()
            .filter(|label| label.is_visible())
            .map(|label| label.text().to_string())
            .collect()
    }
}

/// The slider's value of the stop at `index`.
#[allow(
    clippy::cast_precision_loss,
    reason = "a handful of stops, far below f64's exact integers"
)]
fn index_value(index: usize) -> f64 {
    index as f64
}

/// The profile at the stop nearest to `value` among `stops`.
#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "rounded and clamped to the stops first"
)]
fn stop(stops: &[Profile], value: f64) -> Option<Profile> {
    let last = stops.len().checked_sub(1)?;
    let index = value.round().clamp(0.0, index_value(last)) as usize;
    stops.get(index).copied()
}

/// Reads the daemon again and shows it; false once the section is gone.
async fn refresh_profiles(weak: &std::rc::Weak<ProfileInner>) -> bool {
    let Some(profiles) = weak
        .upgrade()
        .and_then(|inner| inner.profiles.borrow().clone())
    else {
        return weak.upgrade().is_some();
    };
    let read = profiles.profiles().await;
    let Some(inner) = weak.upgrade() else {
        return false;
    };
    ProfileSection { inner }.show(read);
    true
}

/// The Battery section: per battery of the computer its charge, its health and its charge limit.
/// Hidden on a computer without a battery, and without UPower.
#[derive(Clone)]
pub struct BatterySection {
    inner: Rc<BatteryInner>,
}

struct BatteryInner {
    /// Holds the views of the batteries.
    root: gtk::Box,
    /// The views, by the batteries' objects.
    views: RefCell<Vec<(String, BatteryView)>>,
    upower: RefCell<Option<Upower>>,
    tasks: RefCell<Vec<glib::JoinHandle<()>>>,
}

impl Drop for BatteryInner {
    fn drop(&mut self) {
        for task in self.tasks.take() {
            task.abort();
        }
    }
}

/// The widgets of one battery, updated in place, so the switch keeps its focus.
struct BatteryView {
    root: gtk::Box,
    charge: gtk::Label,
    level: gtk::LevelBar,
    health_row: gtk::ListBoxRow,
    health: gtk::Label,
    limit_row: gtk::ListBoxRow,
    limit_subtitle: gtk::Label,
    limit: gtk::Switch,
    /// Who set a limit that isn't UPower's.
    limit_note: gtk::Label,
    /// Opens the dialog that changes the limits; only where the kernel has them.
    change: gtk::Button,
    /// The limit as last shown, for the dialog.
    current: Rc<RefCell<Option<sway_things_core::power::ChargeLimit>>>,
    /// Set while the switch is moved to UPower's state.
    updating: Rc<Cell<bool>>,
}

impl BatterySection {
    /// The section, appended to `content`, hidden until a battery is found.
    fn new(content: &gtk::Box) -> Self {
        let root = gtk::Box::new(gtk::Orientation::Vertical, 0);
        root.set_visible(false);
        content.append(&root);
        Self {
            inner: Rc::new(BatteryInner {
                root,
                views: RefCell::default(),
                upower: RefCell::default(),
                tasks: RefCell::default(),
            }),
        }
    }

    /// Connects to UPower on `bus` and follows it until the section goes.
    fn follow(&self, bus: Bus) {
        let weak = Rc::downgrade(&self.inner);
        let task = glib::spawn_future_local(async move {
            let Ok(upower) = Upower::connect(&bus).await else {
                return;
            };
            if let Some(inner) = weak.upgrade() {
                inner.upower.replace(Some(upower.clone()));
            }
            let changes = upower.changes().await;
            if !refresh_batteries(&weak).await {
                return;
            }
            if let Ok(changes) = changes {
                follow_changes(changes, THROTTLE, || refresh_batteries(&weak)).await;
            }
        });
        self.inner.tasks.borrow_mut().push(task);
    }

    /// Shows `batteries`; none hides the section.
    fn show(&self, batteries: &[Battery]) {
        let inner = &self.inner;
        inner.root.set_visible(!batteries.is_empty());
        let same = {
            let views = inner.views.borrow();
            views.len() == batteries.len()
                && views
                    .iter()
                    .zip(batteries)
                    .all(|((path, _), battery)| *path == battery.path)
        };
        if !same {
            for (_, view) in inner.views.take() {
                inner.root.remove(&view.root);
            }
            let several = batteries.len() > 1;
            let views = batteries
                .iter()
                .map(|battery| {
                    let view = self.view(battery, several);
                    inner.root.append(&view.root);
                    (battery.path.clone(), view)
                })
                .collect();
            inner.views.replace(views);
        }
        for ((_, view), battery) in inner.views.borrow().iter().zip(batteries) {
            view.show(battery);
        }
    }

    /// The view of `battery`, one of `several`.
    fn view(&self, battery: &Battery, several: bool) -> BatteryView {
        let title = if several && !battery.name.is_empty() {
            trf(
                // TRANSLATORS: The heading of one of several batteries, with its maker and
                // model, such as "Battery: Sunwoda 5B11M90046".
                msg!("Battery: {name}"),
                &[("name", &battery.name)],
            )
        } else {
            tr(msg!("Battery")).to_owned()
        };
        let root = gtk::Box::new(gtk::Orientation::Vertical, 0);
        // The Power Mode section comes first, so a battery is never the page's first section.
        root.append(&heading(&title, false));
        let list = gtk::ListBox::new();
        section(&list, &title);
        root.append(&list);

        let charge = subtitle();
        let level = gtk::LevelBar::for_interval(0.0, 100.0);
        level.set_valign(gtk::Align::Center);
        level.set_size_request(120, -1);
        level.update_property(&[gtk::accessible::Property::Label(tr(msg!("Charge")))]);
        list.append(&list_row(&row(
            &gtk::Label::new(Some(tr(msg!("Charge")))),
            &charge,
            &[level.upcast_ref()],
        )));

        let health = subtitle();
        let health_row = list_row(&row(
            &gtk::Label::new(Some(tr(msg!("Health")))),
            &health,
            &[],
        ));
        list.append(&health_row);

        let limit = gtk::Switch::new();
        limit.set_valign(gtk::Align::Center);
        let limit_title = tr(msg!("Limit charging to protect the battery"));
        limit.update_property(&[gtk::accessible::Property::Label(limit_title)]);
        let limit_subtitle = subtitle();
        let edit = gtk::Button::with_label(tr(msg!("Change…")));
        edit.set_valign(gtk::Align::Center);
        edit.update_property(&[gtk::accessible::Property::Label(tr(msg!(
            "Change the charge limit"
        )))]);
        let limit_row = list_row(&row(
            &gtk::Label::new(Some(limit_title)),
            &limit_subtitle,
            &[edit.upcast_ref(), limit.upcast_ref()],
        ));
        list.append(&limit_row);
        let limit_note = note(false);
        root.append(&limit_note);
        let error = note(true);
        root.append(&message::wrap(message::Kind::Error, &error));

        let updating = Rc::new(Cell::new(false));
        let weak = Rc::downgrade(&self.inner);
        let path = battery.path.clone();
        let flag = Rc::clone(&updating);
        let shown_error = error.clone();
        limit.connect_state_set(move |_, on| {
            if !flag.get() {
                if let Some(inner) = weak.upgrade() {
                    Self { inner }.set_limit(&path, on, &shown_error);
                }
            }
            glib::Propagation::Stop
        });
        let current: Rc<RefCell<Option<sway_things_core::power::ChargeLimit>>> = Rc::default();
        let weak = Rc::downgrade(&self.inner);
        let shown = Rc::clone(&current);
        edit.connect_clicked(move |button| {
            let Some(limit) = shown.borrow().clone() else {
                return;
            };
            let Some(supply) = limit.supply.clone() else {
                return;
            };
            let parent = button.root().and_downcast::<gtk::Window>();
            let weak = weak.clone();
            limit::open(parent.as_ref(), &supply, &limit, move || {
                let reads = weak.clone();
                let task = glib::spawn_future_local(async move {
                    refresh_batteries(&reads).await;
                });
                if let Some(inner) = weak.upgrade() {
                    inner.tasks.borrow_mut().push(task);
                }
            });
        });
        BatteryView {
            root,
            charge,
            level,
            health_row,
            health,
            limit_row,
            limit_subtitle,
            limit,
            limit_note,
            change: edit,
            current,
            updating,
        }
    }

    /// Switches the charge limit of the battery at `path`; a failure shows in `error`.
    fn set_limit(&self, path: &str, on: bool, error: &gtk::Label) {
        let Some(upower) = self.inner.upower.borrow().clone() else {
            return;
        };
        let weak = Rc::downgrade(&self.inner);
        let path = path.to_owned();
        let error = error.clone();
        let task = glib::spawn_future_local(async move {
            let sent = upower.set_charge_limit(&path, on).await;
            set_hint(
                &error,
                sent.err().map(|error| error.text().translated()).as_deref(),
            );
            refresh_batteries(&weak).await;
        });
        self.inner.tasks.borrow_mut().push(task);
    }

    /// The texts of the rows of the batteries, for tests.
    pub fn texts(&self) -> Vec<String> {
        if !self.inner.root.is_visible() {
            return Vec::new();
        }
        crate::widgets::list::labels_in(self.inner.root.upcast_ref())
    }

    /// The charge limit's switch of the first battery if it shows, for tests.
    pub fn limit(&self) -> Option<gtk::Switch> {
        let views = self.inner.views.borrow();
        let (_, view) = views.first()?;
        view.limit_row.is_visible().then(|| view.limit.clone())
    }
}

impl BatteryView {
    /// Puts `battery` into the rows.
    fn show(&self, battery: &Battery) {
        let percent = trf(
            msg!("{percent} %"),
            &[("percent", &battery.percent.to_string())],
        );
        let state = tr(battery.state.title());
        let left = match battery.state {
            State::Discharging => battery.to_empty.map(|left| {
                trf(
                    // TRANSLATORS: How long the battery lasts, such as "1 h 25 min left".
                    msg!("{time} left"),
                    &[("time", &duration(left))],
                )
            }),
            State::Charging => battery.to_full.map(|left| {
                trf(
                    // TRANSLATORS: How long until the battery is full, such as
                    // "1 h 25 min until full".
                    msg!("{time} until full"),
                    &[("time", &duration(left))],
                )
            }),
            _ => None,
        };
        let parts: Vec<String> = [Some(percent), Some(state.to_owned()), left]
            .into_iter()
            .flatten()
            .collect();
        self.charge.set_text(&parts.join(" · "));
        self.level.set_value(f64::from(battery.percent));

        let mut health = Vec::new();
        if let Some(percent) = battery.health {
            health.push(trf(
                // TRANSLATORS: How much a battery holds against when it was new, such as
                // "87 % of its original capacity".
                msg!("{percent} % of its original capacity"),
                &[("percent", &percent.to_string())],
            ));
        }
        if let Some(cycles) = battery.cycles {
            health.push(ntrf(
                msg_plural!("{count} charge cycle", "{count} charge cycles"),
                usize::try_from(cycles).unwrap_or(usize::MAX),
                &[("count", &cycles.to_string())],
            ));
        }
        if let Some(technology) = battery.technology.title() {
            health.push(tr(technology).to_owned());
        }
        self.health_row.set_visible(!health.is_empty());
        self.health.set_text(&health.join(" · "));

        self.limit_row.set_visible(battery.limit.is_some());
        if let Some(limit) = &battery.limit {
            self.updating.set(true);
            self.limit.set_state(limit.enabled);
            self.limit.set_active(limit.enabled);
            self.limit.set_sensitive(limit.switchable());
            self.updating.set(false);
            let others: Vec<String> = limit
                .others()
                .map(|file| file.display().to_string())
                .collect();
            let elsewhere = match () {
                () if !others.is_empty() => Some(trf(
                    // TRANSLATORS: The charge limit is written by a file of the system at boot,
                    // such as /etc/tmpfiles.d/battery.conf or /etc/tlp.conf.
                    msg!(
                        "Set by {file}. Change it there or with “Change…”, because switching it \
                         here would undo it until the next start."
                    ),
                    &[("file", &others.join(", "))],
                )),
                () if limit.ours() => Some(trf(
                    msg!("Set with “Change…” in {file}, at every start"),
                    &[("file", &sway_things_core::power::LIMIT_FILE)],
                )),
                () if limit.set_elsewhere() => Some(
                    tr(msg!(
                        "Set outside Sway Things. Change it where it was set, because switching it \
                         here would undo it."
                    ))
                    .to_owned(),
                ),
                () => None,
            };
            set_hint(&self.limit_note, elsewhere.as_deref());
            self.change.set_visible(limit.supply.is_some());
            self.current.replace(Some(limit.clone()));
            let text = match (limit.start, limit.end) {
                (Some(start), Some(end)) => trf(
                    msg!("Stops charging at {end} % and charges again below {start} %"),
                    &[("end", &end.to_string()), ("start", &start.to_string())],
                ),
                (None, Some(end)) => trf(
                    msg!("Stops charging at {end} %"),
                    &[("end", &end.to_string())],
                ),
                _ => tr(msg!(
                    "Stops charging before the battery is full, as the firmware sets it"
                ))
                .to_owned(),
            };
            self.limit_subtitle.set_text(&text);
        } else {
            set_hint(&self.limit_note, None);
        }
    }
}

/// Reads UPower again and shows the batteries; false once the section is gone. Without UPower
/// the section hides.
async fn refresh_batteries(weak: &std::rc::Weak<BatteryInner>) -> bool {
    let Some(upower) = weak
        .upgrade()
        .and_then(|inner| inner.upower.borrow().clone())
    else {
        return weak.upgrade().is_some();
    };
    let batteries = upower.batteries().await.unwrap_or_default();
    let Some(inner) = weak.upgrade() else {
        return false;
    };
    BatterySection { inner }.show(&batteries);
    true
}
