// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The Sound page: the output and input devices with their volume, the apps that play or record,
//! and the profiles of the sound cards, live from the sound server (pipewire-pulse or
//! PulseAudio).
//!
//! Nothing here is stored by Sway Things: the server remembers the defaults, volumes and profiles
//! itself. Device and app names come from drivers and apps; they are only ever shown as plain
//! label text.

mod rows;
mod volume;

use std::cell::RefCell;
use std::future::Future;
use std::rc::Rc;
use std::time::Duration;

use futures_lite::StreamExt;
use gtk::glib;
use gtk::prelude::*;
use gtk::subclass::prelude::*;
use sway_things_core::delegate::{self, Tool};
use sway_things_core::i18n::Msg;
use sway_things_core::sound::{Device, Error, Meter, Snapshot, Sound, Volume};

use self::volume::{Kind, VolumeControl};
use super::placeholder;
use crate::i18n::{msg, tr, trf};
use crate::widgets::list::{heading, hint, list_row, passive, section};
use crate::widgets::live::{follow_changes, follow_screen, on_screen};
use crate::widgets::problem::Problem;
use crate::widgets::rows::plain_row;

/// How long to collect a burst of changes before reading the snapshot again.
const THROTTLE: Duration = Duration::from_millis(100);
/// How often the page looks for a sound server while none runs.
const RETRY: Duration = Duration::from_secs(3);
/// The volume tools "Advanced…" starts, the first installed one.
const ADVANCED: [Tool; 2] = [delegate::PWVUCONTROL, delegate::PAVUCONTROL];

/// How much wider than its minimum the level of the input gets when there is room, in pixels.
const METER_GROWTH: i32 = 120;

/// Where the page finds the sound server.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum Server {
    /// The session's (`PULSE_SERVER`, else the user's runtime directory).
    #[default]
    Session,
    /// The server at this address, for tests.
    Address(String),
    /// None: the page shows that no server runs.
    Off,
}

/// The level meter while it runs: what it measures, the meter, and the task showing its levels.
type Metering = (Measured, Meter, glib::JoinHandle<()>);

/// What a meter measures.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Measured {
    input: String,
    /// The connection to the server.
    generation: u64,
    /// Whether it wakes a headset.
    wakes: bool,
}

/// A row of an app that plays or records.
struct StreamRow {
    row: gtk::ListBoxRow,
    icon: gtk::Image,
    /// What the icon is on.
    tile: gtk::Box,
    name: gtk::Label,
    detail: gtk::Label,
    volume: VolumeControl,
    problem: Problem,
}

/// A row of a sound card with its profiles.
struct CardRow {
    row: gtk::ListBoxRow,
    name: gtk::Label,
    choice: gtk::DropDown,
    /// The profile names in the order of the drop-down.
    profiles: RefCell<Vec<String>>,
    problem: Problem,
}

/// The device choice, connector choice and volume of the outputs or the inputs.
#[derive(Default)]
struct Side {
    list: gtk::ListBox,
    hint: gtk::Label,
    choice: gtk::DropDown,
    /// The device names in the order of the drop-down.
    names: RefCell<Vec<String>>,
    port_row: gtk::ListBoxRow,
    ports: gtk::DropDown,
    /// The port names in the order of the drop-down.
    port_names: RefCell<Vec<String>>,
    volume_row: gtk::ListBoxRow,
    volume: std::cell::OnceCell<VolumeControl>,
    /// What went wrong with the device, the connector and the volume, each below its row.
    device_problem: Problem,
    port_problem: Problem,
    volume_problem: Problem,
}

impl Side {
    fn problems(&self) -> [&Problem; 3] {
        [
            &self.device_problem,
            &self.port_problem,
            &self.volume_problem,
        ]
    }
}

mod imp {
    use std::cell::{Cell, OnceCell, RefCell};
    use std::collections::HashMap;
    use std::rc::Rc;

    use gtk::glib;
    use gtk::prelude::*;
    use gtk::subclass::prelude::*;
    use sway_things_core::sound::{Snapshot, Sound};
    use sway_things_ui::Row;

    use super::{CardRow, Side, StreamRow};
    use crate::widgets::live::Reader;
    use crate::widgets::problem::Problem;

    #[derive(Default)]
    pub struct SoundPage {
        /// The volumes before they went to 0, which keep the balance of their channels.
        pub(super) balances: RefCell<HashMap<(&'static str, u32), super::Volume>>,
        /// The only child: holds the placeholder and the controls.
        pub content: gtk::Box,
        /// Shown instead of the controls while no sound server runs.
        pub missing: gtk::Box,
        pub controls: gtk::Box,
        pub(super) output: Side,
        pub(super) input: Side,
        pub meter_row: gtk::ListBoxRow,
        pub meter: OnceCell<sway_things_ui::Meter>,
        pub(super) metering: RefCell<Option<super::Metering>>,
        pub meter_line: Row,
        /// Starts and stops the test of a microphone that is asleep, and which one is tested.
        pub test: gtk::Button,
        pub tested: RefCell<Option<String>>,
        /// The headset whose test is over but which isn't asleep again yet.
        pub settling: RefCell<Option<String>>,
        /// Reads the sound server, one read at a time.
        pub(super) reader: Rc<Reader>,
        pub apps: gtk::ListBox,
        pub apps_hint: gtk::Label,
        pub(super) streams: RefCell<HashMap<(bool, u32), StreamRow>>,
        pub cards_box: gtk::Box,
        pub cards: gtk::ListBox,
        pub(super) card_rows: RefCell<HashMap<u32, CardRow>>,
        /// Why the program of the "Advanced…" button didn't start, at the top.
        pub(super) tool_problem: Problem,
        pub sound: RefCell<Option<Sound>>,
        pub snapshot: RefCell<Option<Snapshot>>,
        /// Whether volume sliders go above 100 %.
        pub above_100: Cell<bool>,
        /// Set while the drop-downs are filled, so that isn't taken for a choice.
        pub updating: Cell<bool>,
        pub advanced: RefCell<Option<gtk::Button>>,
        pub tasks: RefCell<Vec<glib::JoinHandle<()>>>,
        pub built: OnceCell<()>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for SoundPage {
        const NAME: &'static str = "StSoundPage";
        type Type = super::SoundPage;
        type ParentType = gtk::Widget;

        fn class_init(klass: &mut Self::Class) {
            klass.set_css_name("st-sound");
            klass.set_layout_manager_type::<gtk::BinLayout>();
        }
    }

    impl ObjectImpl for SoundPage {
        fn constructed(&self) {
            self.parent_constructed();
            self.content.set_parent(&*self.obj());
            self.obj().build();
        }

        fn dispose(&self) {
            for task in self.tasks.take() {
                task.abort();
            }
            if let Some((_, _, task)) = self.metering.take() {
                task.abort();
            }
            self.content.unparent();
        }
    }

    impl WidgetImpl for SoundPage {}
}

glib::wrapper! {
    /// The sound devices, their volume and the apps, live from the sound server.
    pub struct SoundPage(ObjectSubclass<imp::SoundPage>)
        @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl SoundPage {
    /// The page on `server`, which connects right away and follows the server.
    pub fn new(server: &Server) -> Self {
        let page: Self = glib::Object::new();
        page.follow(server);
        page
    }

    /// Lets the volume sliders go up to 150 % (`true`) or 100 %.
    pub fn set_above_100(&self, above: bool) {
        if self.imp().above_100.replace(above) != above {
            self.render();
        }
    }

    /// The "Advanced…" button for the page header: it starts pwvucontrol or pavucontrol. `None`
    /// if neither is installed.
    pub fn advanced_button(&self) -> Option<gtk::Button> {
        let imp = self.imp();
        let tool = ADVANCED.into_iter().find(|tool| tool.find().is_some())?;
        if imp.advanced.borrow().is_none() {
            let button = gtk::Button::with_label(tr(msg!("Advanced…")));
            button.set_tooltip_text(Some(tr(msg!(
                "Open a volume control for balance, latency and more"
            ))));
            let weak = self.downgrade();
            button.connect_clicked(move |_| {
                if let Some(page) = weak.upgrade() {
                    page.open_advanced(tool);
                }
            });
            imp.advanced.replace(Some(button));
        }
        imp.advanced.borrow().clone()
    }

    /// The output drop-down, for tests.
    pub fn output_choice(&self) -> &gtk::DropDown {
        &self.imp().output.choice
    }

    /// The input drop-down, for tests.
    pub fn input_choice(&self) -> &gtk::DropDown {
        &self.imp().input.choice
    }

    /// The server's name of the output the page shows, for tests.
    pub fn output_name(&self) -> Option<String> {
        self.device(true).map(|(_, device)| device.name)
    }

    /// The server's default input as the page last read it, also one it doesn't list (a monitor
    /// of an output); for tests.
    pub fn input_default(&self) -> Option<String> {
        let snapshot = self.imp().snapshot.borrow();
        snapshot.as_ref()?.server.default_input.clone()
    }

    /// The output's volume slider and mute button, for tests.
    pub fn output_volume(&self) -> Option<(sway_things_ui::Slider, sway_things_ui::Toggle)> {
        let volume = self.imp().output.volume.get()?;
        Some((volume.slider().clone(), volume.mute_button().clone()))
    }

    /// The level meter of the input, for tests.
    pub fn meter(&self) -> &sway_things_ui::Meter {
        self.imp().meter.get_or_init(sway_things_ui::Meter::bare)
    }

    /// The button that tests the microphone of a headset, for tests.
    pub fn test_button(&self) -> &gtk::Button {
        &self.imp().test
    }

    /// The name and detail of each app row, in order; for tests.
    pub fn app_rows(&self) -> Vec<(String, String)> {
        let imp = self.imp();
        let streams = imp.streams.borrow();
        let mut rows = Vec::new();
        let mut child = imp.apps.first_child();
        while let Some(widget) = child {
            if let Some(row) = streams
                .values()
                .find(|row| row.row.upcast_ref::<gtk::Widget>() == &widget)
            {
                rows.push((row.name.text().to_string(), row.detail.text().to_string()));
            }
            child = widget.next_sibling();
        }
        rows
    }

    /// The volume slider of the app row named `name`, for tests.
    pub fn app_volume(&self, name: &str) -> Option<sway_things_ui::Slider> {
        self.imp()
            .streams
            .borrow()
            .values()
            .find(|row| row.name.text() == name)
            .map(|row| row.volume.slider().clone())
    }

    /// Whether the page shows that it has no sound server (or can't read it) instead of the
    /// controls; for tests.
    pub fn missing_shown(&self) -> bool {
        self.imp().missing.is_visible()
    }

    /// What the page says went wrong, the first of the rows that say so; empty without one. For
    /// tests.
    pub fn error_text(&self) -> String {
        let imp = self.imp();
        let (streams, cards) = (imp.streams.borrow(), imp.card_rows.borrow());
        std::iter::once(&imp.tool_problem)
            .chain(imp.output.problems())
            .chain(imp.input.problems())
            .chain(streams.values().map(|row| &row.problem))
            .chain(cards.values().map(|row| &row.problem))
            .map(Problem::text)
            .find(|text| !text.is_empty())
            .unwrap_or_default()
    }

    /// Lays out the widgets.
    fn build(&self) {
        let imp = self.imp();
        let page = self.downgrade();
        follow_screen(self, move || {
            if let Some(page) = page.upgrade() {
                page.update_meter();
            }
        });
        imp.built.get_or_init(|| ());
        imp.content.set_orientation(gtk::Orientation::Vertical);
        imp.content.append(&imp.missing);
        imp.content.append(&imp.controls);
        imp.missing.set_visible(false);
        imp.controls.set_visible(false);
        imp.controls.set_orientation(gtk::Orientation::Vertical);
        let top = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        imp.controls.append(&imp.tool_problem.below(&top, self));

        self.build_side(true);
        self.build_side(false);
        let meter = self.meter();
        meter.set_hexpand(true);
        meter.set_size_request(120, -1);
        meter.set_valign(gtk::Align::Center);
        meter.update_property(&[gtk::accessible::Property::Label(tr(msg!("Input level")))]);
        imp.test.set_valign(gtk::Align::Center);
        imp.test.connect_clicked(glib::clone!(
            #[weak(rename_to = page)]
            self,
            move |_| page.toggle_test()
        ));
        imp.meter_line.title().set_text(tr(msg!("Input level")));
        imp.meter_line.controls().append(meter);
        imp.meter_line.controls().append(&imp.test);
        imp.meter_line.set_growth(METER_GROWTH);
        imp.meter_row.set_child(Some(&imp.meter_line));
        passive(&imp.meter_row);
        imp.input.list.append(&imp.meter_row);

        imp.controls.append(&heading(tr(msg!("Apps")), false));
        section(&imp.apps, tr(msg!("Apps")));
        imp.controls.append(&imp.apps);
        hint(&imp.apps_hint);
        imp.controls.append(&imp.apps_hint);

        imp.cards_box.set_orientation(gtk::Orientation::Vertical);
        imp.cards_box
            .append(&heading(tr(msg!("Sound Cards")), false));
        section(&imp.cards, tr(msg!("Sound Cards")));
        imp.cards_box.append(&imp.cards);
        imp.cards_box.set_visible(false);
        imp.controls.append(&imp.cards_box);
    }

    /// The section of the outputs (`output`) or the inputs.
    fn build_side(&self, output: bool) {
        let imp = self.imp();
        let side = if output { &imp.output } else { &imp.input };
        let (title, device, device_hint, connector, volume_name, kind) = if output {
            (
                tr(msg!("Output")),
                tr(msg!("Output device")),
                tr(msg!("Where sound plays")),
                tr(msg!("Output connector")),
                tr(msg!("Output volume")),
                Kind::Playing,
            )
        } else {
            (
                tr(msg!("Input")),
                tr(msg!("Input device")),
                tr(msg!("What apps record from, like a microphone")),
                tr(msg!("Input connector")),
                tr(msg!("Input volume")),
                Kind::Recording,
            )
        };
        imp.controls.append(&heading(title, output));
        section(&side.list, title);
        imp.controls.append(&side.list);
        hint(&side.hint);
        imp.controls.append(&side.hint);

        side.choice.set_valign(gtk::Align::Center);
        shorten_names(&side.choice);
        side.choice
            .update_property(&[gtk::accessible::Property::Label(device)]);
        let weak = self.downgrade();
        side.choice.connect_selected_notify(move |_| {
            if let Some(page) = weak.upgrade() {
                page.device_chosen(output);
            }
        });
        let line = plain_row(device, Some(device_hint), &side.choice);
        side.list
            .append(&list_row(&side.device_problem.below(&line, &side.choice)));

        side.ports.set_valign(gtk::Align::Center);
        shorten_names(&side.ports);
        side.ports
            .update_property(&[gtk::accessible::Property::Label(connector)]);
        let weak = self.downgrade();
        side.ports.connect_selected_notify(move |_| {
            if let Some(page) = weak.upgrade() {
                page.port_chosen(output);
            }
        });
        let line = plain_row(
            tr(msg!("Connector")),
            Some(tr(msg!("Like speakers or headphones"))),
            &side.ports,
        );
        side.port_row
            .set_child(Some(&side.port_problem.below(&line, &side.ports)));
        passive(&side.port_row);
        side.port_row.set_visible(false);
        side.list.append(&side.port_row);

        let control = VolumeControl::new(volume_name, kind);
        let mute_name = if output {
            tr(msg!("Mute output"))
        } else {
            tr(msg!("Mute input"))
        };
        control.set_names(volume_name, mute_name);
        self.connect_device_volume(&control, output, &side.volume_problem);
        let line = gtk::Box::new(gtk::Orientation::Horizontal, 12);
        let label = gtk::Label::new(Some(tr(msg!("Volume"))));
        label.set_xalign(0.0);
        line.append(&label);
        line.append(control.widget());
        side.volume_row
            .set_child(Some(&side.volume_problem.below(&line, control.slider())));
        passive(&side.volume_row);
        side.list.append(&side.volume_row);
        crate::cell::init(&side.volume, control);
    }

    /// Sends the volume and mute of the output (`output`) or input shown, from `control`.
    fn connect_device_volume(&self, control: &VolumeControl, output: bool, problem: &Problem) {
        let (weak, about) = (self.downgrade(), problem.clone());
        let level = std::rc::Rc::new(move |level: f64| {
            let (weak, about) = (weak.clone(), about.clone());
            let sent: std::pin::Pin<Box<dyn Future<Output = ()>>> = Box::pin(async move {
                let Some((sound, device)) = weak.upgrade().and_then(|page| page.device(output))
                else {
                    return;
                };
                let Some(page) = weak.upgrade() else { return };
                let kind = if output { "output" } else { "input" };
                let volume = page.leveled((kind, device.index), &device.volume, level);
                drop(page);
                let result = if output {
                    sound.set_output_volume(device.index, &volume).await
                } else {
                    sound.set_input_volume(device.index, &volume).await
                };
                report(
                    &weak,
                    &about,
                    result,
                    msg!("The volume wasn’t changed: {error}"),
                );
            });
            sent
        });
        let (weak, about) = (self.downgrade(), problem.clone());
        let muted = std::rc::Rc::new(move |muted: bool| {
            let (weak, about) = (weak.clone(), about.clone());
            let sent: std::pin::Pin<Box<dyn Future<Output = ()>>> = Box::pin(async move {
                let Some((sound, device)) = weak.upgrade().and_then(|page| page.device(output))
                else {
                    return;
                };
                let result = if output {
                    sound.set_output_muted(device.index, muted).await
                } else {
                    sound.set_input_muted(device.index, muted).await
                };
                report(
                    &weak,
                    &about,
                    result,
                    msg!("The mute wasn’t changed: {error}"),
                );
            });
            sent
        });
        control.on_change(level, muted);
    }

    /// The connection and the default output (`output`) or input, as last read.
    /// `volume` of `which` set to `level`. At 0 all channels are the same, so one that comes back
    /// from there gets the balance it had.
    pub(super) fn leveled(
        &self,
        which: (&'static str, u32),
        volume: &Volume,
        level: f64,
    ) -> Volume {
        let mut balances = self.imp().balances.borrow_mut();
        if volume.level() > 0.0 {
            balances.insert(which, volume.clone());
            return volume.with_level(level);
        }
        let before = balances
            .get(&which)
            .filter(|before| before.channels.len() == volume.channels.len());
        before.unwrap_or(volume).with_level(level)
    }

    fn device(&self, output: bool) -> Option<(Sound, Device)> {
        let imp = self.imp();
        let sound = imp.sound.borrow().clone()?;
        let snapshot = imp.snapshot.borrow();
        let snapshot = snapshot.as_ref()?;
        let device = if output {
            snapshot.default_output()
        } else {
            snapshot.default_input()
        };
        Some((sound, device?.clone()))
    }

    /// Connects to the server, shows what it reports and follows its changes until the page
    /// goes. While no server runs, it looks again every few seconds.
    fn follow(&self, server: &Server) {
        let sound = match server {
            Server::Session => Sound::connect(),
            Server::Address(address) => Sound::connect_to(Some(address)),
            Server::Off => Err(Error::Unavailable),
        };
        let sound = match sound {
            Ok(sound) => sound,
            Err(error) => {
                self.show(Err(error));
                return;
            }
        };
        self.imp().sound.replace(Some(sound.clone()));
        let weak = self.downgrade();
        let follow = sound.clone();
        let task = glib::spawn_future_local(async move {
            let changes = follow.changes();
            if !refresh(&weak, &follow).await {
                return;
            }
            follow_changes(changes, THROTTLE, || refresh(&weak, &follow)).await;
        });
        self.imp().tasks.borrow_mut().push(task);
        let weak = self.downgrade();
        let task = glib::spawn_future_local(async move {
            loop {
                glib::timeout_future(RETRY).await;
                let Some(page) = weak.upgrade() else {
                    return;
                };
                let missing = page.imp().snapshot.borrow().is_none();
                drop(page);
                if missing && !refresh(&weak, &sound).await {
                    return;
                }
            }
        });
        self.imp().tasks.borrow_mut().push(task);
    }

    /// Shows `snapshot`, or that no server runs.
    fn show(&self, snapshot: Result<Snapshot, Error>) {
        let imp = self.imp();
        match snapshot {
            Ok(snapshot) => {
                imp.snapshot.replace(Some(snapshot));
                imp.missing.set_visible(false);
                imp.controls.set_visible(true);
                self.render();
            }
            Err(error) => {
                imp.snapshot.replace(None);
                self.show_missing(&error);
            }
        }
        self.update_meter();
    }

    /// Shows a placeholder for `error` instead of the controls.
    fn show_missing(&self, error: &Error) {
        let imp = self.imp();
        let placeholder = match error {
            Error::Unavailable => {
                let placeholder = placeholder::new(
                    "audio-volume-muted-symbolic",
                    tr(msg!("No sound server")),
                    tr(msg!(
                        "No PulseAudio-compatible sound server is running. This command starts \
                         PipeWire’s now and at every login. This page updates automatically."
                    )),
                );
                placeholder::add_command(
                    &placeholder,
                    "systemctl --user enable --now pipewire-pulse.socket",
                );
                placeholder
            }
            Error::Failed(_) => {
                placeholder::failed(tr(msg!("Sound can’t be read")), error.text().translated())
            }
        };
        placeholder::replace_in(&placeholder, &imp.missing);
        imp.controls.set_visible(false);
        imp.missing.set_visible(true);
    }

    /// Switches the default output (`output`) or input to the one chosen.
    fn device_chosen(&self, output: bool) {
        let imp = self.imp();
        if imp.updating.get() {
            return;
        }
        let side = if output { &imp.output } else { &imp.input };
        // The entry for a default not listed stands for no device.
        let Some(name) = chosen(&side.choice, &side.names.borrow()).filter(|name| !name.is_empty())
        else {
            return;
        };
        let Some(sound) = imp.sound.borrow().clone() else {
            return;
        };
        self.run(
            async move {
                if output {
                    sound.set_default_output(&name).await
                } else {
                    sound.set_default_input(&name).await
                }
            },
            &side.device_problem,
            msg!("The device wasn’t switched: {error}"),
        );
    }

    /// Switches the default output's (`output`) or input's connector to the one chosen.
    fn port_chosen(&self, output: bool) {
        let imp = self.imp();
        if imp.updating.get() {
            return;
        }
        let side = if output { &imp.output } else { &imp.input };
        let Some(port) = chosen(&side.ports, &side.port_names.borrow()) else {
            return;
        };
        let Some((sound, device)) = self.device(output) else {
            return;
        };
        self.run(
            async move {
                if output {
                    sound.set_output_port(device.index, &port).await
                } else {
                    sound.set_input_port(device.index, &port).await
                }
            },
            &side.port_problem,
            msg!("The connector wasn’t switched: {error}"),
        );
    }

    /// Switches the card with the server's `index` to the profile at `position`.
    fn profile_chosen(&self, index: u32, position: u32) {
        let imp = self.imp();
        if imp.updating.get() {
            return;
        }
        let picked = imp.card_rows.borrow().get(&index).and_then(|row| {
            let profile = row
                .profiles
                .borrow()
                .get(usize::try_from(position).ok()?)
                .cloned()?;
            Some((profile, row.problem.clone()))
        });
        let (Some((profile, problem)), Some(sound)) = (picked, imp.sound.borrow().clone()) else {
            return;
        };
        self.run(
            async move { sound.set_card_profile(index, &profile).await },
            &problem,
            msg!("The profile wasn’t switched: {error}"),
        );
    }

    /// Starts `tool`.
    fn open_advanced(&self, tool: Tool) {
        let problem = &self.imp().tool_problem;
        match tool.launch() {
            Ok(child) => {
                problem.clear();
                // Waiting reaps it once it ends, so it doesn't stay behind as a zombie.
                glib::spawn_future_local(sway_things_core::child::reap(child));
            }
            Err(error) => problem.say(
                &trf(
                    msg!("{tool} can’t be started: {error}"),
                    &[("tool", &tool.program), ("error", &error)],
                )
                .into(),
            ),
        }
    }

    /// Runs `action`, showing its error with `failure` at `problem`, the place below its row.
    fn run(
        &self,
        action: impl Future<Output = Result<(), Error>> + 'static,
        problem: &Problem,
        failure: Msg,
    ) {
        let (weak, problem) = (self.downgrade(), problem.clone());
        glib::spawn_future_local(async move {
            let result = action.await;
            report(&weak, &problem, result, failure);
        });
    }

    /// Starts the test of a headset's microphone, or ends it.
    fn toggle_test(&self) {
        let imp = self.imp();
        let tested = imp.tested.take();
        if tested.is_none() {
            let input = self.device(false).map(|(_, device)| device.name);
            imp.tested.replace(input);
        }
        imp.settling.replace(tested);
        self.update_meter();
    }

    /// Whether the microphone `input` sleeps, or is about to again after its test.
    fn sleeps(&self, input: &Device) -> bool {
        let imp = self.imp();
        let snapshot = imp.snapshot.borrow();
        let asleep = snapshot
            .as_ref()
            .is_some_and(|snapshot| snapshot.is_asleep(input));
        if asleep || imp.settling.borrow().as_ref() != Some(&input.name) {
            imp.settling.take();
            return asleep;
        }
        true
    }

    /// Starts, moves or stops the level meter: it records the default input's level while the
    /// page is on screen (mapped, in a window that isn't suspended on a hidden workspace), and
    /// starts again on a new connection to the server. The microphone of a Bluetooth headset that
    /// plays music is measured only on a click, as that changes how the music sounds.
    fn update_meter(&self) {
        let imp = self.imp();
        let device = on_screen(self).then(|| self.device(false)).flatten();
        let input = device.as_ref().map(|(_, device)| &device.name);
        if imp.tested.borrow().as_ref() != input {
            imp.tested.take();
        }
        let wakes = imp.tested.borrow().is_some();
        let sleeps = device.as_ref().is_some_and(|(_, input)| self.sleeps(input));
        self.show_test(wakes, sleeps && !wakes);
        let wanted = device.filter(|_| wakes || !sleeps).map(|(sound, device)| {
            let measured = Measured {
                input: device.name,
                generation: sound.generation(),
                wakes,
            };
            (sound, measured)
        });
        let running = imp
            .metering
            .borrow()
            .as_ref()
            .map(|(measured, _, _)| measured.clone());
        if running.as_ref() == wanted.as_ref().map(|(_, measured)| measured) {
            return;
        }
        if let Some((_, _, task)) = imp.metering.take() {
            task.abort();
        }
        show_level(self.meter(), 0.0);
        let Some((sound, measured)) = wanted else {
            return;
        };
        let start = if wakes { Meter::wake } else { Meter::start };
        let Ok(meter) = start(&sound, &measured.input) else {
            return;
        };
        let mut levels = meter.levels();
        let bar = self.meter().downgrade();
        let task = glib::spawn_future_local(async move {
            while let Some(level) = levels.next().await {
                let Some(bar) = bar.upgrade() else {
                    return;
                };
                show_level(&bar, level);
            }
        });
        imp.metering.replace(Some((measured, meter, task)));
    }

    /// Shows the button of the test while it `runs`, or instead of the meter while the microphone
    /// `waits` for it.
    fn show_test(&self, runs: bool, waits: bool) {
        let imp = self.imp();
        self.meter().set_visible(!waits);
        imp.test.set_visible(runs || waits);
        imp.test
            .set_label(tr(if runs { msg!("Stop") } else { msg!("Test") }));
        imp.meter_line.hint().set_text(tr(if runs || waits {
            msg!("The headset plays in call quality during the test")
        } else {
            msg!("Speak to test the microphone")
        }));
    }
}

/// Shows the `level` of the input, from 0 to 1.
fn show_level(meter: &sway_things_ui::Meter, level: f64) {
    let percent = trf(
        msg!("{percent} %"),
        &[("percent", &(level * 100.0).round())],
    );
    meter.set(level, &percent);
}

/// Reads the snapshot of `sound` and shows it on the page; `false` once the page is gone.
async fn refresh(page: &glib::WeakRef<SoundPage>, sound: &Sound) -> bool {
    let Some(reader) = page.upgrade().map(|page| Rc::clone(&page.imp().reader)) else {
        return false;
    };
    reader.read(|| read_and_show(page, sound)).await
}

async fn read_and_show(page: &glib::WeakRef<SoundPage>, sound: &Sound) -> bool {
    let snapshot = sound.snapshot().await;
    let Some(page) = page.upgrade() else {
        return false;
    };
    page.show(snapshot);
    true
}

/// Shows the error of `result` at `problem` with `failure`, or clears an earlier one.
fn report(
    page: &glib::WeakRef<SoundPage>,
    problem: &Problem,
    result: Result<(), Error>,
    failure: Msg,
) {
    let Some(page) = page.upgrade() else {
        return;
    };
    match result {
        Ok(()) => problem.clear(),
        Err(error) => {
            problem.say(&trf(failure, &[("error", &error.text().translated())]).into());
            // A refused choice gives way to what the server has.
            page.render();
        }
    }
}

/// Fills `choice` with `labels`, keeps `names` in their order and selects `current`.
fn fill(
    choice: &gtk::DropDown,
    labels: &[&str],
    store: &RefCell<Vec<String>>,
    names: Vec<String>,
    current: &str,
) {
    let changed = *store.borrow() != names
        || choice
            .model()
            .is_none_or(|model| model.n_items() != u32::try_from(labels.len()).unwrap_or(0));
    if changed {
        // Replacing the items of the same list keeps an open list open.
        match choice.model().and_downcast::<gtk::StringList>() {
            Some(list) => list.splice(0, list.n_items(), labels),
            None => choice.set_model(Some(&gtk::StringList::new(labels))),
        }
    }
    let index = names.iter().position(|name| name == current);
    choice.set_selected(
        index
            .and_then(|i| u32::try_from(i).ok())
            .unwrap_or(u32::MAX),
    );
    store.replace(names);
}

/// The name behind the choice of `choice` in `names`.
fn chosen(choice: &gtk::DropDown, names: &[String]) -> Option<String> {
    usize::try_from(choice.selected())
        .ok()
        .and_then(|index| names.get(index).cloned())
}

/// Makes `choice` as wide as its names need, up to 40 characters, and shorten longer ones (a
/// card's `… HDMI / DisplayPort 3 Output`) with an ellipsis; it shrinks to 12 characters when the
/// page is narrow. The open list shows the names whole, wrapped only beyond 50 characters.
fn shorten_names(choice: &gtk::DropDown) {
    let factory = |shown: bool| {
        let factory = gtk::SignalListItemFactory::new();
        factory.connect_setup(move |_, item| {
            let Some(item) = item.downcast_ref::<gtk::ListItem>() else {
                return;
            };
            let label = gtk::Label::new(None);
            label.set_xalign(0.0);
            if shown {
                label.set_ellipsize(gtk::pango::EllipsizeMode::End);
                label.set_width_chars(12);
                label.set_max_width_chars(40);
            } else {
                // A wrapped label asks only for its longest word; this keeps the lines long.
                crate::widgets::text::wrap(&label);
                label.set_width_chars(30);
                label.set_max_width_chars(50);
            }
            item.set_child(Some(&label));
        });
        factory.connect_bind(|_, item| {
            let Some(item) = item.downcast_ref::<gtk::ListItem>() else {
                return;
            };
            let text = item
                .item()
                .and_downcast::<gtk::StringObject>()
                .map(|object| object.string());
            if let Some(label) = item.child().and_downcast::<gtk::Label>() {
                label.set_text(text.as_deref().unwrap_or_default());
                label.set_tooltip_text(text.as_deref());
            }
        });
        factory
    };
    choice.set_factory(Some(&factory(true)));
    choice.set_list_factory(Some(&factory(false)));
}
