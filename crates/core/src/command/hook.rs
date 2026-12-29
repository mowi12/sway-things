// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The hooks of the command line, `sway-things hook <name>`: what the core writes into the
//! generated sway files, kanshi's profiles, the notification daemons' configs, the autostart
//! entries and swayidle's arguments, and the command line parses. Their names are spelled out only here; the command line
//! maps its arguments to [`Hook`] and [`QuickSwitch`], and its tests parse every name.

/// What every hook's command line starts with.
const PREFIX: &str = "sway-things hook";

/// A hook of `sway-things hook`, by name. Its arguments, if it takes any, are the caller's.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Hook {
    /// `gsettings`: copies the stored settings with a GSettings key to GSettings.
    Gsettings,
    /// `displays`: switches a display on if none is on.
    Displays,
    /// `workspaces`: puts the workspaces on the displays connected now.
    Workspaces,
    /// `mirror`: shows displays on others as remembered.
    Mirror,
    /// `new-display`: asks how a display plugged in to a known combination is used.
    NewDisplay,
    /// `lid [action]`: turns the built-in panel off or on with the lid ([`LidAction`]); without
    /// an action, as the lid is now.
    Lid,
    /// `wallpaper`: shows the next picture of the collections whose time has come.
    Wallpaper,
    /// `clipboard`: starts or ends the watcher of the clipboard history.
    Clipboard,
    /// `night-light`: starts or ends the night light's tool.
    NightLight,
    /// `style`: writes the light or dark style it is time for, and starts the timer that turns it.
    Style,
    /// `idle [action]`: starts or ends swayidle; with an [`IdleAction`], what swayidle runs.
    Idle,
    /// `launch <id>`: starts an app by its desktop file ID.
    Launch,
    /// `autostart`: starts the XDG autostart entries through systemd.
    Autostart,
    /// `notification-click [--mako <id>]`: brings a clicked notification's app to the front.
    NotificationClick,
    /// `notification-daemon`: starts the chosen notification daemon unless one runs.
    NotificationDaemon,
    /// `panel [action]`: opens or closes swaync's panel, sliding ([`PanelAction`]); without an
    /// action, the other way than it is.
    Panel,
    /// `timezone`: sets the time zone where the computer is.
    Timezone,
    /// `quick <switch> [action]`: a button of swaync's panel ([`QuickSwitch`]).
    Quick,
    /// `waybar`: writes waybar's files of Sway Things and starts waybar with them.
    Waybar,
}

/// What a hook needs before it runs: one classification the command line dispatches by.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Needs {
    /// Nothing loaded for it: it reads what it needs itself (an app to start, the clipboard
    /// history's switch, the notification daemon), so it starts fast and works where the settings
    /// can't be loaded.
    Nothing,
    /// A connection to sway, the session of `$SWAYSOCK` or, for a hook kanshi runs, sway's newest
    /// socket, and the files of the displays: the hooks of the displays.
    Client,
    /// The user's whole session: the settings, the applier and the include status.
    Session,
}

impl Hook {
    /// What it needs before it runs.
    pub const fn needs(self) -> Needs {
        match self {
            Self::Launch
            | Self::Autostart
            | Self::Clipboard
            | Self::Timezone
            | Self::NotificationClick
            | Self::NotificationDaemon
            | Self::Panel
            | Self::Quick => Needs::Nothing,
            Self::Displays | Self::Workspaces | Self::Mirror | Self::NewDisplay | Self::Lid => {
                Needs::Client
            }
            Self::Gsettings
            | Self::Wallpaper
            | Self::NightLight
            | Self::Style
            | Self::Idle
            | Self::Waybar => Needs::Session,
        }
    }

    /// Whether the command line warns of the problems of the settings files before it runs: a hook
    /// that loads them ([`Needs::Session`]), except `waybar`, which reports its own.
    pub const fn warns_of_settings_problems(self) -> bool {
        matches!(self.needs(), Needs::Session) && !matches!(self, Self::Waybar)
    }

    /// Every hook.
    pub const ALL: [Self; 19] = [
        Self::Gsettings,
        Self::Displays,
        Self::Workspaces,
        Self::Mirror,
        Self::NewDisplay,
        Self::Lid,
        Self::Wallpaper,
        Self::Clipboard,
        Self::NightLight,
        Self::Style,
        Self::Idle,
        Self::Launch,
        Self::Autostart,
        Self::NotificationClick,
        Self::NotificationDaemon,
        Self::Panel,
        Self::Timezone,
        Self::Quick,
        Self::Waybar,
    ];

    /// Its name on the command line: `night-light`.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Gsettings => "gsettings",
            Self::Displays => "displays",
            Self::Workspaces => "workspaces",
            Self::Mirror => "mirror",
            Self::NewDisplay => "new-display",
            Self::Lid => "lid",
            Self::Wallpaper => "wallpaper",
            Self::Clipboard => "clipboard",
            Self::NightLight => "night-light",
            Self::Style => "style",
            Self::Idle => "idle",
            Self::Launch => "launch",
            Self::Autostart => "autostart",
            Self::NotificationClick => "notification-click",
            Self::NotificationDaemon => "notification-daemon",
            Self::Panel => "panel",
            Self::Timezone => "timezone",
            Self::Quick => "quick",
            Self::Waybar => "waybar",
        }
    }

    /// The command line that runs it, `sway-things hook <name>`, followed by `args`, each after a
    /// space: for a program that runs it (kanshi, mako, swaync, an autostart entry), or to name
    /// it to the user. The caller quotes the arguments as the program needs.
    pub fn command_line(self, args: &[&str]) -> String {
        let mut line = format!("{PREFIX} {}", self.name());
        for arg in args {
            line.push(' ');
            line.push_str(arg);
        }
        line
    }
}

/// Whether `text` runs a hook somewhere: a line of a generated file or of kanshi's profiles.
pub fn runs_hook(text: &str) -> bool {
    text.contains(&format!("{PREFIX} "))
}

/// A switch of swaync's button grid, the first argument of `sway-things hook quick`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum QuickSwitch {
    /// `dnd`: Do Not Disturb of the notification daemon.
    Dnd,
    /// `wifi`: Wi-Fi.
    Wifi,
    /// `bluetooth`: Bluetooth.
    Bluetooth,
    /// `sound`: the sound of the default output.
    Sound,
    /// `microphone`: the default microphone.
    Microphone,
    /// `keep-awake`: nothing happens after a while without input.
    KeepAwake,
}

impl QuickSwitch {
    /// Every switch.
    pub const ALL: [Self; 6] = [
        Self::Dnd,
        Self::Wifi,
        Self::Bluetooth,
        Self::Sound,
        Self::Microphone,
        Self::KeepAwake,
    ];

    /// Its name on the command line, also the name of swaync's button preset: `wifi`.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Dnd => "dnd",
            Self::Wifi => "wifi",
            Self::Bluetooth => "bluetooth",
            Self::Sound => "sound",
            Self::Microphone => "microphone",
            Self::KeepAwake => "keep-awake",
        }
    }

    /// The switch whose name is `name`.
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|switch| switch.name() == name)
    }

    /// The command line that toggles it: `sway-things hook quick wifi`.
    pub fn toggle_line(self) -> String {
        Hook::Quick.command_line(&[self.name()])
    }

    /// The command line that prints its state, `true` or `false`: `sway-things hook quick wifi
    /// state`.
    pub fn state_line(self) -> String {
        Hook::Quick.command_line(&[self.name(), QUICK_STATE])
    }
}

/// The action of `sway-things hook quick` that prints the switch's state.
pub const QUICK_STATE: &str = "state";

/// The command line that opens or closes swaync's panel, the other way than it is: what the
/// shortcut and the bar's bell run. It is [`Hook::Panel`]'s.
pub const PANEL_LINE: &str = "sway-things hook panel";

/// What to do with swaync's panel, the argument of `sway-things hook panel`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PanelAction {
    /// `open`: opens it and waits until it is closed.
    Open,
    /// `close`: closes it.
    Close,
    /// `screenshot-region`: closes it and takes a screenshot of a region.
    ScreenshotRegion,
    /// `screenshot-display`: closes it and takes a screenshot of the display.
    ScreenshotDisplay,
}

impl PanelAction {
    /// Every action.
    pub const ALL: [Self; 4] = [
        Self::Open,
        Self::Close,
        Self::ScreenshotRegion,
        Self::ScreenshotDisplay,
    ];

    /// Its name on the command line: `close`.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Open => "open",
            Self::Close => "close",
            Self::ScreenshotRegion => "screenshot-region",
            Self::ScreenshotDisplay => "screenshot-display",
        }
    }

    /// The command line that does it: `sway-things hook panel close`.
    pub fn line(self) -> String {
        Hook::Panel.command_line(&[self.name()])
    }
}

/// What swayidle runs, the first argument of `sway-things hook idle`. swayidle runs each command
/// through `sh -c`, so it only ever gets these fixed lines ([`IdleAction::line`]), never a word
/// from outside.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum IdleAction {
    /// `lock`: locks the screen with swaylock, unless it is locked.
    Lock,
    /// `screens-off`: turns every screen off (`output * power off`).
    ScreensOff,
    /// `screens-on`: turns every screen on again.
    ScreensOn,
    /// `suspend --on <source>`: suspends while the computer runs on that [`PowerSource`].
    Suspend(PowerSource),
}

impl IdleAction {
    /// Its name on the command line: `screens-off`.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Lock => "lock",
            Self::ScreensOff => "screens-off",
            Self::ScreensOn => "screens-on",
            Self::Suspend(_) => "suspend",
        }
    }

    /// The command line swayidle runs for it: `sway-things hook idle suspend --on battery`.
    pub fn line(self) -> String {
        match self {
            Self::Suspend(source) => {
                Hook::Idle.command_line(&[self.name(), SUSPEND_ON, source.name()])
            }
            Self::Lock | Self::ScreensOff | Self::ScreensOn => {
                Hook::Idle.command_line(&[self.name()])
            }
        }
    }
}

/// What the lid did, the argument of `sway-things hook lid` that sway's `bindswitch` lines run.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum LidAction {
    /// `closed`: the lid closed.
    Closed,
    /// `open`: the lid opened.
    Open,
}

impl LidAction {
    /// Both.
    pub const ALL: [Self; 2] = [Self::Closed, Self::Open];

    /// Its name on the command line: `closed`.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Closed => "closed",
            Self::Open => "open",
        }
    }

    /// The action whose name is `name`.
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|action| action.name() == name)
    }

    /// The command line sway runs for it: `sway-things hook lid closed`.
    pub fn line(self) -> String {
        Hook::Lid.command_line(&[self.name()])
    }
}

/// The option of `sway-things hook idle suspend` that names the power source.
pub const SUSPEND_ON: &str = "--on";

/// Where the computer takes its power from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PowerSource {
    /// `battery`: it runs on battery.
    Battery,
    /// `ac`: it is plugged in, or has no battery.
    Ac,
}

impl PowerSource {
    /// Both.
    pub const ALL: [Self; 2] = [Self::Battery, Self::Ac];

    /// Its name on the command line: `battery`.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Battery => "battery",
            Self::Ac => "ac",
        }
    }

    /// The source whose name is `name`.
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|source| source.name() == name)
    }
}

#[cfg(test)]
mod tests {
    use super::{Hook, IdleAction, LidAction, Needs, PowerSource};

    #[test]
    fn the_line_of_the_panel_is_its_hook_s() {
        assert_eq!(super::PANEL_LINE, super::Hook::Panel.command_line(&[]));
    }

    #[test]
    fn only_the_hooks_that_read_the_settings_load_the_session_and_warn_of_its_problems() {
        let session: Vec<Hook> = Hook::ALL
            .into_iter()
            .filter(|hook| hook.needs() == Needs::Session)
            .collect();
        assert_eq!(
            session,
            [
                Hook::Gsettings,
                Hook::Wallpaper,
                Hook::NightLight,
                Hook::Style,
                Hook::Idle,
                Hook::Waybar
            ]
        );
        let warning: Vec<Hook> = Hook::ALL
            .into_iter()
            .filter(|hook| hook.warns_of_settings_problems())
            .collect();
        assert_eq!(
            warning,
            [
                Hook::Gsettings,
                Hook::Wallpaper,
                Hook::NightLight,
                Hook::Style,
                Hook::Idle
            ]
        );
        let client: Vec<Hook> = Hook::ALL
            .into_iter()
            .filter(|hook| hook.needs() == Needs::Client)
            .collect();
        assert_eq!(
            client,
            [
                Hook::Displays,
                Hook::Workspaces,
                Hook::Mirror,
                Hook::NewDisplay,
                Hook::Lid
            ]
        );
    }

    #[test]
    fn the_lid_runs_fixed_lines_only() {
        assert_eq!(LidAction::Closed.line(), "sway-things hook lid closed");
        assert_eq!(LidAction::Open.line(), "sway-things hook lid open");
        for action in LidAction::ALL {
            assert_eq!(LidAction::from_name(action.name()), Some(action));
        }
    }

    #[test]
    fn swayidle_gets_fixed_lines_only() {
        assert_eq!(IdleAction::Lock.line(), "sway-things hook idle lock");
        assert_eq!(
            IdleAction::ScreensOff.line(),
            "sway-things hook idle screens-off"
        );
        assert_eq!(
            IdleAction::ScreensOn.line(),
            "sway-things hook idle screens-on"
        );
        assert_eq!(
            IdleAction::Suspend(PowerSource::Battery).line(),
            "sway-things hook idle suspend --on battery"
        );
        assert_eq!(
            IdleAction::Suspend(PowerSource::Ac).line(),
            "sway-things hook idle suspend --on ac"
        );
        for source in PowerSource::ALL {
            assert_eq!(PowerSource::from_name(source.name()), Some(source));
        }
    }
}
