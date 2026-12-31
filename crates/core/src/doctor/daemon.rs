// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The notification daemon in the checkup: none runs and nothing starts one, two are started,
//! mako's config without our include, swaync without our files.

use super::{Checkup, Code, Finding, Severity};
use crate::generate::Validate;
use crate::i18n::Text;
use crate::msg;
use crate::notifications::files::{Files, Inclusion};
use crate::notifications::handover::{self, Handover};
use crate::notifications::starts::{self, Origin, StartLine};
use crate::notifications::{Daemon, Notifications, Server, mako};
use crate::registry::Value;
use crate::registry::notifications::START;

/// What the checkup knows of the notification daemon: what the session bus says and what is
/// installed.
#[derive(Debug, Clone)]
pub struct DaemonLook {
    /// The files for the daemons.
    pub files: Files,
    /// The daemon that owns `org.freedesktop.Notifications`, if one does.
    pub server: Option<Server>,
    /// Why a daemon that runs couldn't be asked: it hangs, say.
    pub silent: Option<Text>,
    /// The daemons installed, of mako, swaync and dunst.
    pub installed: Vec<Daemon>,
    /// The daemons the bus starts on demand ([`starts::activatable`]).
    pub activatable: Vec<Daemon>,
    /// The config the running daemon was given with `-c` ([`starts::config_arg`]).
    pub running_config: Option<std::path::PathBuf>,
    /// Whether systemd has swaync's unit ([`handover::has_unit`]), asked while swaync runs.
    pub swaync_unit: bool,
}

impl DaemonLook {
    /// What this user's session has: the daemon that runs on the session bus (asked without
    /// starting one), the files for it and the daemons installed. `None` without a session bus
    /// (at a TTY), where no daemon could run, or without a home directory.
    pub async fn for_user() -> Option<Self> {
        let files = Files::from_env()?;
        let bus = Notifications::session().await.ok()?;
        let (server, silent) = match bus.server().await {
            Ok(server) => (server, None),
            Err(error) => (None, Some(error.text())),
        };
        let pid = server.as_ref().and_then(|server| server.pid);
        // They read the bus's service files, `/proc` and the directories of `$PATH`: on the
        // blocking pool.
        let (activatable, running_config, installed) = blocking::unblock(move || {
            (
                starts::activatable(),
                pid.and_then(starts::config_arg),
                Daemon::KNOWN
                    .into_iter()
                    .filter(|daemon| daemon.installed())
                    .collect(),
            )
        })
        .await;
        let swaync = server
            .as_ref()
            .is_some_and(|server| server.daemon == Daemon::Swaync);
        let swaync_unit = swaync && handover::has_unit().await;
        Some(Self {
            files,
            server,
            silent,
            installed,
            activatable,
            running_config,
            swaync_unit,
        })
    }
}

/// The finding for a daemon that has the name but doesn't answer, for the reason `why`.
fn silent(why: &Text) -> Finding {
    Finding::new(
        Code::NotificationDaemon,
        Severity::Warning,
        Text::new(msg!("Notifications may not show: {reason}.")).text("reason", why.clone()),
    )
    .with_hint(msg!("Log out and back in to start it again."))
}

impl<V: Validate> Checkup<'_, V> {
    /// The findings about the notification daemon.
    pub(super) fn notification_daemon(&self, findings: &mut Vec<Finding>) {
        let Some(look) = &self.notifications else {
            return;
        };
        if let Some(why) = &look.silent {
            findings.push(silent(why));
            return;
        }
        let chosen = match self.state.get(START, None) {
            Some(Value::Choice(program)) => Daemon::from_program(program),
            _ => None,
        };
        let lines = starts::start_lines(self.status.config(), self.locations.directory(), chosen);
        let mut started: Vec<Daemon> = lines.iter().map(|line| line.daemon).collect();
        started.extend(chosen);
        started.sort_by_key(|daemon| daemon.program());
        started.dedup();
        match &look.server {
            Some(server) => {
                let origin = match starts::origin(server.daemon, server.pid, &lines) {
                    Origin::Line(line) => Text::new(msg!("started by {file}:{line}"))
                        .arg("file", line.file.display())
                        .arg("line", line.line),
                    Origin::Unit(unit) => {
                        Text::new(msg!("started as the systemd unit {unit}")).arg("unit", unit)
                    }
                    Origin::Elsewhere => msg!("started by D-Bus activation or a program").into(),
                };
                let name = match server.daemon {
                    Daemon::Other => server.name.clone(),
                    daemon => daemon.title().to_owned(),
                };
                findings.push(Finding::new(
                    Code::NotificationDaemon,
                    Severity::Ok,
                    Text::new(msg!("{daemon} shows the notifications, {origin}."))
                        .arg("daemon", name)
                        .text("origin", origin),
                ));
            }
            None if started.is_empty() && !look.activatable.is_empty() => {
                let names: Vec<&str> = look
                    .activatable
                    .iter()
                    .map(|daemon| daemon.title())
                    .collect();
                findings.push(Finding::new(
                    Code::NotificationDaemon,
                    Severity::Ok,
                    Text::new(msg!(
                        "No notification daemon runs yet. The bus starts {daemons} with the first \
                         notification."
                    ))
                    .arg("daemons", names.join(", ")),
                ));
            }
            None if started.is_empty() => findings.push(
                Finding::new(
                    Code::NoNotificationDaemon,
                    Severity::Warning,
                    msg!("No notification daemon runs, and your sway config starts none."),
                )
                .with_hint(msg!(
                    "Choose one under “Start with sway” on the Notifications page, or add a line \
                     like this to your sway config:"
                ))
                .with_line("exec mako"),
            ),
            None => {}
        }
        if started.len() > 1 {
            let names: Vec<&str> = started.iter().map(|daemon| daemon.title()).collect();
            findings.push(
                Finding::new(
                    Code::TwoNotificationDaemons,
                    Severity::Warning,
                    Text::new(msg!(
                        "{daemons} are all started, but only the first to start shows \
                         notifications."
                    ))
                    .arg("daemons", names.join(", ")),
                )
                .with_details(
                    lines
                        .iter()
                        .map(|line| {
                            Text::new(msg!("{file}:{line}: {text}"))
                                .arg("file", line.file.display())
                                .arg("line", line.line)
                                .arg("text", &line.text)
                        })
                        .collect(),
                )
                .with_hint(msg!("Remove the lines of all but one.")),
            );
        }
        let running = look.server.as_ref().map(|server| server.daemon);
        self.mako_include(look, running, chosen, findings);
        self.swaync_handover(look, running, &lines, findings);
        self.swaync_own_config(look, running, chosen, findings);
    }

    /// Whether a setting of the page whose key starts with `prefix` is stored.
    fn stores(&self, prefix: &str) -> bool {
        self.state
            .entries()
            .iter()
            .any(|entry| entry.setting.key().starts_with(prefix))
    }

    /// mako's config without our include (or with it where mako refuses it), while mako is
    /// chosen on the page or something is set for it. A mako started with `-c` reads that
    /// config.
    fn mako_include(
        &self,
        look: &DaemonLook,
        running: Option<Daemon>,
        chosen: Option<Daemon>,
        findings: &mut Vec<Finding>,
    ) {
        if chosen != Some(Daemon::Mako) && !self.stores("notifications.mako.") {
            return;
        }
        let files = match (&look.running_config, running) {
            (Some(config), Some(Daemon::Mako)) => {
                look.files.clone().with_mako_config(config.clone())
            }
            _ => look.files.clone(),
        };
        let inclusion = files.mako_inclusion();
        let reported = matches!(
            inclusion,
            Inclusion::Missing | Inclusion::InSection | Inclusion::Malformed
        ) || (inclusion == Inclusion::NoConfig && !files.may_create_mako_config());
        if !reported {
            return;
        }
        let own_dnd = std::fs::read_to_string(&files.mako_config)
            .is_ok_and(|text| mako::has_dnd_section(&text));
        let message = if inclusion == Inclusion::Malformed {
            Text::new(msg!(
                "{file} names the file of Sway Things in a way mako refuses, and with it the whole \
                 config. Write it without blanks around =, and with a path that starts with / or \
                 ~/."
            ))
        } else if inclusion == Inclusion::NoConfig {
            Text::new(msg!(
                "{file} doesn't exist, and mako runs with a config of its own or there is a \
                 system-wide one, so none is created. What is set on the Notifications page \
                 doesn't reach mako."
            ))
        } else if inclusion == Inclusion::InSection {
            Text::new(msg!(
                "{file} includes the file of Sway Things after a [section], where mako refuses it \
                 and with it the whole config."
            ))
        } else if own_dnd {
            Text::new(msg!(
                "{file} doesn't include the file of Sway Things, so what is set on the \
                 Notifications page doesn't reach mako."
            ))
        } else {
            Text::new(msg!(
                "{file} doesn't include the file of Sway Things, so neither Do Not Disturb nor \
                 what is set on the Notifications page reaches mako."
            ))
        };
        findings.push(
            Finding::new(
                Code::MakoIncludeMissing,
                Severity::Warning,
                message.arg("file", files.mako_config.display()),
            )
            .in_file(&files.mako_config)
            .with_hint(msg!(
                "Add this line to it, after your own options and before the first [section], then \
                 run the command:"
            ))
            .with_line(files.mako_include_line())
            .with_command(mako::RELOAD),
        );
    }

    /// Whether the running swaync reads our config: it was given ours with `-c`.
    fn swaync_runs_ours(look: &DaemonLook) -> bool {
        let canonical = |path: &std::path::Path| std::fs::canonicalize(path).ok();
        look.running_config.as_deref().is_some_and(|config| {
            config == look.files.swaync_config
                || canonical(config)
                    .is_some_and(|config| canonical(&look.files.swaync_config) == Some(config))
        })
    }

    /// swaync that runs without our files while something is set for it (choosing it to start
    /// with sway alone doesn't count).
    fn swaync_handover(
        &self,
        look: &DaemonLook,
        running: Option<Daemon>,
        lines: &[StartLine],
        findings: &mut Vec<Finding>,
    ) {
        if running != Some(Daemon::Swaync) || Self::swaync_runs_ours(look) {
            return;
        }
        let stored = self.state.entries().iter().any(|entry| {
            let key = entry.setting.key();
            key.starts_with("notifications.") && key != START && entry.setting.sway().is_none()
        });
        if !stored {
            return;
        }
        let pid = look.server.as_ref().and_then(|server| server.pid);
        let way = Handover::of(&look.files, pid, lines, look.swaync_unit);
        let mut hint = Vec::new();
        for (line, _) in &way.lines {
            hint.push(
                Text::new(msg!(
                    "{place} starts swaync. Write the first line below there instead."
                ))
                .arg("place", format!("{}:{}", line.file.display(), line.line)),
            );
        }
        hint.push(if way.unit.is_some() {
            Text::new(msg!(
                "systemd starts swaync too, whenever a program asks for it. Open a drop-in for its \
                 service with the first command, write the lines from [Service] on into it, then \
                 run the second command:"
            ))
        } else {
            Text::new(msg!(
                "This command restarts swaync with the files of Sway Things:"
            ))
        });
        let mut finding = Finding::new(
            Code::SwayncNotHandedOver,
            Severity::Warning,
            msg!(
                "swaync runs with its own config, so what is set on the Notifications page \
                     doesn't reach it."
            ),
        )
        .with_hint(Text::join(hint, "\n"));
        for (_, line) in way.lines {
            finding = finding.with_line(line);
        }
        if let Some(unit) = way.unit {
            finding = finding.with_command(unit.edit).with_line(unit.lines);
        }
        findings.push(finding.with_command(way.restart));
    }

    /// swaync on our config while the user has a swaync config of their own that was never
    /// imported: their look and widgets aren't in effect.
    fn swaync_own_config(
        &self,
        look: &DaemonLook,
        running: Option<Daemon>,
        chosen: Option<Daemon>,
        findings: &mut Vec<Finding>,
    ) {
        let ours = (running == Some(Daemon::Swaync) && Self::swaync_runs_ours(look))
            || (running.is_none() && chosen == Some(Daemon::Swaync));
        let files = &look.files;
        if !ours || !files.swaync_user_config.is_file() || self.stores("notifications.swaync.") {
            return;
        }
        findings.push(
            Finding::new(
                Code::SwayncOwnConfigUnused,
                Severity::Warning,
                Text::new(msg!(
                    "swaync runs with the config of Sway Things, so your own {file} isn't in \
                     effect."
                ))
                .arg("file", files.shown(&files.swaync_user_config)),
            )
            .in_file(&files.swaync_user_config)
            .with_hint(msg!(
                "Import it as a starting point with “Import My swaync Config” on the Notifications \
                 page, or with this command:"
            ))
            .with_command("sway-things notifications import-swaync"),
        );
    }
}
