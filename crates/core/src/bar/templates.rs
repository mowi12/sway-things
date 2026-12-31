// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Templates of custom modules the page offers: a module definition, and for most a script.
//!
//! The scripts ship inside the program (`crates/core/src/bar/templates/*.sh`) and are copied on
//! request to `~/.config/sway-things/waybar/scripts/`, where they are the user's: waybar runs
//! them, Sway Things never does, and a file there that isn't a copy of a template is never
//! written over. The module definition names the script by its path, quoted for the shell waybar
//! runs `exec` and the click commands with, followed by plain words.
//!
//! Sway Things itself never reaches the network, and neither do most templates. The few that do
//! (the check for updates and the unofficial usage modules of command line agents,
//! [`Group::AgentUsage`], which ask their vendor's endpoint with the login the vendor's own
//! command line tool keeps) say what they send where in [`Template::network`], and the page adds
//! one only after the user confirmed that. They never pose as another program (no borrowed
//! User-Agent) and never start another vendor's tool in the background.
//!
//! A template may add several modules ([`Template::parts`]): the agents' pill is a drawer group
//! whose members show the main agent, the other near its limit, and each in detail, all from one
//! script and one shared cache.

use std::path::{Path, PathBuf};

use serde_json::{Map, Value};

use super::{BarError, WaybarFiles};
use crate::command::{IdleAction, PANEL_LINE};
use crate::i18n::Msg;
use crate::msg;
use crate::notifications::Daemon;
use crate::push;

/// The line every script of a template has near its top; a script without it isn't one of
/// ours and is never written over.
pub const MARKER: &str = "# Sway Things template:";

/// The groups the templates are shown in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Group {
    /// Everyday modules, offline.
    General,
    /// Unofficial usage limits of command line agents: they use the tool's own login and an
    /// undocumented endpoint that may change or break.
    AgentUsage,
}

/// A template of a custom module.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Template {
    /// Its id, which is also the name of its module: `custom/<id>`.
    pub id: &'static str,
    /// Its name to show.
    pub title: Msg,
    /// What it shows.
    pub description: Msg,
    /// Its group.
    pub group: Group,
    /// The programs it needs, beyond a POSIX shell.
    pub needs: &'static [&'static str],
    /// The script: its file name and text, if it has one.
    pub script: Option<(&'static str, &'static str)>,
    /// The menu it opens, for waybar's `menu-file`: its file name and text, if it has one.
    pub menu: Option<(&'static str, &'static str)>,
    /// The module definition as JSON; `$MENU` stands for the menu's path, `$SCRIPT` stands for the script's path, quoted for a
    /// shell, and for a template with [`Template::parts`], `$MAIN` and `$OTHER` for the agents,
    /// the main one first ([`Template::chooses_main`]).
    pub module: &'static str,
    /// The name of its item in the lanes, if it isn't `custom/<id>`.
    pub name: Option<&'static str>,
    /// The definitions of the other modules it adds, by name (the members of its group), with
    /// the same placeholders.
    pub parts: &'static [(&'static str, &'static str)],
    /// What it sends where over the network, and how often, if it reaches the network at all:
    /// the page asks before it adds it ([`Template::uses_network`]).
    pub network: Option<Msg>,
}

/// The script of the usage modules of command line agents.
const AI_USAGE: (&str, &str) = ("ai-usage.sh", include_str!("templates/ai-usage.sh"));

/// The script of the bell, for swaync and mako.
const NOTIFICATIONS: (&str, &str) = (
    "notifications.sh",
    include_str!("templates/notifications.sh"),
);

/// The name of the bell to show, whichever daemon it is for.
const NOTIFICATIONS_TITLE: Msg = msg!("Notifications");

/// The bell for mako, which has no panel: offered in place of swaync's where mako is in use
/// ([`Template::for_daemon`]).
const MAKO_NOTIFICATIONS: Template = Template {
    id: "notifications",
    title: NOTIFICATIONS_TITLE,
    description: msg!(
        "A bell with the number of notifications, crossed out during Do Not Disturb. Click to turn \
         Do Not Disturb on or off."
    ),
    group: Group::General,
    needs: &["makoctl"],
    script: Some(NOTIFICATIONS),
    menu: None,
    module: r#"{"exec": "$SCRIPT mako", "return-type": "json", "interval": 5, "signal": 8,
        "format": "{icon}{text}", "format-icons": {"default": "🔔", "dnd-notification": "🔕",
        "dnd-none": "🔕"}, "on-click": "$SCRIPT toggle"}"#,
    name: None,
    parts: &[],
    network: None,
};

/// The agents the usage modules know, by their id in the script: Claude Code and Codex.
pub const AGENTS: [&str; 2] = ["claude", "codex"];

/// The templates, in the order the page shows them.
pub const TEMPLATES: &[Template] = &[
    Template {
        id: "pomodoro",
        title: msg!("Pomodoro timer"),
        description: msg!(
            "Work and break phases. Click to start or pause, right-click to reset, middle-click \
             for the next phase and scroll to change the time."
        ),
        group: Group::General,
        needs: &[],
        script: Some(("pomodoro.sh", include_str!("templates/pomodoro.sh"))),
        menu: None,
        module: r#"{"exec": "$SCRIPT", "return-type": "json", "interval": 1, "signal": 10,
            "tooltip": true,
            "on-click": "$SCRIPT toggle", "on-click-right": "$SCRIPT reset",
            "on-click-middle": "$SCRIPT skip", "on-scroll-up": "$SCRIPT up",
            "on-scroll-down": "$SCRIPT down"}"#,
        name: None,
        parts: &[],
        network: None,
    },
    Template {
        id: "camera",
        title: msg!("Camera in use"),
        description: msg!("A camera icon while any app has a camera open"),
        group: Group::General,
        needs: &["fuser"],
        script: Some(("camera.sh", include_str!("templates/camera.sh"))),
        menu: None,
        module: r#"{"exec": "$SCRIPT", "return-type": "json", "interval": 3}"#,
        name: None,
        parts: &[],
        network: None,
    },
    Template {
        id: "microphone",
        title: msg!("Microphone"),
        description: msg!(
            "Volume of the microphone and whether it is muted. Click to mute it, scroll to change \
             the volume."
        ),
        group: Group::General,
        needs: &["wpctl"],
        script: None,
        // Waybar's own scrolling and `.muted` are the output's, so both are set here and in the
        // stylesheet.
        menu: None,
        module: r#"{"format": "{format_source}", "format-source": "{volume}% \uf130",
            "format-source-muted": "\uf131", "tooltip-format": "{source_desc}",
            "on-click": "wpctl set-mute @DEFAULT_AUDIO_SOURCE@ toggle",
            "on-scroll-up": "wpctl set-volume -l 1 @DEFAULT_AUDIO_SOURCE@ 1%+",
            "on-scroll-down": "wpctl set-volume @DEFAULT_AUDIO_SOURCE@ 1%-"}"#,
        name: Some("pulseaudio#microphone"),
        parts: &[],
        network: None,
    },
    Template {
        id: "updates",
        title: msg!("Updates available"),
        description: msg!("How many package updates there are, hidden while there are none"),
        group: Group::General,
        needs: &[],
        script: Some(("updates.sh", include_str!("templates/updates.sh"))),
        menu: None,
        module: r#"{"exec": "$SCRIPT", "return-type": "json", "interval": 1800}"#,
        name: None,
        parts: &[],
        network: Some(msg!(
            "On Arch, checkupdates downloads a fresh copy of the package lists from your mirrors every half hour. With apt, dnf or zypper it reads the lists as they were last refreshed and uses no network."
        )),
    },
    Template {
        id: "battery-notify",
        title: msg!("Low battery warning"),
        description: msg!("No text, only a notification at 15 % and at 5 % while discharging"),
        group: Group::General,
        needs: &["notify-send"],
        script: Some((
            "battery-notify.sh",
            include_str!("templates/battery-notify.sh"),
        )),
        menu: None,
        module: r#"{"exec": "$SCRIPT", "return-type": "json", "interval": 60}"#,
        name: None,
        parts: &[],
        network: None,
    },
    Template {
        id: "vpn",
        title: msg!("VPN status"),
        description: msg!("The VPN and WireGuard connections that are up. Click to edit them."),
        group: Group::General,
        needs: &["nmcli"],
        script: Some(("vpn.sh", include_str!("templates/vpn.sh"))),
        menu: None,
        module: r#"{"exec": "$SCRIPT", "return-type": "json", "interval": 30,
            "on-click": "nm-connection-editor"}"#,
        name: None,
        parts: &[],
        network: None,
    },
    Template {
        id: "system-load",
        title: msg!("Highest system load"),
        description: msg!(
            "The highest of processor, memory, temperature and disk use, all four in the tooltip"
        ),
        group: Group::General,
        needs: &[],
        script: Some(("system-load.sh", include_str!("templates/system-load.sh"))),
        menu: None,
        module: r#"{"exec": "$SCRIPT", "return-type": "json", "interval": 5}"#,
        name: None,
        parts: &[],
        network: None,
    },
    Template {
        id: "power",
        title: msg!("Power menu"),
        description: msg!("A menu to lock, suspend, log out, restart or shut down"),
        group: Group::General,
        needs: &[],
        script: None,
        menu: Some(("power-menu.xml", include_str!("templates/power-menu.xml"))),
        module: r#"{"format": "⏻", "tooltip-format": "Power", "menu": "on-click",
            "menu-file": "$MENU", "menu-actions": {"lock": "$LOCK",
            "suspend": "systemctl suspend", "log-out": "swaymsg exit",
            "restart": "systemctl reboot", "shut-down": "systemctl poweroff"}}"#,
        name: None,
        parts: &[],
        network: None,
    },
    Template {
        id: "notifications",
        title: NOTIFICATIONS_TITLE,
        description: msg!(
            "A bell with the number of notifications, crossed out during Do Not Disturb. Click to \
             open swaync's panel, right-click for Do Not Disturb."
        ),
        group: Group::General,
        needs: &["swaync-client"],
        script: Some(NOTIFICATIONS),
        menu: None,
        module: r#"{"exec": "$SCRIPT swaync", "return-type": "json", "escape": true,
            "restart-interval": 5,
            "format": "{icon}{text}", "format-icons": {"default": "🔔", "dnd-notification": "🔕",
            "dnd-none": "🔕", "inhibited-notification": "🔕", "inhibited-none": "🔕",
            "dnd-inhibited-notification": "🔕", "dnd-inhibited-none": "🔕"},
            "on-click": "$PANEL", "on-click-right": "swaync-client -d -sw"}"#,
        name: None,
        parts: &[],
        network: None,
    },
    Template {
        id: "ai-usage",
        title: msg!("Agents' usage pill (unofficial)"),
        description: msg!(
            "One pill with the usage limits of your main command line agent, Claude Code or Codex. \
             The other joins it only near its limit, and hovering shows each in detail. It is \
             unofficial and uses each tool's own login and undocumented endpoints, which may \
             change or break."
        ),
        group: Group::AgentUsage,
        needs: &["curl", "jq"],
        script: Some(AI_USAGE),
        menu: None,
        module: r#"{"orientation": "inherit",
            "modules": ["group/ai-usage-head", "custom/ai-detail#$OTHER",
                "custom/ai-detail#$MAIN"],
            "drawer": {"transition-duration": 250, "transition-left-to-right": false,
                "children-class": "drawer-child"}}"#,
        name: Some("group/ai-usage"),
        parts: &[
            (
                "group/ai-usage-head",
                r#"{"orientation": "inherit", "modules": ["custom/ai-usage#$MAIN",
                    "custom/ai-alert#$OTHER"]}"#,
            ),
            (
                "custom/ai-usage#$MAIN",
                r#"{"exec": "$SCRIPT head $MAIN $OTHER", "return-type": "json",
                    "interval": 60, "signal": 9, "tooltip": true,
                    "on-click": "$SCRIPT refresh $MAIN", "on-click-right": "$SCRIPT open $MAIN"}"#,
            ),
            (
                "custom/ai-alert#$OTHER",
                r#"{"exec": "$SCRIPT alert $OTHER $MAIN $OTHER", "return-type": "json",
                    "interval": 60, "signal": 9, "tooltip": true,
                    "on-click": "$SCRIPT refresh $OTHER", "on-click-right": "$SCRIPT open $OTHER"}"#,
            ),
            (
                "custom/ai-detail#$MAIN",
                r#"{"exec": "$SCRIPT detail $MAIN $MAIN $OTHER", "return-type": "json",
                    "interval": 60, "signal": 9, "tooltip": true,
                    "on-click": "$SCRIPT refresh $MAIN", "on-click-right": "$SCRIPT open $MAIN"}"#,
            ),
            (
                "custom/ai-detail#$OTHER",
                r#"{"exec": "$SCRIPT detail $OTHER $MAIN $OTHER", "return-type": "json",
                    "interval": 60, "signal": 9, "tooltip": true,
                    "on-click": "$SCRIPT refresh $OTHER", "on-click-right": "$SCRIPT open $OTHER"}"#,
            ),
        ],
        network: Some(msg!(
            "At most every five minutes, and when you click it, it sends Claude Code's login from \
             ~/.claude/.credentials.json to api.anthropic.com and the Codex CLI's login from \
             ~/.codex/auth.json to chatgpt.com, and asks each for your usage. These endpoints are \
             unofficial and may change or stop working at any time."
        )),
    },
    Template {
        id: "claude-usage",
        title: msg!("Claude usage (unofficial)"),
        description: msg!(
            "Unofficial. It uses Claude Code's own login and an undocumented endpoint, which may \
             change or break."
        ),
        group: Group::AgentUsage,
        needs: &["curl", "jq"],
        script: Some(AI_USAGE),
        menu: None,
        module: r#"{"exec": "$SCRIPT show claude", "return-type": "json", "interval": 60,
            "signal": 9, "tooltip": true, "on-click": "$SCRIPT refresh claude",
            "on-click-right": "$SCRIPT open claude"}"#,
        name: Some("custom/ai-usage#claude"),
        parts: &[],
        network: Some(msg!(
            "At most every five minutes, and when you click it, it sends Claude Code's login from \
             ~/.claude/.credentials.json to api.anthropic.com and asks for your usage. This \
             endpoint is unofficial and may change or stop working at any time."
        )),
    },
    Template {
        id: "codex-usage",
        title: msg!("Codex usage (unofficial)"),
        description: msg!(
            "Unofficial. It uses the Codex CLI's own login and an undocumented endpoint, which may \
             change or break."
        ),
        group: Group::AgentUsage,
        needs: &["curl", "jq"],
        script: Some(AI_USAGE),
        menu: None,
        module: r#"{"exec": "$SCRIPT show codex", "return-type": "json", "interval": 60,
            "signal": 9, "tooltip": true, "on-click": "$SCRIPT refresh codex",
            "on-click-right": "$SCRIPT open codex"}"#,
        name: Some("custom/ai-usage#codex"),
        parts: &[],
        network: Some(msg!(
            "At most every five minutes, and when you click it, it sends the Codex CLI's login \
             from ~/.codex/auth.json to chatgpt.com and asks for your usage. This endpoint is \
             unofficial and may change or stop working at any time."
        )),
    },
];

/// Every program a template needs.
pub fn programs() -> impl Iterator<Item = &'static str> {
    TEMPLATES
        .iter()
        .chain([&MAKO_NOTIFICATIONS])
        .flat_map(|template| template.needs.iter().copied())
}

impl Template {
    /// The template as it is for the notification daemon in use: the bell has one for swaync and
    /// one for mako, under the same name, so a bar has one bell.
    pub fn for_daemon(&'static self, daemon: Option<Daemon>) -> &'static Self {
        if self.id == MAKO_NOTIFICATIONS.id && daemon == Some(Daemon::Mako) {
            &MAKO_NOTIFICATIONS
        } else {
            self
        }
    }

    /// The item picker's category of it.
    pub fn category(&self) -> super::catalog::Category {
        use super::catalog::Category;
        match self.id {
            "camera" => Category::Privacy,
            "updates" | "battery-notify" | "system-load" => Category::System,
            "vpn" | "microphone" => Category::NetworkAudio,
            "power" | "notifications" => Category::Basics,
            _ => Category::Custom,
        }
    }

    /// The symbolic icon of its item, from the icon theme.
    pub fn icon(&self) -> &'static str {
        match self.id {
            "microphone" => "audio-input-microphone-symbolic",
            "notifications" => "preferences-system-notifications-symbolic",
            "power" => "system-shutdown-symbolic",
            _ => "utilities-terminal-symbolic",
        }
    }

    /// Whether it may reach the network: the check for updates (`checkupdates` syncs a copy of
    /// the package lists) and the usage modules. What it sends where is [`Template::network`].
    pub fn uses_network(&self) -> bool {
        self.network.is_some()
    }

    /// The name of its item in the lanes: `custom/<id>`, or the one it names.
    pub fn module_name(&self) -> String {
        self.name
            .map_or_else(|| format!("custom/{}", self.id), ToOwned::to_owned)
    }

    /// Whether it asks which agent comes first: the pill of several agents.
    pub fn chooses_main(&self) -> bool {
        !self.parts.is_empty() && self.group == Group::AgentUsage
    }

    /// Where its script goes among `files`, if it has one.
    pub fn script_path(&self, files: &WaybarFiles) -> Option<PathBuf> {
        self.script.map(|(name, _)| files.scripts().join(name))
    }

    /// Where its menu goes among `files`, if it has one: next to the scripts.
    pub fn menu_path(&self, files: &WaybarFiles) -> Option<PathBuf> {
        self.menu.map(|(name, _)| files.scripts().join(name))
    }

    /// Its module definition with the script at its place among `files`.
    pub fn definition(&self, files: &WaybarFiles) -> Map<String, Value> {
        self.definitions(files, AGENTS[0])
            .into_iter()
            .next()
            .map(|(_, definition)| definition)
            .unwrap_or_default()
    }

    /// The definitions it adds, by name, its item's first, with the script at its place among
    /// `files` and `main` as the main agent (one of [`AGENTS`], else the first).
    pub fn definitions(
        &self,
        files: &WaybarFiles,
        main: &str,
    ) -> Vec<(String, Map<String, Value>)> {
        let script = self
            .script_path(files)
            .map(|path| crate::shell::path(&path))
            .unwrap_or_default();
        // Waybar expands it as a shell does words, so it is quoted like a script's.
        let menu = self
            .menu_path(files)
            .map(|path| crate::shell::path(&path))
            .unwrap_or_default();
        let main = AGENTS
            .iter()
            .copied()
            .find(|agent| *agent == main)
            .unwrap_or(AGENTS[0]);
        let other = AGENTS
            .iter()
            .copied()
            .find(|agent| *agent != main)
            .unwrap_or("");
        let fill = |text: &str, script: &str| {
            text.replace("$SCRIPT", script)
                .replace("$MENU", &menu)
                .replace("$PANEL", PANEL_LINE)
                // The lock itself: `loginctl lock-session` only asks for one.
                .replace("$LOCK", &IdleAction::Lock.line())
                .replace("$MAIN", main)
                .replace("$OTHER", other)
        };
        let parse = |json: &str| {
            let mut definition = match serde_json::from_str::<Value>(json) {
                Ok(Value::Object(definition)) => definition,
                _ => Map::new(),
            };
            for value in definition.values_mut() {
                match value {
                    Value::String(text) => *text = fill(text, &script),
                    Value::Array(items) => {
                        for item in items {
                            if let Value::String(text) = item {
                                *text = fill(text, "");
                            }
                        }
                    }
                    Value::Object(entries) => {
                        for entry in entries.values_mut() {
                            if let Value::String(text) = entry {
                                *text = fill(text, "");
                            }
                        }
                    }
                    _ => {}
                }
            }
            definition
        };
        let mut out = vec![(self.module_name(), parse(self.module))];
        for (name, json) in self.parts {
            out.push((fill(name, ""), parse(json)));
        }
        out
    }

    /// What its item shows, for the picker, as far as it can be told without running anything:
    /// a sample of the template, waybar's own text or a format without placeholders.
    pub fn shows(&self, now: super::catalog::Now<'_>) -> Option<String> {
        let name = self.module_name();
        if let Some((text, _)) = sample(&name) {
            return (!text.is_empty()).then_some(text);
        }
        let definition = self.definition(&WaybarFiles {
            dir: PathBuf::new(),
        });
        if !name.starts_with("custom/") {
            return super::catalog::sample(&name, Some(&definition), now);
        }
        let format = definition.get("format")?.as_str()?;
        (!format.contains('{')).then(|| format.to_owned())
    }

    /// The programs it needs that aren't installed.
    pub fn missing(&self) -> Vec<&'static str> {
        self.needs
            .iter()
            .copied()
            .filter(|program| {
                crate::delegate::find_program(program, std::env::var_os("PATH").as_deref())
                    .is_none()
            })
            .collect()
    }

    /// Copies its script (executable) and its menu to `files`. A copy that is there is replaced only while it
    /// is exactly one Sway Things shipped (this version or an older one, by its SHA-256 in
    /// [`SHIPPED`]); one the user changed stays as it is, and so does any other file there.
    ///
    /// # Errors
    ///
    /// [`BarError::Io`] if it can't be read or written.
    ///
    /// # Blocking
    ///
    /// Writes the template's files, each synced to the disk.
    pub fn install(
        &self,
        files: &WaybarFiles,
        _access: &crate::include::WriteAccess,
    ) -> Result<Installed, BarError> {
        let mut done = Installed::NoScript;
        for (file, path, mode) in [
            (self.menu, self.menu_path(files), 0o644),
            (self.script, self.script_path(files), 0o755),
        ] {
            let (Some((name, text)), Some(path)) = (file, path) else {
                continue;
            };
            let installed = install_file(&path, name, text, mode)?;
            // One the user changed is what the page tells of.
            if !matches!(done, Installed::Kept(_)) {
                done = installed;
            }
        }
        Ok(done)
    }
}

/// The SHA-256 of every version of a template's script or menu that Sway Things shipped before this
/// one, by file name. A copy with one of them is replaced by the version of now; the version of
/// now needs no entry. Add the hash of a script here when it changes after a release.
pub const SHIPPED: &[(&str, &str)] = &[];

/// What [`Template::install`] did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Installed {
    /// The template has neither a script nor a menu.
    NoScript,
    /// The script was copied (or a copy of an older version replaced).
    Written,
    /// The same version is there already.
    Unchanged,
    /// A file is there that isn't a version Sway Things shipped (the user changed it, or it is
    /// someone else's): it stays, and the module runs it.
    Kept(PathBuf),
}

/// The SHA-256 of `bytes`, as `sha256sum` prints it.
fn sha256(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(bytes)
        .iter()
        .fold(String::new(), |mut hex, byte| {
            push!(hex, "{byte:02x}");
            hex
        })
}

/// Writes `text` (the script or menu `name`) to `path` with the permissions `mode`, unless a
/// file there isn't a version Sway Things shipped.
///
/// # Blocking
///
/// Writes the script, synced to the disk.
fn install_file(path: &Path, name: &str, text: &str, mode: u32) -> Result<Installed, BarError> {
    use std::os::unix::fs::PermissionsExt as _;
    let io = |error: std::io::Error| BarError::Io(path.to_owned(), error.to_string());
    match std::fs::read(path) {
        Ok(old) if old == text.as_bytes() => return Ok(Installed::Unchanged),
        Ok(old) => {
            let hash = sha256(&old);
            let shipped = SHIPPED
                .iter()
                .any(|(file, shipped)| *file == name && *shipped == hash);
            if !shipped {
                return Ok(Installed::Kept(path.to_owned()));
            }
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => return Err(io(error)),
    }
    crate::atomic::write(path, text).map_err(io)?;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).map_err(io)?;
    Ok(Installed::Written)
}

/// The pictures of the agents for the usage modules that `state` and `modules` show with
/// `lists`: each agent's `icons/<agent>.svg` next to the files of waybar, if it is there, by
/// its `file://` URL. The script shows the agent's name where there is none.
pub fn logos(
    state: &crate::state::State,
    modules: &super::Modules,
    lists: &[Vec<String>],
) -> Vec<(String, String)> {
    let shown = modules.shown(lists);
    let usage = shown.iter().any(|name| {
        let kind = super::kind_of(name);
        matches!(
            kind,
            "custom/ai-usage" | "custom/ai-alert" | "custom/ai-detail"
        )
    });
    let Some(files) = WaybarFiles::of(state).filter(|_| usage) else {
        return Vec::new();
    };
    AGENTS
        .iter()
        .filter_map(|agent| {
            let path = files.dir.join("icons").join(format!("{agent}.svg"));
            let url = crate::paths::file_url(path.to_str()?)?;
            path.is_file().then(|| ((*agent).to_owned(), url))
        })
        .collect()
}

/// The name of agent `id` of the usage modules.
pub fn agent_name(id: &str) -> Option<&'static str> {
    match id {
        "claude" => Some("Claude"),
        "codex" => Some("Codex"),
        _ => None,
    }
}

/// What a module of a template shows on a calm day, for the preview, with its classes: the
/// usage of an agent, nothing for an alert (it shows only near a limit), the stopped timer.
pub fn sample(name: &str) -> Option<(String, Vec<&'static str>)> {
    let (kind, instance) = name.split_once('#').unwrap_or((name, ""));
    let agent = AGENTS.iter().copied().find(|agent| *agent == instance);
    let mark = |agent: &str| agent_name(agent).unwrap_or("");
    match (kind, agent) {
        ("custom/ai-usage", Some(agent)) => {
            Some((format!("{} 󰅐 42%", mark(agent)), vec!["ok", agent]))
        }
        ("custom/ai-alert", Some(agent)) => Some((String::new(), vec!["idle", agent])),
        ("custom/ai-detail", Some(agent)) => {
            Some((format!("{} 󰅐 35%  󰃰 20%", mark(agent)), vec!["ok", agent]))
        }
        ("custom/notifications", None) => Some(("🔔 3".to_owned(), vec!["notification"])),
        ("custom/pomodoro", None) => Some(("󰔛".to_owned(), vec!["idle", "next-work"])),
        _ => None,
    }
}

/// The template that adds item `name`, also as another one (`pulseaudio#microphone-2`).
pub fn of_item(name: &str) -> Option<&'static Template> {
    TEMPLATES.iter().find(|template| {
        name.strip_prefix(template.module_name().as_str())
            .is_some_and(|rest| {
                rest.is_empty()
                    || rest
                        .strip_prefix(['-', '#'])
                        .is_some_and(|number| number.parse::<u32>().is_ok())
            })
    })
}

/// The template with `id`.
pub fn find(id: &str) -> Option<&'static Template> {
    TEMPLATES.iter().find(|template| template.id == id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_name_all_their_values_or_none() {
        // Waybar can't fill in a format with both and shows only the text of the module then.
        let mixes = |format: &str| {
            let starts = |named: bool| {
                format.match_indices('{').any(|(start, _)| {
                    format[start + 1..].starts_with(|char: char| char.is_alphabetic()) == named
                })
            };
            starts(true) && starts(false)
        };
        assert!(mixes("{icon}{}") && mixes("{:%H} {icon}") && !mixes("{icon} {text}"));
        let files = WaybarFiles {
            dir: PathBuf::from("/x"),
        };
        for template in TEMPLATES.iter().chain([&MAKO_NOTIFICATIONS]) {
            for (name, definition) in template.definitions(&files, "") {
                for (key, value) in &definition {
                    if let Some(format) = value.as_str().filter(|_| key.starts_with("format")) {
                        assert!(!mixes(format), "{name}: {key}: {format}");
                    }
                }
            }
        }
    }

    #[test]
    fn templates_are_complete() {
        let files = WaybarFiles {
            dir: PathBuf::from("/x/sway things/waybar"),
        };
        for template in TEMPLATES {
            let definition = template.definition(&files);
            assert!(!definition.is_empty(), "{}", template.id);
            assert!(super::super::is_module_name(&template.module_name()));
            if let Some((name, text)) = template.script {
                assert!(text.starts_with("#!/bin/sh\n"), "{name}");
                assert!(
                    text.lines().take(6).any(|line| line.starts_with(MARKER)),
                    "{name}"
                );
                assert!(
                    text.contains(concat!("SPDX-License-", "Identifier: GPL-3.0-or-later")),
                    "{name}"
                );
                if let Some(exec) = definition.get("exec").and_then(Value::as_str) {
                    assert!(
                        exec.starts_with(&format!("'/x/sway things/waybar/scripts/{name}'")),
                        "{exec}"
                    );
                }
            }
            for value in definition.values() {
                assert!(!value.to_string().contains("$SCRIPT"), "{}", template.id);
            }
            if template.group == Group::AgentUsage {
                assert!(template.script.unwrap().1.contains("UNOFFICIAL"));
                assert!(template.uses_network(), "{}", template.id);
            }
            // Every template that reaches the network says what it sends where, so the page
            // asks before it adds it.
            let text = template.script.map_or("", |(_, text)| text);
            if text.contains("curl") || text.contains("checkupdates") {
                assert!(template.uses_network(), "{}", template.id);
            }
        }
    }

    #[test]
    fn templates_have_their_category_and_agents_their_name() {
        use super::super::catalog::Category;
        for (id, category) in [
            ("camera", Category::Privacy),
            ("updates", Category::System),
            ("vpn", Category::NetworkAudio),
            ("microphone", Category::NetworkAudio),
            ("power", Category::Basics),
            ("notifications", Category::Basics),
            ("pomodoro", Category::Custom),
        ] {
            assert_eq!(find(id).unwrap().category(), category, "{id}");
        }
        assert_eq!(agent_name("claude"), Some("Claude"));
        assert_eq!(agent_name("codex"), Some("Codex"));
        assert_eq!(agent_name("x"), None);
        assert_eq!(
            sample("custom/ai-usage#codex").map(|(text, _)| text),
            Some("Codex 󰅐 42%".to_owned())
        );
    }

    #[test]
    fn the_template_of_an_item_is_found_by_its_name() {
        let id = |name: &str| of_item(name).map(|template| template.id);
        assert_eq!(id("pulseaudio#microphone"), Some("microphone"));
        assert_eq!(id("pulseaudio#microphone-2"), Some("microphone"));
        assert_eq!(id("custom/vpn#3"), Some("vpn"));
        assert_eq!(id("pulseaudio"), None);
        assert_eq!(id("pulseaudio#microphones"), None);
        assert_eq!(id("custom/vpn-home"), None);
    }

    /// What `notifications.sh` prints with `argument`, with stand-ins for the programs it runs in
    /// `dir`, and nothing else of the machine's daemons in reach.
    fn bell(dir: &Path, argument: &str, programs: &[(&str, &str)]) -> String {
        use std::os::unix::fs::PermissionsExt as _;
        for (name, text) in programs {
            let path = dir.join(name);
            std::fs::write(&path, format!("#!/bin/sh\n{text}\n")).unwrap();
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        let script = dir.join("notifications.sh");
        std::fs::write(&script, NOTIFICATIONS.1).unwrap();
        let output = std::process::Command::new("sh")
            .arg(&script)
            .arg(argument)
            .env("PATH", format!("{}:/usr/bin:/bin", dir.display()))
            .output()
            .unwrap();
        String::from_utf8(output.stdout).unwrap()
    }

    #[test]
    fn the_bell_of_swaync_shows_a_number_only_when_there_is_one() {
        let dir = tempfile::tempdir().unwrap();
        let line = |count: u32, state: &str| {
            format!(r#"{{"text": "{count}", "alt": "{state}", "tooltip": "", "class": "{state}"}}"#)
        };
        let client = format!(
            "cat <<'END'\n{}\n{}\n{}\nEND",
            line(0, "none"),
            line(3, "notification"),
            line(10, "dnd-notification")
        );
        let shown: Vec<(String, String)> = bell(
            dir.path(),
            "swaync",
            &[("swaync-client", &client), ("pgrep", "exit 0")],
        )
        .lines()
        .map(|line| {
            let line: Value = serde_json::from_str(line).unwrap();
            let text = |key: &str| line[key].as_str().unwrap().to_owned();
            (text("text"), text("alt"))
        })
        .collect();
        let expected = [
            ("", "none"),
            (" 3", "notification"),
            (" 10", "dnd-notification"),
        ];
        assert_eq!(
            shown,
            expected.map(|(text, alt)| (text.to_owned(), alt.to_owned()))
        );
    }

    #[test]
    fn the_bell_of_mako_counts_and_knows_do_not_disturb() {
        let shown = |modes: &str, list: &str| -> (String, String) {
            let dir = tempfile::tempdir().unwrap();
            let makoctl = format!(
                "case $1 in\nmode) printf '%s\\n' {modes} ;;\nlist) cat <<'END'\n{list}END\n;;\nesac"
            );
            let line = bell(dir.path(), "mako", &[("makoctl", &makoctl)]);
            let line: Value = serde_json::from_str(&line).unwrap();
            assert_eq!(line["alt"], line["class"]);
            let text = |key: &str| line[key].as_str().unwrap().to_owned();
            (text("text"), text("alt"))
        };
        let pair = |text: &str, alt: &str| (text.to_owned(), alt.to_owned());
        let two = "Notification 7: Mail\n  App name: Mail\nNotification 8: Call\n";
        assert_eq!(shown("default", ""), pair("", "none"));
        assert_eq!(shown("default", two), pair(" 2", "notification"));
        assert_eq!(
            shown("default do-not-disturb", two),
            pair(" 2", "dnd-notification")
        );
        assert_eq!(shown("default do-not-disturb", ""), pair("", "dnd-none"));
        // Another mode with a similar name isn't Do Not Disturb.
        assert_eq!(shown("do-not-disturb-work", ""), pair("", "none"));
        // Without mako nothing shows, unless swaync runs in its place.
        let dir = tempfile::tempdir().unwrap();
        let mut programs = [("makoctl", "exit 1"), ("swaync-client", "exit 1")];
        assert_eq!(bell(dir.path(), "mako", &programs), "");
        programs[1].1 = "case $2 in -c) echo 2 ;; -D) echo true ;; esac";
        let line: Value = serde_json::from_str(&bell(dir.path(), "mako", &programs)).unwrap();
        assert_eq!(
            (&line["text"], &line["alt"]),
            (&" 2".into(), &"dnd-notification".into())
        );
        // And the other way round.
        let programs = [
            ("makoctl", "[ \"$1\" = mode ] && echo default"),
            ("pgrep", "exit 1"),
            ("swaync-client", "exit 1"),
        ];
        let line: Value = serde_json::from_str(&bell(dir.path(), "swaync", &programs)).unwrap();
        assert_eq!(line["alt"], "none");
    }

    #[test]
    fn a_click_on_the_bell_of_mako_switches_do_not_disturb_and_redraws_the_bar() {
        let dir = tempfile::tempdir().unwrap();
        let log = dir.path().join("log");
        let note = format!("echo \"${{0##*/}} $*\" >> '{}'", log.display());
        bell(
            dir.path(),
            "toggle",
            &[("makoctl", &note), ("pkill", &note)],
        );
        assert_eq!(
            std::fs::read_to_string(&log).unwrap(),
            "makoctl mode -t do-not-disturb\npkill -RTMIN+8 -x waybar\n"
        );
    }

    #[test]
    fn the_bell_is_for_the_daemon_in_use() {
        let bell = find("notifications").unwrap();
        let files = WaybarFiles {
            dir: PathBuf::from("/w"),
        };
        for (daemon, exec, needs) in [
            (Some(Daemon::Mako), "mako", "makoctl"),
            (Some(Daemon::Swaync), "swaync", "swaync-client"),
            (None, "swaync", "swaync-client"),
        ] {
            let template = bell.for_daemon(daemon);
            assert_eq!(template.module_name(), "custom/notifications");
            assert_eq!(template.needs, [needs]);
            assert_eq!(
                template.definition(&files)["exec"],
                format!("/w/scripts/notifications.sh {exec}")
            );
            assert!(programs().any(|program| program == needs));
        }
        // The others are the same for every daemon.
        let vpn = find("vpn").unwrap();
        assert_eq!(vpn.for_daemon(Some(Daemon::Mako)), vpn);
    }

    #[test]
    fn every_entry_of_the_power_menu_runs_one_command() {
        let files = WaybarFiles {
            dir: PathBuf::from("/x/sway things/waybar"),
        };
        let power = find("power").unwrap();
        let definition = power.definition(&files);
        assert_eq!(
            definition["menu-file"],
            "'/x/sway things/waybar/scripts/power-menu.xml'"
        );
        let (_, menu) = power.menu.unwrap();
        assert!(menu.contains(MARKER));
        assert!(menu.contains(concat!("SPDX-License-", "Identifier: GPL-3.0-or-later")));
        let document = roxmltree::Document::parse(menu).unwrap();
        let mut entries: Vec<&str> = document
            .descendants()
            .filter(|node| node.attribute("class") == Some("GtkMenuItem"))
            .filter_map(|node| node.attribute("id"))
            .collect();
        entries.sort_unstable();
        let actions = definition["menu-actions"].as_object().unwrap();
        let mut ids: Vec<&str> = actions.keys().map(String::as_str).collect();
        ids.sort_unstable();
        assert_eq!(ids, entries);
        // Words only: nothing for a shell to read.
        assert_eq!(actions["lock"], IdleAction::Lock.line());
        for command in actions.values() {
            let command = command.as_str().unwrap();
            assert!(
                command
                    .chars()
                    .all(|char| char.is_ascii_lowercase() || " -".contains(char)),
                "{command}"
            );
        }
    }

    #[test]
    fn no_template_only_asks_for_a_lock() {
        // logind's lock is a signal: without a program that listens, the screen stays open.
        for template in TEMPLATES {
            let texts = [Some(template.module), template.script.map(|(_, text)| text)];
            for text in texts
                .into_iter()
                .flatten()
                .chain(template.parts.iter().map(|part| part.1))
            {
                assert!(!text.contains("lock-session"), "{}", template.id);
            }
        }
    }

    #[test]
    fn a_template_shows_what_is_known_without_running_it() {
        let shows = |id: &str| {
            find(id)
                .unwrap()
                .shows(&super::super::catalog::tests::at(0, 0, 0))
        };
        assert!(shows("microphone").unwrap().starts_with("64%"));
        assert_eq!(shows("power").as_deref(), Some("⏻"));
        assert!(shows("pomodoro").is_some());
        // Only its script knows.
        assert_eq!(shows("updates"), None);
        assert_eq!(shows("ai-usage"), None);
    }

    #[test]
    fn the_microphone_never_changes_the_output() {
        let files = WaybarFiles {
            dir: PathBuf::from("/w"),
        };
        let definition = find("microphone").unwrap().definition(&files);
        assert_eq!(
            definition["format"],
            super::super::catalog::MICROPHONE_FORMAT
        );
        // Without them waybar scrolls the volume of the output.
        for key in ["on-click", "on-scroll-up", "on-scroll-down"] {
            let command = definition[key].as_str().unwrap();
            assert!(command.contains("@DEFAULT_AUDIO_SOURCE@"), "{command}");
        }
        assert!(
            super::super::catalog::sample(
                "pulseaudio#microphone",
                Some(&definition),
                &super::super::catalog::tests::at(0, 0, 0)
            )
            .unwrap()
            .starts_with("64%")
        );
    }

    #[test]
    fn the_agents_pill_is_a_drawer_of_the_main_agent_and_the_others() {
        let files = WaybarFiles {
            dir: PathBuf::from("/w"),
        };
        let pill = find("ai-usage").unwrap();
        assert!(pill.chooses_main());
        assert!(pill.uses_network());
        let definitions = pill.definitions(&files, "codex");
        let names: Vec<&str> = definitions.iter().map(|(name, _)| name.as_str()).collect();
        assert_eq!(
            names,
            [
                "group/ai-usage",
                "group/ai-usage-head",
                "custom/ai-usage#codex",
                "custom/ai-alert#claude",
                "custom/ai-detail#codex",
                "custom/ai-detail#claude",
            ]
        );
        let (_, group) = &definitions[0];
        assert_eq!(
            group["modules"],
            serde_json::json!([
                "group/ai-usage-head",
                "custom/ai-detail#claude",
                "custom/ai-detail#codex"
            ])
        );
        assert_eq!(
            super::super::groups::drawer(group).map(|drawer| drawer.to_left),
            Some(true)
        );
        let (_, head) = &definitions[2];
        assert_eq!(head["exec"], "/w/scripts/ai-usage.sh head codex claude");
        assert_eq!(head["on-click"], "/w/scripts/ai-usage.sh refresh codex");
        assert_eq!(head["signal"], 9);
        // An unknown agent is the first one.
        assert_eq!(pill.definitions(&files, "x")[2].0, "custom/ai-usage#claude");
        // Every template that adds several modules adds a group that names them all.
        for template in TEMPLATES
            .iter()
            .filter(|template| !template.parts.is_empty())
        {
            let definitions = template.definitions(&files, "claude");
            let shown = {
                let mut modules = super::super::Modules::default();
                for (name, definition) in &definitions {
                    modules.set(name, definition.clone());
                }
                modules.shown(&[vec![template.module_name()]])
            };
            for (name, _) in &definitions {
                assert!(shown.contains(name), "{name}");
            }
        }
        assert_eq!(
            sample("custom/ai-alert#codex"),
            Some((String::new(), vec!["idle", "codex"]))
        );
    }

    #[test]
    fn scripts_are_installed_but_never_over_a_file_of_the_user() {
        use std::os::unix::fs::PermissionsExt as _;
        let dir = tempfile::tempdir().unwrap();
        let files = WaybarFiles::in_config_dir(dir.path());
        let access = crate::include::WriteAccess::for_tests();
        let pomodoro = find("pomodoro").unwrap();
        assert_eq!(pomodoro.install(&files, &access), Ok(Installed::Written));
        assert_eq!(pomodoro.install(&files, &access), Ok(Installed::Unchanged));
        let path = pomodoro.script_path(&files).unwrap();
        assert_eq!(
            std::fs::metadata(&path).unwrap().permissions().mode() & 0o777,
            0o755
        );
        // An edited copy keeps the template's line, and still stays as it is.
        let (_, text) = pomodoro.script.unwrap();
        let edited = text.replace("work=25", "work=50");
        std::fs::write(&path, &edited).unwrap();
        assert_eq!(
            pomodoro.install(&files, &access),
            Ok(Installed::Kept(path.clone()))
        );
        assert_eq!(std::fs::read_to_string(&path).unwrap(), edited);
        std::fs::write(&path, "#!/bin/sh\necho mine\n").unwrap();
        assert_eq!(
            pomodoro.install(&files, &access),
            Ok(Installed::Kept(path.clone()))
        );
        assert_eq!(
            find("microphone").unwrap().install(&files, &access),
            Ok(Installed::NoScript)
        );
        // A menu is only read, and an edited one stays as well.
        let power = find("power").unwrap();
        assert_eq!(power.install(&files, &access), Ok(Installed::Written));
        let menu = power.menu_path(&files).unwrap();
        assert_eq!(
            std::fs::metadata(&menu).unwrap().permissions().mode() & 0o777,
            0o644
        );
        std::fs::write(&menu, "<interface/>").unwrap();
        assert_eq!(
            power.install(&files, &access),
            Ok(Installed::Kept(menu.clone()))
        );
        assert_eq!(
            sha256(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }
}
