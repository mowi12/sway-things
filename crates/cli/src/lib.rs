// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The command line of Sway Things: `get`, `set`, `reset`, `show-generated`, `doctor` and
//! `open`.
//!
//! [`run`] carries out a [`Command`] on a [`Session`], so the tests run it with a stand-in for
//! sway and a validator of their own; [`run_for_user`] opens the session of the user who runs
//! `sway-things`. Everything goes through the core, like in the app.

mod backup;
mod capture;
mod change;
mod displays;
mod doctor;
mod hook;
mod idle;
mod light;
mod notify;
mod output;
mod power;
mod prompt;
mod spinner;
mod stream;
mod wallpaper;

use std::fmt;
use std::io::{self, Write};
use std::os::unix::process::CommandExt as _;
use std::path::PathBuf;
use std::process::{ExitCode, Stdio};

use anstream::{AutoStream, ColorChoice};

use change::{Change, Reset, fail, get, reset, set, show_generated};
use clap::builder::PossibleValuesParser;
use clap::{Parser, Subcommand};
use displays::{Displays, Instance, note_kanshi};
pub use hook::LidArg;
use hook::{hook_for_user, run_hook};
use sway_things_core::apply::{Applier, Opened};
use sway_things_core::command;
use sway_things_core::conflict::{Known, SessionOutputs};
use sway_things_core::doctor::{Checkup, Found, Installed};
use sway_things_core::generate::{Locations, SwayValidator, Validate};
use sway_things_core::helpers;
use sway_things_core::i18n::{tr, trf};
use sway_things_core::include::IncludeStatus;
use sway_things_core::msg;
use sway_things_core::participant::Done;
use sway_things_core::paths::{Layer, Paths};
use sway_things_core::registry::{ConfigFile, Link, Registry};
use sway_things_core::state::State;
use sway_things_core::system::Details;
use wallpaper::wallpaper;

pub use doctor::{DoctorArgs, Look, doctor, doctor_with};
pub use idle::{IdleCommand, SourceArg};
pub use light::BrightnessAction;
pub use notify::{NotificationsCommand, PanelArg, Quick, QuickAction, Switch};
pub use power::{PowerProfileAction, ProfileArg};
pub use prompt::{Prompt, Terminal};
pub use spinner::Spinner;
pub use stream::Stream;

/// Read and change the settings of Sway Things.
// The help texts stay English: the man pages and completions are generated from them, and clap's
// own words ("Usage:", "Options:", its errors) can't be translated.
#[derive(Debug, Parser)]
#[command(name = "sway-things", version, long_about = None)]
pub struct Cli {
    /// What to do; without a command, `open`.
    #[command(subcommand)]
    pub command: Option<Command>,
    /// When to use colors: `--color auto|always|never`. Only `doctor` colors its report.
    #[command(flatten)]
    pub color: colorchoice_clap::Color,
    /// The ID sway gives the program of a bar (`swaybar_command`): with it, `sway-things` runs
    /// Sway Things' waybar as that bar. Only sway passes it.
    #[arg(short = 'b', value_name = "BAR_ID", hide = true)]
    pub bar: Option<String>,
}

/// A command of `sway-things`.
#[derive(Debug, Clone, PartialEq, Eq, Subcommand)]
pub enum Command {
    /// Show the value in effect and where it comes from; without a key, every stored setting
    Get {
        /// The setting, e.g. windows.gaps.inner
        key: Option<String>,
        /// The input device or display: an input device by its identifier as `swaymsg -t
        /// get_inputs` shows it, a display by its make, model and serial as `swaymsg -t
        /// get_outputs` shows them, or in a sway session by its name
        #[arg(long, value_name = "IDENTIFIER")]
        device: Option<String>,
        /// The wallpaper collection, by its name
        #[arg(long, value_name = "NAME", conflicts_with = "device")]
        collection: Option<String>,
        /// The workspace, by its name, e.g. 3 or "3: mail"
        #[arg(long, value_name = "NAME", conflicts_with_all = ["device", "collection"])]
        workspace: Option<String>,
        /// The app, by the `app_id` or `class` of its windows as `swaymsg -t get_tree` shows it
        #[arg(
            long,
            value_name = "ID",
            conflicts_with_all = ["device", "collection", "workspace"]
        )]
        app: Option<String>,
        /// Print JSON for scripts
        #[arg(long)]
        json: bool,
    },
    /// Change a setting: live, in the settings files and in the generated sway config
    Set {
        /// The setting, e.g. windows.gaps.inner
        key: String,
        /// The new value: true or false, a number, a choice, a color as #rrggbb, text, or a list
        /// as items separated by commas (us,de)
        #[arg(allow_hyphen_values = true)]
        value: String,
        /// The input device or display: an input device by its identifier as `swaymsg -t
        /// get_inputs` shows it, a display by its make, model and serial as `swaymsg -t
        /// get_outputs` shows them, or in a sway session by its name
        #[arg(long, value_name = "IDENTIFIER")]
        device: Option<String>,
        /// The wallpaper collection, by its name
        #[arg(long, value_name = "NAME", conflicts_with = "device")]
        collection: Option<String>,
        /// The workspace, by its name, e.g. 3 or "3: mail"
        #[arg(long, value_name = "NAME", conflicts_with_all = ["device", "collection"])]
        workspace: Option<String>,
        /// The app, by the `app_id` or `class` of its windows as `swaymsg -t get_tree` shows it
        #[arg(
            long,
            value_name = "ID",
            conflicts_with_all = ["device", "collection", "workspace"]
        )]
        app: Option<String>,
        /// Store the value for this machine only, in settings.d/<hostname>.toml
        #[arg(long, conflicts_with = "shared")]
        host: bool,
        /// Store the value in the shared settings.toml
        #[arg(long)]
        shared: bool,
        /// Change a setting that can lock you out without asking to keep it
        #[arg(long)]
        yes: bool,
        /// Replace generated files that were changed outside Sway Things
        #[arg(long)]
        overwrite: bool,
    },
    /// Remove the stored value of a setting and apply the value of your config, else its default
    Reset {
        /// The setting, e.g. windows.gaps.inner
        key: String,
        /// The input device or display: an input device by its identifier as `swaymsg -t
        /// get_inputs` shows it, a display by its make, model and serial as `swaymsg -t
        /// get_outputs` shows them, or in a sway session by its name
        #[arg(long, value_name = "IDENTIFIER")]
        device: Option<String>,
        /// The wallpaper collection, by its name
        #[arg(long, value_name = "NAME", conflicts_with = "device")]
        collection: Option<String>,
        /// The workspace, by its name, e.g. 3 or "3: mail"
        #[arg(long, value_name = "NAME", conflicts_with_all = ["device", "collection"])]
        workspace: Option<String>,
        /// The app, by the `app_id` or `class` of its windows as `swaymsg -t get_tree` shows it
        #[arg(
            long,
            value_name = "ID",
            conflicts_with_all = ["device", "collection", "workspace"]
        )]
        app: Option<String>,
        /// Reset a setting that can lock you out without asking to keep it
        #[arg(long)]
        yes: bool,
        /// Replace generated files that were changed outside Sway Things
        #[arg(long)]
        overwrite: bool,
    },
    /// Print the generated sway config files as they would be written, without writing them
    ShowGenerated {
        /// Only this file
        #[arg(value_parser = PossibleValuesParser::new(ConfigFile::ALL.map(ConfigFile::file_name)))]
        file: Option<String>,
    },
    /// List the snapshots of the settings files, newest first, or restore one
    ///
    /// A snapshot is taken each time the settings are saved; the newest 50 are kept, and those of
    /// the last ten bars. A restore prints what it changes, then replaces the settings and asks to
    /// keep them, as for a setting that can lock you out; the save takes a snapshot first, so it
    /// can be undone.
    History {
        /// Restore a snapshot
        #[command(subcommand)]
        action: Option<HistoryCommand>,
        /// Print JSON for scripts
        #[arg(long)]
        json: bool,
    },
    /// Write the settings as one file: the shared ones and those of this machine
    Export {
        /// The file to write; without one, the settings are printed
        file: Option<PathBuf>,
    },
    /// Replace the settings with those of an exported file
    ///
    /// Prints what changes, then replaces both settings files and asks to keep them, as for a
    /// setting that can lock you out. What the file doesn't set goes back to your config's value
    /// or the default; what Sway Things doesn't know is left out. The save takes a snapshot
    /// first, so the import can be undone with `history restore`.
    Import {
        /// The exported file
        file: PathBuf,
        /// Keep the new settings without asking
        #[arg(long)]
        yes: bool,
    },
    /// Check why settings might not take effect: the compositor, your sway config and its include
    /// line, the settings files, the generated files and the lines of your config that win
    ///
    /// The report starts with the system details for bug reports, in four groups: software (the
    /// versions of Sway Things, the compositor, GTK from sway-things-gui --version, the
    /// distribution and the kernel), services (NetworkManager, the sound server, UPower and CUPS
    /// while they run, and whether cups-pk-helper is installed), hardware (the graphics cards, and
    /// in a sway session the displays and input devices, without serial numbers) and tools
    /// (whether nm-connection-editor, blueman-manager, pwvucontrol, pavucontrol,
    /// system-config-printer, grim, slurp, wl-copy, cliphist, swappy, satty, wf-recorder and
    /// wl-screenrec are installed, with the command that installs a missing one).
    Doctor(DoctorArgs),
    /// Start the app, or bring its window up if it runs, at a page or a setting
    Open {
        /// A page, e.g. `keyboard`, or a setting, e.g. `input.keyboard.repeat_rate`
        link: Option<String>,
    },
    /// Do Not Disturb, the notification daemon that runs, and a test notification
    #[command(subcommand)]
    Notifications(NotificationsCommand),
    /// Run a hook; the generated sway config runs these
    #[command(subcommand)]
    Hook(Hook),
    /// Take a screenshot with grim, and save and copy it as the Screenshots & Clipboard page says;
    /// the screenshot keys run this
    ///
    /// The folder, the file name pattern, whether the picture is saved, copied or both, and what
    /// follows (a notification with Open and Edit, or the editor) come from the settings. A
    /// selection canceled with Escape takes no picture and is no error.
    Screenshot {
        /// What to capture: a region you select (or a window you click) with slurp, the focused
        /// window, the focused display or all displays
        #[arg(value_enum)]
        area: capture::ShotArea,
    },
    /// Start a recording of the screen with wf-recorder or wl-screenrec, or stop the one that runs
    /// so its file is complete; the recording key runs this
    Record {
        /// What to record; without it, what the Screenshots & Clipboard page says
        #[arg(value_enum)]
        area: Option<capture::RecordArea>,
        /// Only stop the recording that runs; without one, do nothing
        #[arg(long, conflicts_with = "area")]
        stop: bool,
    },
    /// Pick an entry of the clipboard history, or clear it
    #[command(subcommand)]
    Clipboard(capture::Clipboard),
    /// Change the picture of a wallpaper collection
    ///
    /// A display shows a collection when wallpaper.collection names one. The generated sway
    /// config runs `hook wallpaper` at login; a systemd user timer runs `wallpaper next --due`
    /// for collections that change daily or after an interval.
    #[command(subcommand)]
    Wallpaper(WallpaperCommand),
    /// Print or change the brightness of the screen's backlight, through logind
    ///
    /// Without --device, the backlight the firmware drives is preferred, as systemd and GNOME
    /// prefer it. A backlight never goes below 1 %, so the screen can't go black. External
    /// monitors are set on the Brightness & Night Light page (DDC/CI).
    Brightness {
        /// What to do
        #[command(subcommand)]
        action: BrightnessAction,
        /// The backlight or keyboard light by its name in /sys/class/backlight or
        /// /sys/class/leds, e.g. `intel_backlight` or `tpacpi::kbd_backlight`
        #[arg(long, global = true, value_name = "NAME")]
        device: Option<String>,
    },
    /// Print or switch the power profile, through power-profiles-daemon
    ///
    /// The profiles are the daemon's: Power Saver, Balanced and, where the computer offers it,
    /// Performance. Sway Things stores nothing; the daemon keeps the profile.
    PowerProfile {
        /// What to do
        #[command(subcommand)]
        action: PowerProfileAction,
    },
    /// Switch the night light on or off, as the Brightness & Night Light page does: stores the
    /// switch and starts or ends its tool (wlsunset or gammastep)
    NightLight {
        /// on, off or toggle
        #[arg(value_enum)]
        switch: Switch,
    },
}

/// A command of `sway-things wallpaper`.
/// What `history` does besides listing.
#[derive(Debug, Clone, PartialEq, Eq, Subcommand)]
pub enum HistoryCommand {
    /// Replace the settings with those of a snapshot
    Restore {
        /// The snapshot, as `history` lists it, e.g. 20261130T142355Z
        id: String,
        /// Keep the restored settings without asking
        #[arg(long)]
        yes: bool,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Subcommand)]
pub enum WallpaperCommand {
    /// Show the next picture of the collection
    Next {
        /// The display, as for `get`; without one, the collection of every display
        #[arg(long, value_name = "IDENTIFIER")]
        device: Option<String>,
        /// Only if its time has come; without a sway session, stop the timer instead
        #[arg(long)]
        due: bool,
    },
    /// Download the Sway Things wallpaper photos to ~/.local/share/sway-things/wallpapers
    ///
    /// The photos come from the repository mowi12/sway-things-wallpapers on github.com. Each one
    /// is kept only if it matches the list built into Sway Things. Photos that are there already
    /// are skipped. Asks first, with the number and size of the photos.
    Download {
        /// Download without asking
        #[arg(long)]
        yes: bool,
    },
}

impl WallpaperCommand {
    /// The display the command is for, as given.
    fn device(&self) -> Option<&str> {
        match self {
            Self::Next { device, .. } => device.as_deref(),
            Self::Download { .. } => None,
        }
    }
}

/// A hook of `sway-things hook`.
#[derive(Debug, Clone, PartialEq, Eq, Subcommand)]
pub enum Hook {
    /// Copy the stored settings that GTK apps read from GSettings (cursor theme and size) to
    /// GSettings; run at login and at each reload of sway
    Gsettings,
    /// Switch a display on if none is on (and have kanshi apply its profile again, if it runs):
    /// run at every start and reload of sway while Sway Things stores anything for a display, so
    /// it never leaves you without one
    Displays,
    /// Put the workspaces on the displays connected now as the Workspaces page says: run at
    /// every start and reload of sway while a rule places them, and by kanshi when it applied a
    /// profile. Reloads sway if it still has the displays of an earlier combination
    Workspaces {
        /// sway just started or reloaded
        #[arg(long)]
        started: bool,
    },
    /// Show displays on others as remembered for the displays connected now (wl-mirror), and end
    /// the mirrors of other combinations: run by kanshi when it applied a profile, and from a key
    /// binding of yours to bring back a picture that went
    Mirror,
    /// Ask once whether a display plugged in to a combination set up on the Displays page shows
    /// the same picture or extends the desktop, and remember the answer: run by kanshi when one
    /// display more than such a combination is connected
    NewDisplay,
    /// Turn the built-in display off while the lid is closed and another display is on, and on
    /// again when it opens, as the Displays page says: sway's lid switch runs these. Without an
    /// action, as the lid is now: run by kanshi after it set up the displays
    Lid {
        /// What the lid did; without, as logind says it is now
        #[arg(value_enum)]
        action: Option<LidArg>,
    },
    /// Show the next picture of each wallpaper collection whose time has come, and start the
    /// timers of those that change daily or after an interval: run when sway starts while a
    /// display shows a collection
    Wallpaper,
    /// Start the watcher of the clipboard history (wl-paste --watch cliphist store) if the
    /// Screenshots & Clipboard page has the history on, and end it if not: run at every start and
    /// reload of sway while it is on
    Clipboard,
    /// Start the night light's tool (wlsunset or gammastep) as the Brightness & Night Light page
    /// says, and end it if the night light is off: run at every start and reload of sway while it
    /// is on. A night light your config starts itself, or that runs already, is left alone.
    NightLight,
    /// Give apps the light or dark style and the GTK theme it is time for, and start the timer that
    /// turns them: run at every start and reload of sway while the style of Apps Look & Feel is
    /// Automatic, and by that timer. While darkman runs, the style is left to it.
    Style,
    /// Start swayidle as the Lock Screen page says, and end it if its switch is off: run at
    /// every start and reload of sway while it is on. A swayidle your config starts itself, or
    /// that runs already, is left alone. With an action, do what swayidle asks: swayidle runs
    /// these
    Idle {
        /// What swayidle asks for; without, start or end swayidle
        #[command(subcommand)]
        action: Option<IdleCommand>,
    },
    /// Start an installed app by its desktop file ID, as its desktop entry says (in a terminal
    /// if it asks for one): the autostart entries of Sway Things that are apps run this
    Launch {
        /// The desktop file ID, e.g. `org.mozilla.firefox.desktop`
        id: String,
    },
    /// Hand the session's variables to the systemd user session and start the XDG autostart
    /// entries through it (xdg-desktop-autostart.target): run at login while Sway Things starts
    /// them with systemd
    Autostart,
    /// Bring the window of a clicked notification's app to the front: run by swaync (as a
    /// script, with the notification in its environment) and mako (with --mako) while the
    /// Notifications page says so
    NotificationClick {
        /// The id of mako's notification; mako runs the hook with it
        #[arg(long, value_name = "ID")]
        mako: Option<u32>,
    },
    /// Start the notification daemon chosen on the Notifications page unless one runs: run at
    /// every start and reload of sway while one is chosen
    NotificationDaemon,
    /// Open or close swaync's panel, sliding in and out if the Notifications page says so: run by
    /// the panel's shortcut and the bell of the bar. After opening a panel that slides, it waits
    /// until the panel is closed: with the same command, Escape, a click beside it or a change of
    /// the focus
    Panel {
        /// What to do; without, open it or close it, the other way than it is
        #[arg(value_enum)]
        action: Option<PanelArg>,
    },
    /// Set the time zone where the computer is, as geoclue finds it, if it isn't the system's
    /// already (polkit may ask for the password): run once at login while Region & Time has the
    /// automatic time zone on
    Timezone,
    /// Switch Do Not Disturb, Wi-Fi, Bluetooth, the sound or the microphone: run by the buttons
    /// of swaync's panel
    Quick {
        /// What to switch
        which: Quick,
        /// on, off, toggle, or state to print true or false; without, the state swaync gives a
        /// toggle button, else toggle
        action: Option<QuickAction>,
    },
    /// Write the config and stylesheet of Sway Things for waybar and start waybar with them,
    /// unless one runs already or your sway config starts it: run at every start and reload of
    /// sway while waybar is the bar
    Waybar,
}

impl Command {
    /// What the command needs to run, the one table [`run_for_user`] and [`run`] dispatch on: a
    /// hook says it itself ([`command::Hook::needs`]); `doctor` opens what it can itself, on its
    /// own or on a session.
    pub fn needs(&self) -> command::Needs {
        use command::Needs;
        match self {
            // What swayidle runs reads what it needs itself, so the lock before sleep is quick.
            // The photo download needs neither the settings nor sway.
            Self::Hook(Hook::Idle { action: Some(_) })
            | Self::Wallpaper(WallpaperCommand::Download { .. }) => Needs::Nothing,
            Self::Hook(hook) => hook.name().needs(),
            Self::Notifications(NotificationsCommand::ImportSwaync { .. })
            | Self::Get { .. }
            | Self::Set { .. }
            | Self::Reset { .. }
            | Self::History { .. }
            | Self::Export { .. }
            | Self::Import { .. }
            | Self::ShowGenerated { .. }
            | Self::Wallpaper(_)
            | Self::NightLight { .. } => Needs::Session,
            Self::Open { .. }
            | Self::Screenshot { .. }
            | Self::Record { .. }
            | Self::Clipboard(_)
            | Self::Brightness { .. }
            | Self::PowerProfile { .. }
            | Self::Notifications(_)
            | Self::Doctor(_) => Needs::Nothing,
        }
    }

    /// Whether the command warns of the problems of the settings files before it runs: one that
    /// loads them ([`Command::needs`]), except those that report their own (`hook waybar`, the
    /// swaync import).
    pub fn warns_of_settings_problems(&self) -> bool {
        match self {
            Self::Hook(Hook::Idle { action: Some(_) }) | Self::Notifications(_) => false,
            Self::Hook(hook) => hook.name().warns_of_settings_problems(),
            _ => self.needs() == command::Needs::Session,
        }
    }
}

impl Hook {
    /// The core's hook this one is: the name the generated files and kanshi's profiles run it by.
    pub fn name(&self) -> command::Hook {
        match self {
            Self::Gsettings => command::Hook::Gsettings,
            Self::Displays => command::Hook::Displays,
            Self::Workspaces { .. } => command::Hook::Workspaces,
            Self::Mirror => command::Hook::Mirror,
            Self::NewDisplay => command::Hook::NewDisplay,
            Self::Lid { .. } => command::Hook::Lid,
            Self::Wallpaper => command::Hook::Wallpaper,
            Self::Clipboard => command::Hook::Clipboard,
            Self::NightLight => command::Hook::NightLight,
            Self::Style => command::Hook::Style,
            Self::Idle { .. } => command::Hook::Idle,
            Self::Launch { .. } => command::Hook::Launch,
            Self::Autostart => command::Hook::Autostart,
            Self::NotificationClick { .. } => command::Hook::NotificationClick,
            Self::NotificationDaemon => command::Hook::NotificationDaemon,
            Self::Panel { .. } => command::Hook::Panel,
            Self::Timezone => command::Hook::Timezone,
            Self::Quick { .. } => command::Hook::Quick,
            Self::Waybar => command::Hook::Waybar,
        }
    }
}

/// The binary of the app.
pub const GUI: &str = "sway-things-gui";

/// The environment variable that names the binary of the app, ahead of the one next to
/// `sway-things` and the one in `PATH`.
pub const GUI_ENV: &str = "SWAY_THINGS_GUI";

/// How `sway-things` ends.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Exit {
    /// It did what was asked.
    Ok = 0,
    /// Something went wrong: sway rejected a command or the generated config, a file can't be
    /// read or written, the app can't be found or started, or the output can't be written (a
    /// closed pipe isn't a failure). For `doctor`: it couldn't do its job, e.g. `--fix` couldn't
    /// write the files.
    Failure = 1,
    /// The arguments are wrong: an unknown key or page, a value the setting doesn't take.
    Usage = 2,
    /// The user's sway config doesn't include the generated files yet, so nothing is changed.
    ReadOnly = 3,
    /// The change was refused or not kept: a risky setting without a terminal or `--yes`, a
    /// change that wasn't kept, a setting the compositor doesn't support, a generated file that
    /// was changed outside and not overwritten.
    Refused = 4,
    /// `doctor` ran and found at least one problem, also after `--fix`. Warnings don't count.
    Problems = 5,
}

impl Exit {
    /// Every exit status, in the order of its code.
    pub const ALL: [Self; 6] = [
        Self::Ok,
        Self::Failure,
        Self::Usage,
        Self::ReadOnly,
        Self::Refused,
        Self::Problems,
    ];

    /// The exit code.
    pub const fn code(self) -> u8 {
        self as u8
    }
}

impl From<Exit> for ExitCode {
    fn from(exit: Exit) -> Self {
        Self::from(exit.code())
    }
}

/// What a command works on: the applier with the settings and the session, and the include status
/// of the user's sway config.
#[derive(Debug)]
pub struct Session<V> {
    /// The settings and the connection to sway, if it runs.
    pub applier: Applier<V>,
    /// Whether the user's config includes the generated files.
    pub status: IncludeStatus,
    /// Which programs are installed, for the commands that say what a setting lacks.
    pub helpers: Option<helpers::Look>,
    /// Whether the command saved the settings. What follows them then runs also if a generated
    /// file couldn't be written.
    pub saved: bool,
}

/// Whether to color what goes to `stream`: `--color`, `NO_COLOR`, `CLICOLOR`, `CLICOLOR_FORCE`
/// and whether it is a terminal decide, as [`AutoStream::choice`] tells.
fn color_for(stream: &impl anstream::stream::RawStream) -> bool {
    AutoStream::choice(stream) != ColorChoice::Never
}

/// Runs `command` for the user who runs `sway-things`: with their settings files, their sway
/// config and, if there is one, their sway session. `open` needs neither.
pub async fn run_for_user(command: &Command) -> Exit {
    let (mut stdout, mut stderr) = (io::stdout().lock(), io::stderr());
    let (mut out, mut err) = (Stream::new(&mut stdout), Stream::new(&mut stderr));
    let exit = for_user(command, &mut out, &mut err).await;
    stream::ended(exit, &out, &mut err)
}

/// [`run_for_user`] with its output on `out` and `err`: dispatched on what the command needs
/// ([`Command::needs`]), the doctor aside, which works where the session can't be opened.
async fn for_user(command: &Command, out: &mut Stream<'_>, err: &mut Stream<'_>) -> Exit {
    match (command, command.needs()) {
        (Command::Doctor(args), _) => return doctor_for_user(args, out, err).await,
        (Command::Hook(hook), command::Needs::Nothing) => {
            return hook::run_without_session(hook, out, err).await;
        }
        (Command::Hook(hook), command::Needs::Client) => return hook_for_user(hook, err).await,
        (_, command::Needs::Nothing | command::Needs::Client) => {
            if let Some(exit) = run_alone(command, out, err).await {
                return exit;
            }
        }
        (_, command::Needs::Session) => {}
    }
    let Opened {
        applier, status, ..
    } = match Applier::open().await {
        Ok(opened) => opened,
        Err(error) => {
            return fail_with(err, &error.text());
        }
    };
    let helpers = matches!(command, Command::Get { .. } | Command::Set { .. })
        .then(|| helpers::Look::read(std::env::var_os("PATH").as_deref()));
    let mut session = Session {
        applier,
        status,
        helpers,
        saved: false,
    };
    run_in(command, &mut session, &mut Terminal::default(), out, err).await
}

/// After a command that changed `keys` and ended with `exit`: what follows the change in the
/// session it runs in ([`Applier::after_change`]: the clipboard history's watcher, the night
/// light's tool, the timers of the wallpaper collections and the automatic style), with what went wrong on stderr.
async fn after_change<V: Validate>(
    session: &mut Session<V>,
    keys: &[&str],
    exit: Exit,
    io: &mut Io<'_, '_, '_>,
) -> Exit {
    if exit != Exit::Ok && !session.saved {
        return exit;
    }
    for done in session.applier.after_change(keys).await {
        report_follow_up(done, io);
    }
    exit
}

/// Says on stderr what went wrong with a follow-up, and why the night light or swayidle runs
/// none.
fn report_follow_up(done: Done, io: &mut Io<'_, '_, '_>) {
    match done {
        Done::Idle {
            result: Ok(synced),
            external,
        } => idle::report(&synced, external, io.err),
        Done::Idle {
            result: Err(error), ..
        } => {
            io.error(error.text().translated());
        }
        Done::NightLight {
            result: Ok(synced),
            external,
        } => light::report(&synced, external, io.err),
        Done::NightLight {
            result: Err(error), ..
        } => {
            io.error(error.text().translated());
        }
        Done::Clipboard(Err(error)) => {
            io.error(error.text().translated());
        }
        Done::Wallpaper(Err(error)) => io.warn(error.text().translated()),
        Done::Style(Err(error)) => io.warn(error.translated()),
        Done::Lid(Err(error)) | Done::Workspaces(Err(error)) => {
            io.error(error.text().translated());
        }
        Done::Service(Err(error)) => {
            io.error(error);
        }
        Done::Clipboard(Ok(_))
        | Done::Lid(Ok(()))
        | Done::Workspaces(Ok(()))
        | Done::Wallpaper(Ok(()))
        | Done::Style(Ok(()))
        | Done::Service(Ok(())) => {}
    }
}

/// Prints `text` as an error line on `err` and returns [`Exit::Failure`].
fn fail_with(err: &mut Stream<'_>, text: &sway_things_core::i18n::Text) -> Exit {
    writeln!(err, "{}", error_line(&text.translated()));
    Exit::Failure
}

/// `sway-things -b <id>`, run by sway as the program of a bar of the user's that Sway Things took
/// over: becomes waybar, or swaybar if waybar can't be run ([`takeover::become_bar`]), with what
/// went wrong on `err`, for sway's log. It returns if waybar's systemd unit runs the bar, saying
/// so on `err`, or if neither can be run.
///
/// [`takeover::become_bar`]: sway_things_core::bar::takeover::become_bar
pub fn run_bar(id: &str, err: &mut Stream<'_>) -> Exit {
    use sway_things_core::bar::takeover::{Became, become_bar};
    let became = become_bar(id, |text| {
        writeln!(err, "{}", error_line(&text.translated()));
    });
    match became {
        Became::Unit(enabled) => {
            let text = sway_things_core::bar::unit::runs_the_bar(enabled);
            writeln!(err, "{}", text.translated());
            Exit::Ok
        }
        Became::Failed(text) => fail_with(err, &text),
    }
}

/// `doctor` for the user who runs `sway-things`. It works without a session and without sway,
/// when the others can't: then the installed `sway` validates the generated files, if there is
/// one. On a terminal, the report is colored and a spinner tells what it checks; never for
/// `--json`.
async fn doctor_for_user(args: &DoctorArgs, out: &mut Stream<'_>, err: &mut Stream<'_>) -> Exit {
    let stdout = io::stdout();
    let look = if args.json {
        Look::default()
    } else {
        Look {
            color: color_for(&stdout),
            spinner: Spinner::stderr(color_for(&io::stderr())),
        }
    };
    let (paths, locations) = match Paths::from_env()
        .and_then(|paths| Locations::from_env().map(|locations| (paths, locations)))
    {
        Ok(found) => found,
        Err(error) => {
            look.spinner.clear();
            return fail_with(err, &error.text());
        }
    };
    look.spinner.say(tr(msg!("Loading the settings files…")));
    let state = State::load(Registry::builtin(), paths);
    let validator = SwayValidator::new();
    look.spinner.say(tr(msg!("Asking sway for its version…")));
    let (found, main) = Found::detect(&validator).await;
    look.spinner.say(tr(msg!("Reading your sway config…")));
    let status = IncludeStatus::detect_on_disk(main.path().as_deref(), &locations);
    look.spinner.say(tr(msg!("Collecting the system details…")));
    let system = Details::for_user(found.compositor(), find_gui().as_deref()).await;
    let checkup = Checkup::for_user(&found, &state, &locations, &status, &validator).await;
    doctor_with(&checkup, Some(&system), args, out, &look).await
}

/// A command that needs neither the settings nor a session ([`Command::needs`]), the same for the
/// user and on a session: each reads what it needs itself. `None` for a command that needs more,
/// and for the hooks and the doctor, which run their own way on each.
async fn run_alone(command: &Command, out: &mut Stream<'_>, err: &mut Stream<'_>) -> Option<Exit> {
    if command.needs() != command::Needs::Nothing {
        return None;
    }
    Some(match command {
        Command::Open { link } => open(link.as_deref(), err),
        Command::Screenshot { area } => capture::screenshot(*area, err).await,
        Command::Record { area, stop } => capture::record(*area, *stop, err).await,
        Command::Clipboard(action) => capture::clipboard(*action, err).await,
        Command::Brightness { action, device } => {
            light::brightness(
                sway_things_core::brightness::sysfs(),
                action,
                device.as_deref(),
                out,
                err,
            )
            .await
        }
        Command::PowerProfile { action } => {
            power::power_profile(action, &sway_things_core::power::Bus::System, out, err).await
        }
        Command::Notifications(command) => notify::notifications(command, out, err).await,
        Command::Wallpaper(WallpaperCommand::Download { yes }) => {
            wallpaper::download(*yes, out, err)
        }
        Command::Doctor(_)
        | Command::Hook(_)
        | Command::Get { .. }
        | Command::Set { .. }
        | Command::Reset { .. }
        | Command::History { .. }
        | Command::Export { .. }
        | Command::Import { .. }
        | Command::ShowGenerated { .. }
        | Command::Wallpaper(_)
        | Command::NightLight { .. } => return None,
    })
}

/// The layer `set --host` or `--shared` asks for; `None` for the setting's own.
const fn layer_of(host: bool, shared: bool) -> Option<Layer> {
    match (host, shared) {
        (true, _) => Some(Layer::Host),
        (_, true) => Some(Layer::Shared),
        _ => None,
    }
}

/// Runs `command` on `session`. Results go to `out`, errors and warnings to `err`; `prompt` asks
/// whether to keep a risky change. Output that can't be written ends it as
/// [`run_for_user`] says.
pub async fn run<V: Validate>(
    command: &Command,
    session: &mut Session<V>,
    prompt: &mut impl Prompt,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> Exit {
    let (mut out, mut err) = (Stream::new(out), Stream::new(err));
    let exit = run_in(command, session, prompt, &mut out, &mut err).await;
    stream::ended(exit, &out, &mut err)
}

/// [`run`] with its output on `out` and `err`.
#[expect(
    clippy::too_many_lines,
    reason = "one arm per command of the command line, each handing it on"
)]
async fn run_in<V: Validate>(
    command: &Command,
    session: &mut Session<V>,
    prompt: &mut impl Prompt,
    out: &mut Stream<'_>,
    err: &mut Stream<'_>,
) -> Exit {
    if let Some(exit) = run_alone(command, out, err).await {
        return exit;
    }
    let mut io = Io { out, err };
    if command.warns_of_settings_problems() {
        for problem in session.applier.state().problems() {
            io.warn(problem);
        }
    }
    // The outputs of the session: what they run with, for the values that nothing sets, and
    // the identifier of a display named by its name.
    let displays = match Displays::of(command, session, &mut io).await {
        Ok(displays) => displays,
        Err(exit) => return exit,
    };
    let resolved = |key: Option<&str>, device: Option<&str>| displays.resolve(key, device);
    let known = Known {
        devices: None,
        outputs: displays
            .outputs
            .as_ref()
            .map(|outputs| outputs as &dyn SessionOutputs),
    };
    match command {
        Command::Get {
            key,
            device,
            collection,
            workspace,
            app,
            json,
        } => {
            let device = match collection.as_ref().or(workspace.as_ref()).or(app.as_ref()) {
                Some(instance) => Some(instance.clone()),
                None => resolved(key.as_deref(), device.as_deref()),
            };
            get(
                session,
                key.as_deref(),
                device.as_deref(),
                displays.outputs.as_ref(),
                *json,
                &mut io,
            )
        }
        Command::Set {
            key,
            value,
            device,
            collection,
            workspace,
            app,
            host,
            shared,
            yes,
            overwrite,
        } => {
            let instance = Instance {
                device: device.as_deref(),
                collection: collection.as_deref(),
                workspace: workspace.as_deref(),
                app: app.as_deref(),
            };
            let device = match displays.stored_for(key, instance) {
                Ok(device) => device,
                Err(error) => return fail(&mut io, &error.into()),
            };
            let change = Change {
                key,
                device: device.as_deref(),
                text: value,
                layer: layer_of(*host, *shared),
                yes: *yes,
            };
            let exit = set(session, &change, *overwrite, prompt, &mut io).await;
            note_kanshi(session, key, exit, false, &mut io).await;
            after_change(session, &[key.as_str()], exit, &mut io).await
        }
        Command::Reset {
            key,
            device,
            collection,
            workspace,
            app,
            yes,
            overwrite,
        } => {
            let instance = Instance {
                device: device.as_deref(),
                collection: collection.as_deref(),
                workspace: workspace.as_deref(),
                app: app.as_deref(),
            };
            let device = match displays.stored_for(key, instance) {
                Ok(device) => device,
                Err(error) => return fail(&mut io, &error.into()),
            };
            let reset_of = Reset {
                key,
                device: device.as_deref(),
                yes: *yes,
                known,
            };
            let exit = reset(session, &reset_of, *overwrite, prompt, &mut io).await;
            note_kanshi(session, key, exit, true, &mut io).await;
            after_change(session, &[key.as_str()], exit, &mut io).await
        }
        Command::ShowGenerated { file } => show_generated(session, file.as_deref(), &mut io),
        Command::History { action: None, json } => backup::list(session, *json, &mut io),
        Command::History {
            action: Some(HistoryCommand::Restore { id, yes }),
            ..
        } => backup::replace(session, backup::Source::Snapshot(id), *yes, prompt, &mut io).await,
        Command::Export { file } => backup::export(session, file.as_deref(), &mut io),
        Command::Import { file, yes } => {
            backup::replace(session, backup::Source::File(file), *yes, prompt, &mut io).await
        }
        Command::Doctor(args) => doctor_in(session, args, io.out).await,
        Command::Hook(hook) => run_hook(hook, session, &mut io).await,
        Command::Wallpaper(command) => wallpaper(session, command, &displays, &mut io).await,
        Command::Notifications(NotificationsCommand::ImportSwaync { file }) => {
            notify::import_swaync(session, file.as_deref(), &mut io).await
        }
        // They need no session, and ran alone above.
        Command::Open { .. }
        | Command::Screenshot { .. }
        | Command::Record { .. }
        | Command::Clipboard(_)
        | Command::Brightness { .. }
        | Command::PowerProfile { .. }
        | Command::Notifications(_) => Exit::Ok,
        Command::NightLight { .. } => {
            let exit = light::run(command, session, prompt, &mut io).await;
            after_change(session, &sway_things_core::night_light::KEYS, exit, &mut io).await
        }
    }
}

/// `open`: starts the app at `link`, or without one, and returns at once. A running app brings
/// its window up instead. An unknown link is reported with the pages or keys there are, and the
/// app isn't started.
#[allow(
    clippy::zombie_processes,
    reason = "the app outlives sway-things, which ends right after starting it"
)]
pub fn open(link: Option<&str>, err: &mut Stream<'_>) -> Exit {
    if let Some(text) = link
        && let Err(error) = Link::parse(text, Registry::builtin())
    {
        writeln!(err, "{}", error_line(&error.text().translated()));
        return Exit::Usage;
    }
    let Some(gui) = find_gui() else {
        let text = trf(
            msg!(
                "can't find {program}. Install it next to sway-things or in PATH, or name it in \
                 {variable}."
            ),
            &[("program", &GUI), ("variable", &GUI_ENV)],
        );
        writeln!(err, "{}", error_line(&text));
        return Exit::Failure;
    };
    let mut command = std::process::Command::new(&gui);
    command
        .args(link)
        .stdin(Stdio::null())
        // A group of its own, so Ctrl+C in the terminal that ran `sway-things open` leaves it.
        .process_group(0);
    match command.spawn() {
        Ok(_) => Exit::Ok,
        Err(error) => {
            let text = trf(
                msg!("can't start {program}: {error}"),
                &[("program", &gui.display()), ("error", &error)],
            );
            writeln!(err, "{}", error_line(&text));
            Exit::Failure
        }
    }
}

/// The binary of the app: the one `SWAY_THINGS_GUI` names, the one next to `sway-things`, or the
/// first in `PATH`.
fn find_gui() -> Option<PathBuf> {
    if let Some(named) = std::env::var_os(GUI_ENV).filter(|named| !named.is_empty()) {
        return Some(PathBuf::from(named));
    }
    let beside = std::env::current_exe()
        .ok()
        .and_then(|exe| Some(exe.parent()?.join(GUI)));
    if let Some(beside) = beside.filter(|path| path.is_file()) {
        return Some(beside);
    }
    let paths = std::env::var_os("PATH").unwrap_or_default();
    std::env::split_paths(&paths)
        .map(|dir| dir.join(GUI))
        .find(|path| path.is_file())
}

/// `doctor` on an open session: the compositor is the one the applier generates for.
async fn doctor_in<V: Validate>(
    session: &mut Session<V>,
    args: &DoctorArgs,
    out: &mut Stream<'_>,
) -> Exit {
    let compositor = session.applier.compositor();
    let found = if session.applier.in_session() {
        Found::Session(compositor)
    } else {
        Found::NoSession {
            // TRANSLATORS: Why `sway-things doctor` found no sway session.
            reason: msg!("not in a sway session").into(),
            installed: Installed::Version(compositor),
        }
    };
    let checkup = Checkup::for_session(&found, &mut session.applier, &session.status).await;
    doctor(&checkup, None, args, out).await
}

/// Where the output goes: results to `out`, errors and warnings to `err`. Each keeps its first
/// write error for [`stream::ended`].
struct Io<'a, 'o, 'e> {
    out: &'a mut Stream<'o>,
    err: &'a mut Stream<'e>,
}

impl Io<'_, '_, '_> {
    fn out(&mut self, text: impl fmt::Display) {
        writeln!(self.out, "{text}");
    }

    fn note(&mut self, text: impl fmt::Display) {
        writeln!(self.err, "{}", plain(&text));
    }

    fn warn(&mut self, text: impl fmt::Display) {
        // TRANSLATORS: A warning on the command line.
        let line = trf(msg!("warning: {message}"), &[("message", &plain(&text))]);
        writeln!(self.err, "{line}");
    }

    fn error(&mut self, text: impl fmt::Display) -> &mut Self {
        writeln!(self.err, "{}", error_line(&text));
        self
    }
}

/// An error message on the command line: `error: ` and `text`.
fn error_line(text: &dyn fmt::Display) -> String {
    // TRANSLATORS: An error on the command line.
    trf(msg!("error: {message}"), &[("message", &plain(text))])
}

/// `text` for the terminal: what a file or a device put into it can't move the cursor, hide what
/// follows or change colors. Line breaks and tabs stay.
fn plain(text: &dyn fmt::Display) -> String {
    let mut plain = String::new();
    for char in text.to_string().chars() {
        if char.is_control() && !matches!(char, '\n' | '\t') {
            plain.extend(char.escape_default());
        } else {
            plain.push(char);
        }
    }
    plain
}

#[cfg(test)]
mod tests {
    use super::Exit;

    #[test]
    fn all_lists_every_exit_code_once_in_order() {
        let codes: Vec<u8> = Exit::ALL.iter().map(|exit| exit.code()).collect();
        assert_eq!(codes, [0, 1, 2, 3, 4, 5]);
    }
}

#[cfg(test)]
mod display_tests {
    use super::displays::resolve_display;
    use sway_things_core::sway_outputs::Outputs;

    #[test]
    fn a_display_named_by_its_name_is_stored_by_its_identifier() {
        let json = r#"[{"name": "DP-4", "active": true, "primary": false, "make": "Dell",
            "model": "U2723QE", "serial": "ABC", "modes": []}]"#;
        let outputs = Outputs::from_reply(json);
        let resolve = |key, device| resolve_display(key, device, Some(&outputs));
        assert_eq!(
            resolve(Some("output.scale"), Some("DP-4")).as_deref(),
            Some("Dell U2723QE ABC")
        );
        assert_eq!(
            resolve(None, Some("DP-4")).as_deref(),
            Some("Dell U2723QE ABC")
        );
        // Not connected, or not a setting of displays: as given.
        assert_eq!(
            resolve(Some("output.scale"), Some("DP-9")).as_deref(),
            Some("DP-9")
        );
        assert_eq!(
            resolve(Some("input.touchpad.tap"), Some("DP-4")).as_deref(),
            Some("DP-4")
        );
        assert_eq!(
            resolve_display(Some("output.scale"), Some("DP-4"), None).as_deref(),
            Some("DP-4")
        );
        assert_eq!(resolve(Some("output.scale"), None), None);
    }
}
