// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The settings behind the window: the core's [`Applier`], the include status, and the watchers
//! that keep both current.
//!
//! Rows read what to show from a copy of the state ([`Model::view`]), so they never wait for a
//! change in progress. A change ([`Model::set`]) is queued and sent by one task at a time; for a
//! setting that changes again before its turn (a slider being dragged) only the newest value is
//! sent. The settings files and the generated files are written [`SAVE_DELAY`] after the last
//! change. The model tells the rows when to read again (`changed`), when a change failed
//! (`failed`) and when something went wrong that isn't one row's (`problem`).
//!
//! A risky setting (an input device switched off, the keyboard layout) changes through the core's
//! safety net: it is tried live, and only stored when the user keeps it ([`Model::keep`]).
//! [`Model::revert`], or the end of the countdown, puts the old value back. While the change
//! waits ([`Model::pending_change`]), its row shows the tried value. [`Model::try_risky_all`]
//! tries several settings of one device as one such change: the layouts with their variants.
//! [`Model::switch_layout`] switches the keyboard layout in use, which stores nothing.
//!
//! A row's indicators act through the model too: [`Model::reset`] removes a stored value (a risky
//! one through the safety net), [`Model::move_to`] moves it between the shared file and the host
//! overlay, [`Model::let_config_win`] hands a setting back to the user's config, and
//! [`Model::reset_page`] removes every stored value of a page that can't lock the user out.
//! [`Model::report`] says where the user's config sets a setting too.
//!
//! Settings that sway only reads while it loads its config wait for a reload
//! ([`Model::waiting`]); [`Model::reload_sway`] saves and asks sway for one. A reload from
//! elsewhere (`swaymsg reload`, a key binding) counts too: sway reports each one.
//!
//! The outputs are kept current the same way ([`Model::outputs`]): an [`OutputWatch`] reads them
//! again on each `output` event, and a value of an output that nothing sets shows what it runs
//! with.
//!
//! In a session, the model also keeps the input devices current ([`Model::devices`]): a
//! [`DeviceWatch`] reads them again on each `input` event of sway, and the devices that only have
//! stored values are listed too. Without a session only those are known.

mod backlog;
mod bar;
mod bar_trial;
mod changed;
mod displays;
mod helpers;
mod kanshi;
pub(crate) mod measure;
mod queue;
mod watch;

pub use self::bar::BarController;
pub use self::bar_trial::{BarBefore, BarChange, BarTrial, SwitchedBack};
use self::changed::Changed;
pub use self::displays::DisplaysController;
use self::displays::DisplaysOp;
pub use self::kanshi::KanshiLook;
use std::path::Path;
use std::rc::Rc;

use crate::i18n::{Msg, msg, tr, trf};
use gtk::glib;
use gtk::glib::closure_local;
use gtk::prelude::*;
use gtk::subclass::prelude::*;
use sway_things_core::apply::{Applier, Opened, PageReset, Pending, Persisted, StoredValue};
pub use sway_things_core::apps::autostart::Start;
use sway_things_core::conflict::{Known, Report};
use sway_things_core::devices::Devices;
use sway_things_core::generate::{self, GeneratedFile, Locations, OnDisk, SwayValidator};
use sway_things_core::gsettings::{A11Y_INTERFACE, GSettingsStore, INTERFACE};
use sway_things_core::include::{IncludeStatus, IncludeWatch, ReadOnly};
use sway_things_core::ipc::Compositor;
use sway_things_core::live::Waiting;
use sway_things_core::outputs::profiles::Profiles;
use sway_things_core::participant::Done;
use sway_things_core::paths::Layer;
use sway_things_core::registry::{Apply, ConfigFile, Page, Registry, Setting, Value};
use sway_things_core::state::State;
use sway_things_core::sway_outputs::Outputs;
use sway_things_core::ui_state::UiState;
use sway_things_core::view::SettingView;

// Messages used inside `glib::clone!` blocks, which xgettext can't look into: they are marked
// out here.
/// The problem when the connected devices can't be followed.
const NO_DEVICES: Msg = msg!("Connected devices can't be listed: {error}");
/// The problem when the reloads of sway can't be followed.
const NO_RELOADS: Msg = msg!("Reloads of sway from elsewhere won’t show: {error}");
/// The problem when the connected displays can't be followed.
const NO_DISPLAYS: Msg = msg!("Displays can't be listed: {error}");

/// The preference whether collapsed sections are remembered across restarts.
const REMEMBER_SECTIONS: &str = sway_things_core::registry::app::REMEMBER_COLLAPSED_SECTIONS;

/// Whether `state` asks to remember collapsed sections (`app.remember_collapsed_sections`).
fn remembers_sections(state: &State) -> bool {
    let value = state.get(REMEMBER_SECTIONS, None).cloned().or_else(|| {
        state
            .registry()
            .get(REMEMBER_SECTIONS)
            .map(Setting::default_value)
    });
    value == Some(Value::Bool(true))
}

/// What the model does next, one at a time.
#[derive(Debug, Clone, PartialEq)]
enum Op {
    /// Changes a setting; a risky one is tried with the safety net.
    Set {
        key: &'static str,
        device: Option<String>,
        value: Value,
    },
    /// Tries several risky settings of one device as one change with the safety net: each
    /// gets a new value, or with `None` its stored value is removed.
    TryRiskyAll {
        device: Option<String>,
        changes: Vec<(&'static str, Option<Value>)>,
    },
    /// Switches the active keyboard layout of a keyboard, or of all of them, to the one at an
    /// index.
    SwitchLayout { device: Option<String>, index: u8 },
    /// Removes a stored value; a risky one is tried with the safety net.
    Reset {
        key: &'static str,
        device: Option<String>,
    },
    /// Moves a stored value to another settings file.
    MoveTo {
        key: &'static str,
        device: Option<String>,
        layer: Layer,
    },
    /// Removes the stored values of a setting, so the user's config decides it.
    LetConfigWin(Report),
    /// Removes every stored value of a page, except those of risky settings.
    ResetPage(Page),
    /// Puts back what the last reset of a page removed.
    UndoPageReset(Page),
    /// Keeps the risky change that waits.
    Keep,
    /// Reverts the risky change that waits.
    Revert,
    /// Saves the settings files and writes the generated files.
    Persist,
    /// Runs what follows a change of these settings in the session
    /// ([`Applier::after_change`]), and hands what each did to the pages (`followed`).
    AfterChange(Vec<&'static str>),
    /// An operation of the displays that isn't a change of one setting.
    Displays(DisplaysOp),
    /// An operation of the session: loading, writing and reloading the files, starting the
    /// autostart entries, the bar.
    Session(SessionOp),
}

/// What the model does with the session and its files, besides changing a setting.
#[derive(Debug, Clone, PartialEq)]
enum SessionOp {
    /// Loads the settings files that changed on disk.
    Reload,
    /// Saves, then asks sway to reload its config.
    ReloadSway,
    /// Notes that sway reloaded its config.
    SwayReloaded,
    /// Writes a generated file that was changed outside Sway Things.
    Overwrite(ConfigFile),
    /// Starts autostart entries in the session now, by hand. It stores nothing, so it needs no
    /// include line.
    StartAutostart(Start),
    /// Stores the module definitions of the bar and sets up the bar with them.
    BarModules(sway_things_core::bar::Modules),
    /// A step of setting up another bar.
    Bar(BarOp),
    /// Has the waybar processes of the session that run our config read it again.
    ReloadBar,
    /// Shows the next picture of the collection of an output, or of every output.
    NextPicture(Option<String>),
    /// Goes back to the picture before it.
    PreviousPicture(Option<String>),
    /// Shows a picture of the collection of an output, or of every output, or the first picture
    /// of a folder of it.
    ShowPicture(Option<String>, std::path::PathBuf),
    /// Gives the first collection the name of the second.
    RenameCollection(String, String),
    /// Restores the snapshot of the history with this id, behind the safety net.
    TryRestore(String),
    /// Imports the settings of this exported file, behind the safety net.
    TryImport(String),
}

/// A step of setting up another bar than the one of now, and of taking it back.
#[derive(Debug, Clone, PartialEq)]
enum BarOp {
    /// Notes the bar as it is now, before another one takes its place as a whole: this change of it,
    /// if that waits to be kept.
    Note(Option<BarChange>),
    /// Keeps the new bar that waits.
    Keep,
    /// The bar before the new one is stored again: nothing waits any more.
    Reverted,
    /// Takes back a new bar that nobody kept before the app ended.
    Recover,
    /// Another bar took the place of the noted one for good.
    Replaced,
    /// Has waybar start again for a bar that is about to be set up as a whole.
    StartAnew,
}

/// What the model works with once it is loaded.
#[derive(Debug)]
struct Core {
    /// `None` while a task uses it.
    applier: Option<Applier>,
    /// The socket of the sway session, if there is one.
    socket: Option<std::path::PathBuf>,
    /// The displays remembered per combination, as of the last change.
    profiles: Option<Profiles>,
    /// The state as of the last change, for the rows to read.
    state: State,
    /// The risky change that waits to be kept or reverted, as of the last change.
    pending: Option<Pending>,
    /// The stored changes that wait for a reload of sway or the next login, as of the last
    /// change.
    waiting: Waiting,
    status: IncludeStatus,
    compositor: Compositor,
    locations: Locations,
    /// What validates the generated files, as the applier has it.
    validator: SwayValidator,
    /// The input devices: connected ones as of the last event, and those with stored values.
    devices: Devices,
    /// Whether the connected devices are known: in a session, once the device watch runs.
    devices_known: bool,
    /// The outputs: connected ones as of the last event, and those with stored values.
    outputs: Outputs,
    /// Whether the connected outputs are known: in a session, once the output watch runs.
    outputs_known: bool,
    /// Whether changes are saved by themselves and followed in the session (not in tests, where
    /// saving would run sway and the follow-ups would start programs of the session the tests
    /// run in).
    autosave: bool,
    /// Which sections are collapsed, saved while `app.remember_collapsed_sections` is on, and the
    /// format of colors.
    ui: UiState,
    /// Where settings are copied to GSettings, read for what a setting that lives only there has
    /// now.
    desktop: Rc<dyn GSettingsStore>,
    /// The files for the notification daemons and the session bus to reach the daemon on;
    /// neither for a model made for tests, unless the applier was given them.
    daemon_files: Option<sway_things_core::notifications::files::Files>,
    daemon_bus: Option<sway_things_core::notifications::Notifications>,
}

impl Core {
    /// The devices and outputs that the lines of the user's config are matched with.
    fn known(&self) -> Known<'_> {
        Known {
            devices: Some(&self.devices),
            outputs: Some(&self.outputs),
        }
    }
}

mod imp {
    use std::cell::{Cell, RefCell};
    use std::sync::OnceLock;

    use gtk::glib;
    use gtk::glib::subclass::Signal;
    use gtk::prelude::*;
    use gtk::subclass::prelude::*;

    #[derive(Debug, Default)]
    pub struct Model {
        pub(super) core: RefCell<Option<super::Core>>,
        pub(super) error: RefCell<Option<String>>,
        pub(super) queue: RefCell<super::backlog::Backlog>,
        /// What the last reset of each page removed, to put it back.
        pub(super) before_reset: RefCell<Vec<(super::Page, Vec<super::StoredValue>)>>,
        pub(super) busy: Cell<bool>,
        /// What changed since the model last said `changed`, while that waits to be said.
        pub(super) gathered: RefCell<Option<super::Changed>>,
        /// What changed, while the model says `changed`.
        pub(super) saying: RefCell<Option<super::Changed>>,
        /// Who set up the displays when last looked.
        pub(super) displays: Cell<sway_things_core::sway_outputs::Displays>,
        /// What was seen of kanshi when last looked.
        pub(super) kanshi: RefCell<super::KanshiLook>,
        /// When the displays page last looked for kanshi.
        pub(super) kanshi_looked: Cell<Option<std::time::Instant>>,
        /// Whether to look for kanshi at all: not for a model made for tests, so they don't
        /// depend on the machine they run on.
        pub(super) looks_for_kanshi: Cell<bool>,
        pub(super) save_planned: Cell<bool>,
        /// What the last save failed with, so tries that fail the same way are told once.
        pub(super) save_problem: RefCell<Option<String>>,
        /// Whether the settings files changed while they couldn't be loaded.
        pub(super) reload_missed: Cell<bool>,
        /// The page being built, or whose callback runs: what subscribes to `changed` now
        /// belongs to it.
        pub(super) building: Cell<Option<super::Page>>,
        /// The page the window shows.
        pub(super) showing: Cell<Option<super::Page>>,
        /// The pages that skipped a `changed` while out of sight.
        pub(super) stale: RefCell<Vec<super::Page>>,
        /// The page whose callbacks alone run in the `changed` said now, to bring it up to date.
        pub(super) replaying: Cell<Option<super::Page>>,
        /// Whether the collapsed sections are being written now, off the main context.
        pub(super) ui_saving: Cell<bool>,
        /// Whether they changed again while being written, so they are written once more.
        pub(super) ui_again: Cell<bool>,
        /// Counts the changes of the outputs, so only the last one has the pictures looked at.
        pub(super) outputs_seen: Cell<u64>,
        /// The GSettings schemas Apps Look & Feel and Accessibility show, watched for changes
        /// made with other tools.
        pub(super) desktop_watch: RefCell<Vec<gtk::gio::Settings>>,
        /// Where programs are looked for, a list like `$PATH`: `$PATH` itself unless a test
        /// sets its own.
        pub(super) search_path: RefCell<Option<std::ffi::OsString>>,
        /// Which programs are installed, as last looked.
        pub(super) helpers: RefCell<Option<sway_things_core::helpers::Look>>,
        /// Whether to look which are at all: not for a model made for tests, until it has a
        /// path of its own.
        pub(super) looks_for_helpers: Cell<bool>,
        /// How many looks were asked for, so only the last one counts.
        pub(super) helpers_asked: Cell<u64>,
        /// The files of the Apps & Autostart page that weren't written when last saved, so each
        /// is told once.
        pub(super) other_problems: RefCell<Vec<sway_things_core::manifest::Problem>>,
        /// The settings that changed since their follow-ups last ran, while those wait for the
        /// settings to stand still.
        pub(super) to_follow: RefCell<std::collections::BTreeSet<&'static str>>,
        /// The wait for the settings to stand still before their follow-ups run.
        pub(super) follow_planned: RefCell<Option<glib::SourceId>>,
        /// The bar's part: what the Bar page reads of its files, kept between reads.
        pub(super) bar: RefCell<super::bar::BarCache>,
        /// The new bar that waits to be kept.
        pub(super) bar_trials: RefCell<super::bar_trial::Trials>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Model {
        const NAME: &'static str = "StModel";
        type Type = super::Model;
    }

    impl ObjectImpl for Model {
        fn signals() -> &'static [Signal] {
            static SIGNALS: OnceLock<Vec<Signal>> = OnceLock::new();
            SIGNALS.get_or_init(|| {
                vec![
                    // The state or the include status changed: read again what to show.
                    Signal::builder("changed").build(),
                    // A change failed: key, device ("" for none) and the message.
                    Signal::builder("failed")
                        .param_types([
                            String::static_type(),
                            String::static_type(),
                            String::static_type(),
                        ])
                        .build(),
                    // Something went wrong that isn't one setting's: the message.
                    Signal::builder("problem")
                        .param_types([String::static_type()])
                        .build(),
                    // A follow-up of a change ran: what it did, a `participant::Done` in a
                    // `BoxedAnyObject`.
                    Signal::builder("followed")
                        .param_types([glib::BoxedAnyObject::static_type()])
                        .build(),
                ]
            })
        }
    }
}

glib::wrapper! {
    /// The settings behind the window.
    pub struct Model(ObjectSubclass<imp::Model>);
}

impl Default for Model {
    fn default() -> Self {
        glib::Object::new()
    }
}

impl Model {
    /// Loads the settings files, connects to sway (or finds the installed one without a
    /// session), reads the user's config and starts watching both. If that fails, the model has
    /// an [error](Model::error) and no settings.
    pub async fn load() -> Self {
        let model = Self::default();
        model.imp().looks_for_kanshi.set(true);
        model.imp().looks_for_helpers.set(true);
        let path = model.search_path();
        let helpers = gtk::gio::spawn_blocking(move || {
            sway_things_core::helpers::Look::read(path.as_deref())
        });
        match Self::connect().await {
            Ok((applier, watch)) => {
                let state_watch = applier.state().watch();
                model
                    .imp()
                    .displays
                    .set(applier.sessions().displays().setup());
                model.start(applier, watch.status().clone(), true);
                // kanshi started or stopped since the files were written: the lines for the
                // displays go or come back. Only a file as Sway Things wrote it is replaced.
                let outdated = model.generated().await.is_some_and(|files| {
                    files.iter().any(|(file, on_disk)| {
                        on_disk.file == ConfigFile::Output
                            && on_disk.ownership == Ok(sway_things_core::manifest::Ownership::Ours)
                            && on_disk.content.as_deref() != Some(file.text().as_str())
                    })
                });
                if outdated {
                    model.queue(Op::Persist);
                }
                model.watch_config(watch);
                model.watch_kanshi();
                model.watch_desktop();
                match state_watch {
                    Ok(watcher) => model.watch_state(watcher),
                    Err(error) => model.emit_problem(&trf(
                        msg!("Changes to the settings files from outside won't show: {error}"),
                        &[("error", &error.text().translated())],
                    )),
                }
                model.watch_bar();
            }
            Err(error) => {
                model.imp().error.replace(Some(error));
            }
        }
        if let Ok(look) = helpers.await {
            model.set_helpers(look);
        }
        model
    }

    async fn connect() -> Result<(Applier, IncludeWatch), String> {
        let Opened {
            applier,
            status,
            main,
        } = Applier::open()
            .await
            .map_err(|error| error.text().translated())?;
        let locations = applier.locations().clone();
        let watch = gtk::gio::spawn_blocking(move || {
            IncludeWatch::starting_from(main, locations, status)
                .map_err(|error| error.text().translated())
        })
        .await
        .unwrap_or_else(|_| Err(tr(msg!("Your sway config can't be watched")).to_owned()))?;
        Ok((applier, watch))
    }

    /// A model like [`Model::with_applier`] that saves by itself, as the app's does: for tests.
    pub fn with_autosave(applier: Applier, status: IncludeStatus) -> Self {
        let model = Self::default();
        model.start(applier, status, true);
        model
    }

    /// A model of `applier` with the include status `status`, which never changes, and nothing
    /// saved by itself: for tests.
    pub fn with_applier(applier: Applier, status: IncludeStatus) -> Self {
        let model = Self::default();
        model.start(applier, status, false);
        model
    }

    fn start(&self, applier: Applier, status: IncludeStatus, autosave: bool) {
        let socket = applier.socket();
        let mut devices = Devices::default();
        devices.set_stored(applier.state());
        let mut outputs = Outputs::default();
        outputs.set_stored(applier.state());
        let ui_path = applier.state().paths().ui();
        let ui = UiState::load(ui_path);
        let ui = if remembers_sections(applier.state()) {
            ui
        } else {
            ui.without_collapsed()
        };
        let desktop = applier.gsettings();
        let core = Core {
            ui,
            profiles: applier.sessions().displays().profiles().cloned(),
            state: applier.state().clone(),
            pending: applier.pending().cloned(),
            waiting: applier.waiting().clone(),
            compositor: applier.compositor(),
            locations: applier.locations().clone(),
            validator: applier.validator().clone(),
            daemon_files: applier.sessions().daemon().files().cloned(),
            daemon_bus: applier.sessions().daemon().bus().cloned(),
            applier: Some(applier),
            socket: socket.clone(),
            status,
            devices,
            devices_known: false,
            outputs,
            outputs_known: false,
            autosave,
            desktop,
        };
        self.imp().core.replace(Some(core));
        // The programs that follow the settings follow them as they are now: the hook started
        // them at login, before a change from elsewhere.
        if autosave {
            let keys = Registry::builtin().iter().map(Setting::key).collect();
            self.queue(Op::AfterChange(keys));
            self.queue(Op::Session(SessionOp::Bar(BarOp::Recover)));
        }
        if let Some(socket) = socket {
            self.watch_devices(socket.clone());
            self.watch_outputs(socket.clone());
            self.watch_reloads(socket);
        }
    }

    /// Follows `org.gnome.desktop.interface` and `org.gnome.desktop.a11y.interface`, so a theme,
    /// font, style or aid changed with another tool shows at once. Nothing for a schema that isn't
    /// installed. Not in tests, which never read the user's GSettings.
    fn watch_desktop(&self) {
        let Some(source) = gtk::gio::SettingsSchemaSource::default() else {
            return;
        };
        let watches = [INTERFACE, A11Y_INTERFACE]
            .into_iter()
            .filter_map(|id| source.lookup(id, true))
            .map(|schema| {
                let settings = gtk::gio::Settings::new_full(
                    &schema,
                    gtk::gio::SettingsBackend::NONE,
                    None::<&str>,
                );
                let model = self.downgrade();
                settings.connect_changed(None, move |_, _| {
                    if let Some(model) = model.upgrade() {
                        model.emit_changed();
                    }
                });
                settings
            })
            .collect();
        self.imp().desktop_watch.replace(watches);
    }

    /// Why the settings couldn't be loaded, if they couldn't.
    pub fn error(&self) -> Option<String> {
        self.imp().error.borrow().clone()
    }

    /// What a row shows for `setting`, for the whole session or input type, or for one input
    /// `device`. `None` if the settings couldn't be loaded.
    pub fn view(&self, setting: &'static Setting, device: Option<&str>) -> Option<SettingView> {
        let core = self.imp().core.borrow();
        let core = core.as_ref()?;
        let view = SettingView::with_desktop(
            setting,
            device,
            &core.state,
            &core.status,
            core.compositor,
            core.known(),
            core.desktop.as_ref(),
        );
        let effect = sway_things_core::apply::InEffect {
            pending: core.pending.as_ref(),
            kanshi: self.kanshi_runs().then_some(&core.outputs),
        };
        let view = sway_things_core::apply::in_effect(view, setting, device, &core.state, &effect);
        Some(view.lacking(self.lack(setting)))
    }

    /// Who sets up the displays: kanshi if it is set up for it (for a model that looks).
    fn detect_displays(&self) -> sway_things_core::sway_outputs::Displays {
        if !self.imp().looks_for_kanshi.get() {
            return sway_things_core::sway_outputs::Displays::Sway;
        }
        let core = self.imp().core.borrow();
        core.as_ref()
            .map_or(sway_things_core::sway_outputs::Displays::Sway, |core| {
                sway_things_core::outputs::detect_displays(&core.status, &core.locations)
            })
    }

    /// Whether kanshi set up the displays when the model last looked.
    fn kanshi_runs(&self) -> bool {
        self.imp().displays.get().is_kanshi()
    }

    /// Whether kanshi sets up `setting` rather than Sway Things: a setting of the displays while
    /// kanshi set them up when the model last looked.
    pub fn kanshi_sets_up(&self, setting: &Setting) -> bool {
        self.kanshi_runs() && setting.sets_up_display()
    }

    /// The input devices: in a session the connected ones, then those that only have stored
    /// values. `None` if the settings couldn't be loaded.
    pub fn devices(&self) -> Option<Devices> {
        self.imp()
            .core
            .borrow()
            .as_ref()
            .map(|core| core.devices.clone())
    }

    /// The outputs: in a session the connected ones, then those that only have stored values.
    /// `None` if the settings couldn't be loaded.
    pub fn outputs(&self) -> Option<Outputs> {
        self.imp()
            .core
            .borrow()
            .as_ref()
            .map(|core| core.outputs.clone())
    }

    /// Whether the connected outputs are known. Without a session, or before the output watch
    /// has read them, only the outputs with stored values are listed.
    pub fn outputs_known(&self) -> bool {
        self.imp()
            .core
            .borrow()
            .as_ref()
            .is_some_and(|core| core.outputs_known)
    }

    /// Whether the connected devices are known. Without a session, or before the device watch
    /// has read them, only the devices with stored values are listed.
    pub fn devices_known(&self) -> bool {
        self.imp()
            .core
            .borrow()
            .as_ref()
            .is_some_and(|core| core.devices_known)
    }

    /// The connected outputs, each its name and a label to show (make and model), as of the
    /// last change. Empty without a session.
    pub fn output_choices(&self) -> Vec<(String, String)> {
        let core = self.imp().core.borrow();
        let Some(core) = core.as_ref() else {
            return Vec::new();
        };
        core.outputs
            .iter()
            .filter(|output| output.is_connected())
            .map(|output| {
                let product = output.label();
                let label = if product == output.name() {
                    product
                } else {
                    trf(
                        msg!("{product} ({output})"),
                        &[("product", &product), ("output", &output.name())],
                    )
                };
                (output.name().to_owned(), label)
            })
            .collect()
    }

    /// A copy of the stored settings. `None` if they couldn't be loaded.
    pub fn state(&self) -> Option<State> {
        self.imp()
            .core
            .borrow()
            .as_ref()
            .map(|core| core.state.clone())
    }

    /// What `read` finds in the stored settings, without a copy of them as [`Model::state`]
    /// makes.
    pub fn with_state<T>(&self, read: impl FnOnce(&State) -> T) -> Option<T> {
        let core = self.imp().core.borrow();
        core.as_ref().map(|core| read(&core.state))
    }

    /// The risky change that waits to be kept or reverted, if there is one.
    pub fn pending_change(&self) -> Option<Pending> {
        self.imp()
            .core
            .borrow()
            .as_ref()
            .and_then(|core| core.pending.clone())
    }

    /// Whether a banner asks to keep something: a risky change or a new bar. Until that is decided,
    /// nothing else offers to undo itself.
    pub fn asks_to_keep(&self) -> bool {
        self.pending_change().is_some() || self.bar().trial().is_some()
    }

    /// The stored changes that wait for a reload of sway or the next login. `None` if the
    /// settings couldn't be loaded.
    pub fn waiting(&self) -> Option<Waiting> {
        self.imp()
            .core
            .borrow()
            .as_ref()
            .map(|core| core.waiting.clone())
    }

    /// Saves the changes and asks sway to reload its config, so the changes that wait for a
    /// reload take effect. A failure is shown in the banner above the page.
    pub fn reload_sway(&self) {
        self.queue(Op::Session(SessionOp::ReloadSway));
    }

    /// Starts `start` in the session now, after what is queued, as at login. Changes not saved
    /// yet are saved first, so the files it needs are there. Without a session, the window says
    /// so.
    pub fn start_autostart(&self, start: Start) {
        self.queue(Op::Session(SessionOp::StartAutostart(start)));
    }

    /// What Sway Things writes to each generated file for the current settings. Nothing is
    /// read or written. `None` if the settings couldn't be loaded.
    pub fn generated_files(&self) -> Option<Vec<GeneratedFile>> {
        let core = self.imp().core.borrow();
        let core = core.as_ref()?;
        Some(generate::generate_for(
            core.state.registry(),
            &core.state,
            core.compositor,
            self.imp().displays.get(),
        ))
    }

    /// Whether sway or kanshi runs `sway-things` for a hook with the current settings.
    pub fn runs_hooks(&self) -> bool {
        self.generated_files()
            .is_some_and(|files| generate::run_hooks(&files, self.imp().displays.get()))
    }

    /// What Sway Things writes to each generated file for the current settings, and the file as
    /// it is on disk, read now on a thread of its own, so the window never waits for the disk.
    /// Nothing is written. `None` if the settings couldn't be loaded.
    pub async fn generated(&self) -> Option<Vec<(GeneratedFile, OnDisk)>> {
        let files = self.generated_files()?;
        let locations = self.imp().core.borrow().as_ref()?.locations.clone();
        let read = files.clone();
        let on_disk = gtk::gio::spawn_blocking(move || generate::on_disk(&read, &locations))
            .await
            .ok()?;
        Some(files.into_iter().zip(on_disk).collect())
    }

    /// What validates the generated files: `sway --validate`, or what the applier was given.
    /// `None` if the settings couldn't be loaded.
    pub fn validator(&self) -> Option<SwayValidator> {
        self.imp()
            .core
            .borrow()
            .as_ref()
            .map(|core| core.validator.clone())
    }

    /// Replaces the settings with those of the snapshot `id` of the history: in a session behind
    /// the safety net, which asks to keep them like a risky change; nothing is saved until they
    /// are kept. A failure is shown in the banner above the page.
    pub fn try_restore(&self, id: &str) {
        if self.bar_waits() {
            return;
        }
        self.queue(Op::Session(SessionOp::TryRestore(id.to_owned())));
    }

    /// Replaces the settings with those of the exported file `text`, like
    /// [`Model::try_restore`].
    pub fn try_import(&self, text: String) {
        if self.bar_waits() {
            return;
        }
        self.queue(Op::Session(SessionOp::TryImport(text)));
    }

    /// Whether a new bar waits to be kept, which is told: other settings as a whole would bring a
    /// third bar, and a revert would mix them.
    fn bar_waits(&self) -> bool {
        let waits = self.bar().trial().is_some();
        if waits {
            self.emit_problem(tr(msg!("Keep or revert the change first")));
        }
        waits
    }

    /// Saves the settings and writes the generated files that are missing or out of date, as
    /// `doctor --fix` does. Files changed outside Sway Things are left alone. A failure is shown
    /// in the banner above the page.
    pub fn regenerate(&self) {
        self.queue(Op::Persist);
    }

    /// Writes the generated `file` although it was changed outside Sway Things, after the user
    /// agreed. A failure is shown in the banner above the page.
    pub fn overwrite(&self, file: ConfigFile) {
        self.queue(Op::Session(SessionOp::Overwrite(file)));
    }

    /// Whether the section `section` (a [`section_id`](sway_things_core::ui_state::section_id))
    /// of `page` is collapsed.
    pub fn is_collapsed(&self, page: Page, section: &str) -> bool {
        self.imp()
            .core
            .borrow()
            .as_ref()
            .is_some_and(|core| core.ui.is_collapsed(page, section))
    }

    /// Collapses or expands the section `section` of `page`, and saves that while
    /// `app.remember_collapsed_sections` is on. A failure to save is shown in the banner above
    /// the page.
    pub fn set_collapsed(&self, page: Page, section: &str, collapsed: bool) {
        {
            let mut core = self.imp().core.borrow_mut();
            let Some(core) = core.as_mut() else { return };
            if !core.ui.set_collapsed(page, section, collapsed) || !remembers_sections(&core.state)
            {
                return;
            }
        }
        self.save_ui();
    }

    /// The id of the format colors are written in, if the user picked one.
    pub fn color_format(&self) -> Option<String> {
        let core = self.imp().core.borrow();
        core.as_ref()?.ui.color_format().map(str::to_owned)
    }

    /// Remembers `format`, an id, as the format colors are written in.
    pub fn set_color_format(&self, format: &str) {
        if let Some(core) = self.imp().core.borrow_mut().as_mut() {
            core.ui.set_color_format(format);
        }
        self.save_ui();
    }

    /// Says that the state of the window couldn't be written.
    fn emit_ui_unsaved(&self, error: &std::io::Error) {
        self.emit_problem(&trf(
            msg!("The state of the window can’t be remembered: {error}"),
            &[("error", &error)],
        ));
    }

    /// Writes the collapsed sections off the main context, one write at a time: a change while
    /// one is written is written after it, with what is collapsed then.
    fn save_ui(&self) {
        let imp = self.imp();
        if imp.ui_saving.replace(true) {
            imp.ui_again.set(true);
            return;
        }
        glib::spawn_future_local(glib::clone!(
            #[strong(rename_to = model)]
            self,
            async move {
                loop {
                    model.imp().ui_again.set(false);
                    let ui = model.imp().core.borrow().as_ref().map(|core| {
                        let ui = core.ui.clone();
                        if remembers_sections(&core.state) {
                            ui
                        } else {
                            ui.without_collapsed()
                        }
                    });
                    let Some(ui) = ui else { break };
                    let saved = gtk::gio::spawn_blocking(move || ui.save())
                        .await
                        .unwrap_or_else(|_| Err(std::io::Error::other("the write stopped")));
                    if let Err(error) = saved {
                        model.emit_ui_unsaved(&error);
                    }
                    if !model.imp().ui_again.get() {
                        break;
                    }
                }
                model.imp().ui_saving.set(false);
            }
        ));
    }

    /// The file the value of `setting` for `device` (`None`: the whole session or input type) is
    /// stored in, or `None` if Sway Things stores no value of its own for it.
    pub fn stored_in(&self, setting: &Setting, device: Option<&str>) -> Option<Layer> {
        self.imp()
            .core
            .borrow()
            .as_ref()
            .and_then(|core| core.state.layer(setting.key(), device))
    }

    /// The lines of the user's config that set `setting` for `device`, as last read. `None` for
    /// a preference of Sway Things, or if the settings couldn't be loaded.
    pub fn report(&self, setting: &'static Setting, device: Option<&str>) -> Option<Report> {
        let core = self.imp().core.borrow();
        let core = core.as_ref()?;
        // kanshi sets up the displays: no line of ours competes with the user's.
        if self.kanshi_sets_up(setting) {
            return None;
        }
        Report::check(&core.status, setting, device, core.known())
    }

    /// Whether a reset of `setting` for `device` goes back to the value of the user's config
    /// (and sends it) rather than to sway's default, as [`Model::reset`] does it.
    pub fn resets_to_config(&self, setting: &'static Setting, device: Option<&str>) -> bool {
        let Some(report) = self.report(setting, device) else {
            return false;
        };
        let core = self.imp().core.borrow();
        core.as_ref().is_some_and(|core| {
            if setting.apply() == Apply::Risky {
                // The safety net sends the value in effect without ours: the user's, unless one
                // stored for all devices applies.
                report.user_value().is_some()
                    && (device.is_none() || core.state.get(setting.key(), None).is_none())
            } else {
                sway_things_core::apply::resets_to_users_line(&core.state, setting, device, &report)
            }
        })
    }

    /// Removes the stored value of `key` for `device`, so the user's config or sway's default
    /// decides it again, and sends that value: where a line of the user's config sets it, with
    /// the rest of its directive ([`Model::resets_to_config`]). A risky setting is tried with the
    /// safety net first.
    pub fn reset(&self, key: &'static str, device: Option<&str>) {
        self.queue(Op::Reset {
            key,
            device: device.map(str::to_owned),
        });
    }

    /// Tries several risky settings of one input `device` (or of the whole input type) as one
    /// change with the safety net, like the layouts with their variants: each key gets its new
    /// value, or with `None` its stored value is removed. A failure is reported for the first key.
    pub fn try_risky_all(&self, device: Option<&str>, changes: Vec<(&'static str, Option<Value>)>) {
        self.queue(Op::TryRiskyAll {
            device: device.map(str::to_owned),
            changes,
        });
    }

    /// Switches the active keyboard layout of the keyboard `device`, or of every keyboard, to
    /// the one at `index`. Nothing is stored: sway starts with the first layout again.
    pub fn switch_layout(&self, device: Option<&str>, index: u8) {
        self.queue(Op::SwitchLayout {
            device: device.map(str::to_owned),
            index,
        });
    }

    /// Moves the stored value of `key` for `device` to the settings file `layer`.
    pub fn move_to(&self, key: &'static str, device: Option<&str>, layer: Layer) {
        self.queue(Op::MoveTo {
            key,
            device: device.map(str::to_owned),
            layer,
        });
    }

    /// Lets the user's config decide the setting of `report`: removes its stored values and
    /// sends the user's value.
    pub fn let_config_win(&self, report: Report) {
        self.queue(Op::LetConfigWin(report));
    }

    /// What a reset of `page` does: the stored values it removes, and the settings it leaves
    /// alone because they can lock the user out.
    pub fn page_reset(&self, page: Page) -> PageReset {
        let core = self.imp().core.borrow();
        core.as_ref()
            .map(|core| PageReset::plan(&core.state, page))
            .unwrap_or_default()
    }

    /// Removes every stored value of `page`, except those of settings that can lock the user
    /// out ([`Model::page_reset`]).
    pub fn reset_page(&self, page: Page) {
        self.queue(Op::ResetPage(page));
    }

    /// Takes the last [`Model::reset_page`] of `page` back.
    pub fn undo_page_reset(&self, page: Page) {
        self.queue(Op::UndoPageReset(page));
    }

    /// Keeps the risky change that waits: stores it, to be saved like any other change.
    pub fn keep(&self) {
        self.decide(Op::Keep);
        self.follow_after_trial();
    }

    /// Reverts the risky change that waits: puts the value from before it back.
    pub fn revert(&self) {
        self.decide(Op::Revert);
        self.follow_after_trial();
    }

    /// After a risky change is kept or reverted: the stored values of the displays follow the
    /// combination again, which they don't while it waits (displays may have come or gone
    /// meanwhile). A follow queued before the change is done moves behind it.
    fn follow_after_trial(&self) {
        self.imp()
            .queue
            .borrow_mut()
            .drop_waiting(|op| *op == Op::Displays(DisplaysOp::FollowCombination));
        self.queue(Op::Displays(DisplaysOp::FollowCombination));
    }

    /// Every binding of the user's config and of Sway Things, as last read and stored; `keymap`
    /// compares keysym and keycode bindings. `None` if the settings couldn't be loaded.
    pub fn bindings(
        &self,
        keymap: Option<&dyn sway_things_core::sway_config::bindings::Keymap>,
    ) -> Option<sway_things_core::bindings::Listing> {
        self.listed(false, |core, state, path| {
            sway_things_core::bindings::Listing::new(&core.status, state, path, keymap)
        })
    }

    /// The bindings like [`bindings`](Self::bindings), with the changes in progress done: what a
    /// change starts from, together with [`binding_items`](Self::binding_items). A row that is
    /// shown is found in it with `index_of`.
    pub fn upcoming_bindings(
        &self,
        keymap: Option<&dyn sway_things_core::sway_config::bindings::Keymap>,
    ) -> Option<sway_things_core::bindings::Listing> {
        self.listed(true, |core, state, path| {
            sway_things_core::bindings::Listing::new(&core.status, state, path, keymap)
        })
    }

    /// What `list` makes of the bindings stored now or, if `upcoming`, once the changes in
    /// progress are done.
    fn listed<T>(&self, upcoming: bool, list: impl FnOnce(&Core, &State, &Path) -> T) -> Option<T> {
        let core = self.imp().core.borrow();
        let core = core.as_ref()?;
        let path = core.locations.path(ConfigFile::Bindings);
        if !upcoming {
            return Some(list(core, &core.state, &path));
        }
        let mut state = core.state.clone();
        self.foresee(&mut state);
        Some(list(core, &state, &path))
    }

    /// Every touchpad gesture of the user's config and of Sway Things, as last read and stored.
    /// `None` if the settings couldn't be loaded.
    pub fn gestures(&self) -> Option<sway_things_core::bindings::gestures::GestureListing> {
        self.listed(false, |core, state, path| {
            sway_things_core::bindings::gestures::GestureListing::new(&core.status, state, path)
        })
    }

    /// The gestures with the changes in progress done, like
    /// [`upcoming_bindings`](Self::upcoming_bindings).
    pub fn upcoming_gestures(
        &self,
    ) -> Option<sway_things_core::bindings::gestures::GestureListing> {
        self.listed(true, |core, state, path| {
            sway_things_core::bindings::gestures::GestureListing::new(&core.status, state, path)
        })
    }

    /// The items of `shortcuts.bindings` as stored, those the rows of
    /// [`bindings`](Self::bindings) number.
    pub fn stored_binding_items(&self) -> Vec<String> {
        self.with_state(sway_things_core::bindings::ours::items)
            .unwrap_or_default()
    }

    /// The items of `shortcuts.bindings` stored now, or that a change in progress stores: those
    /// the rows of [`upcoming_bindings`](Self::upcoming_bindings) number.
    pub fn binding_items(&self) -> Vec<String> {
        self.list(sway_things_core::bindings::ours::BINDINGS)
    }

    /// The items of the list setting `key` stored now (for the whole session), or that a change
    /// in progress stores: what a page that edits the list item by item starts from.
    pub fn list(&self, key: &'static str) -> Vec<String> {
        self.list_of(key, None)
    }

    /// The items of the list setting `key` of `device` that a change in progress stores, if one
    /// does.
    pub fn queued_list(&self, key: &'static str, device: Option<&str>) -> Option<Vec<String>> {
        let queue = self.imp().queue.borrow();
        if !queue.changes_many() {
            return queue.list(key, device);
        }
        let core = self.imp().core.borrow();
        let stored = &core.as_ref()?.state;
        let mut state = stored.clone();
        self.foresee(&mut state);
        let then = state.get(key, device);
        (then != stored.get(key, device)).then(|| match then {
            Some(Value::List(items)) => items.clone(),
            _ => Vec::new(),
        })
    }

    /// Puts into `state` what it stores once everything to do is done.
    fn foresee(&self, state: &mut State) {
        let before = self.imp().before_reset.borrow();
        self.imp().queue.borrow().foresee(state, &before);
    }

    /// The items of the list setting `key` of `device`, like [`list`](Self::list).
    pub fn list_of(&self, key: &'static str, device: Option<&str>) -> Vec<String> {
        let queued = self.queued_list(key, device);
        if let Some(items) = queued {
            return items;
        }
        self.imp()
            .core
            .borrow()
            .as_ref()
            .and_then(|core| match core.state.get(key, device) {
                Some(Value::List(items)) => Some(items.clone()),
                _ => None,
            })
            .unwrap_or_default()
    }

    /// Whether and where the user's config includes the generated files, as last read. `None`
    /// if the settings couldn't be loaded.
    pub fn status(&self) -> Option<IncludeStatus> {
        self.imp()
            .core
            .borrow()
            .as_ref()
            .map(|core| core.status.clone())
    }

    /// Replaces the include status, after the user's config changed, and tells the rows.
    pub fn set_status(&self, status: IncludeStatus) {
        if let Some(core) = self.imp().core.borrow_mut().as_mut() {
            core.status = status;
        }
        // The user's sway config may start kanshi now, or no longer.
        self.look_at_kanshi();
        // Without the include line nothing was loaded or saved.
        self.catch_up();
        self.plan_save();
        self.emit_changed();
    }

    /// The compositor the settings are checked against: the running one, else the installed
    /// one. `None` if the settings couldn't be loaded.
    pub fn compositor(&self) -> Option<Compositor> {
        self.imp()
            .core
            .borrow()
            .as_ref()
            .map(|core| core.compositor)
    }

    /// The socket of the sway session, for a connection of its own; `None` without a session.
    pub fn socket(&self) -> Option<std::path::PathBuf> {
        self.imp()
            .core
            .borrow()
            .as_ref()
            .and_then(|core| core.socket.clone())
    }

    /// Where programs are looked for, a list like `$PATH`: `$PATH` unless
    /// [set](Model::set_search_path).
    pub fn search_path(&self) -> Option<std::ffi::OsString> {
        self.imp()
            .search_path
            .borrow()
            .clone()
            .or_else(|| std::env::var_os("PATH"))
    }

    /// Looks for programs in `path` instead of `$PATH`, for tests, and reads everything again.
    pub fn set_search_path(&self, path: Option<std::ffi::OsString>) {
        self.imp().search_path.replace(path);
        self.imp().looks_for_helpers.set(true);
        self.look_for_helpers();
        self.emit_changed();
    }

    /// The files for the notification daemons, if they are written.
    pub fn daemon_files(&self) -> Option<sway_things_core::notifications::files::Files> {
        self.imp()
            .core
            .borrow()
            .as_ref()
            .and_then(|core| core.daemon_files.clone())
    }

    /// The session bus the notification daemon is reached on, if any.
    pub fn daemon_bus(&self) -> Option<sway_things_core::notifications::Notifications> {
        self.imp()
            .core
            .borrow()
            .as_ref()
            .and_then(|core| core.daemon_bus.clone())
    }

    /// Where the generated files go.
    pub fn locations(&self) -> Option<Locations> {
        self.imp()
            .core
            .borrow()
            .as_ref()
            .map(|core| core.locations.clone())
    }

    /// Shows `entry` of the collection of `output` (`None`: every output) now: a picture, or the
    /// first picture of a folder by name; the collection goes on from there. A failure is
    /// reported for the collection's setting (`failed`).
    pub fn show_picture(&self, output: Option<&str>, entry: &std::path::Path) {
        self.queue(Op::Session(SessionOp::ShowPicture(
            output.map(str::to_owned),
            entry.to_path_buf(),
        )));
    }

    /// Shows the next picture of the collection of `output` (`None`: every output) now. A
    /// failure is reported for the collection's setting (`failed`).
    pub fn next_picture(&self, output: Option<&str>) {
        self.queue(Op::Session(SessionOp::NextPicture(
            output.map(str::to_owned),
        )));
    }

    /// Goes back to the picture before the current one of the collection of `output` (`None`: every
    /// output). A failure is reported for the collection's setting (`failed`).
    pub fn previous_picture(&self, output: Option<&str>) {
        self.queue(Op::Session(SessionOp::PreviousPicture(
            output.map(str::to_owned),
        )));
    }

    /// Gives the wallpaper collection `old` the name `new`, also where an output shows it. A failure
    /// is reported for its pictures (`failed`).
    pub fn rename_collection(&self, old: &str, new: &str) {
        self.queue(Op::Session(SessionOp::RenameCollection(
            old.to_owned(),
            new.to_owned(),
        )));
    }

    /// Whether a change is queued or in progress.
    pub fn is_busy(&self) -> bool {
        self.imp().busy.get()
    }

    /// Whether nothing is left to do: nothing runs or waits, no change is on trial, and everything
    /// that can be saved is. The window closes only then.
    pub fn is_settled(&self) -> bool {
        !self.is_busy()
            && self.pending_change().is_none()
            && self.bar().trial().is_none()
            && self.imp().follow_planned.borrow().is_none()
            && self.save_wanted().is_none()
    }

    /// Reverts what is on trial, and does at once what waits for the settings to stand still.
    /// What that leads to can leave something to do again: call it until [`Model::is_settled`].
    pub fn settle(&self) {
        if self.pending_change().is_some() {
            self.revert();
        }
        if self.bar().trial().is_some() {
            self.bar().revert();
        }
        self.follow_now();
        // At once, but one that failed only when it is due again.
        let failed = self.imp().save_problem.borrow().is_some();
        if let Some(due) = self.save_wanted()
            && (!failed || due <= std::time::Instant::now())
        {
            self.queue(Op::Persist);
        }
    }

    /// Whether a change of `key` for `device` is on its way, so [`Model::view`] may show the value
    /// before it.
    pub fn is_changing(&self, key: &str, device: Option<&str>) -> bool {
        self.imp().queue.borrow().changes(key, device)
    }

    /// Whether a new value of `key` for `device` waits or is being stored.
    pub fn is_pending(&self, key: &str, device: Option<&str>) -> bool {
        self.imp().queue.borrow().sets(key, device)
    }

    /// Changes `key` to `value`, for the whole session or input type, or for one input `device`.
    /// A change of the same setting that is still queued is replaced.
    pub fn set(&self, key: &'static str, device: Option<&str>, value: Value) {
        let op = Op::Set {
            key,
            device: device.map(str::to_owned),
            value,
        };
        self.imp().queue.borrow_mut().change(op);
        self.run_queue();
    }

    fn emit_failed(&self, key: &str, device: Option<&str>, message: &str) {
        self.imp().queue.borrow_mut().failed(key, device);
        self.emit_by_name::<()>("failed", &[&key, &device.unwrap_or_default(), &message]);
    }

    /// Reports the generated files that weren't written.
    fn emit_persisted(&self, persisted: &Persisted) {
        for (file, outcome) in persisted.problems() {
            if let Some(problem) = outcome.problem(file) {
                self.emit_problem(&problem.translated());
            }
        }
        // A file of another program that isn't Sway Things' own stays so: told once.
        let known = self.imp().other_problems.replace(persisted.others.clone());
        for problem in &persisted.others {
            if !known.contains(problem) {
                self.emit_problem(&problem.text().translated());
            }
        }
    }

    /// Tells the window about a problem that isn't one setting's, such as an editor that
    /// can't start.
    pub fn emit_problem(&self, message: &str) {
        self.emit_by_name::<()>("problem", &[&message]);
    }

    /// Calls `callback` with the key, the device and the message when a change failed.
    pub fn connect_failed<F: Fn(&Self, &str, Option<&str>, &str) + 'static>(
        &self,
        callback: F,
    ) -> glib::SignalHandlerId {
        self.connect_closure(
            "failed",
            false,
            closure_local!(
                move |model: &Self, key: String, device: String, message: String| {
                    let device = (!device.is_empty()).then_some(device.as_str());
                    callback(model, &key, device, &message);
                }
            ),
        )
    }

    /// Tells the pages what a follow-up of a change did.
    fn emit_followed(&self, done: Done) {
        self.emit_by_name::<()>("followed", &[&glib::BoxedAnyObject::new(done)]);
    }

    /// Calls `callback` with what a follow-up of a change did ([`Applier::after_change`]): the
    /// night light's tool, the timers of the wallpaper collections.
    pub fn connect_followed<F: Fn(&Self, &Done) + 'static>(
        &self,
        callback: F,
    ) -> glib::SignalHandlerId {
        self.connect_closure(
            "followed",
            false,
            closure_local!(move |model: &Self, done: glib::BoxedAnyObject| {
                callback(model, &done.borrow::<Done>());
            }),
        )
    }

    /// Calls `callback` with the message when something went wrong that isn't one setting's.
    pub fn connect_problem<F: Fn(&Self, &str) + 'static>(
        &self,
        callback: F,
    ) -> glib::SignalHandlerId {
        self.connect_closure(
            "problem",
            false,
            closure_local!(move |model: &Self, message: String| callback(model, &message)),
        )
    }
}

/// Whether `key` is a setting that only changes through the safety net.
fn is_risky(applier: &Applier, key: &str) -> bool {
    applier
        .state()
        .registry()
        .get(key)
        .is_some_and(|setting| setting.apply() == Apply::Risky)
}

/// Why settings can't be changed, in the user's language.
fn explained(read_only: &ReadOnly) -> String {
    read_only.explanation().translated()
}
