// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The notification daemon's part of applying: our files for mako and swaync are written from
//! the stored settings before the generated files, the daemon that runs reads them again, and a
//! daemon chosen to start with sway starts now if none runs. It keeps what changed since its
//! files were last written, and what went wrong, to tell once.

use super::files::{Files, Inclusion};
use super::starts;
use super::{Daemon, Notifications, Server, Stored, mako, swaync};
use crate::i18n::Text;
use crate::live::Live;
use crate::msg;
use crate::registry::notifications::START;
use crate::registry::{Setting, Value};

/// The notification daemon's state between changes: where its files go, what changed since they
/// were written, and a problem to tell once.
#[derive(Debug, Clone, Default)]
pub struct Session {
    /// Where the files for the notification daemons go, and the bus to reach the daemon on;
    /// `None` (an applier made for tests) writes nothing and asks nothing on the bus.
    daemon: Option<DaemonFiles>,
    /// What changed since the files were last written.
    changes: Changes,
    /// What went wrong, to tell the user once.
    problem: Option<Text>,
}

/// What changed for the notification daemon since its files were last written.
#[derive(Debug, Clone, Copy, Default)]
struct Changes {
    /// The daemon chosen to start with sway.
    start: bool,
    /// A setting its files hold: one of the Notifications page, or a window color it may
    /// follow.
    settings: bool,
}

/// Where the files for the notification daemons go, and the bus to reach the daemon on.
#[derive(Debug, Clone)]
struct DaemonFiles {
    files: Files,
    bus: Option<Notifications>,
}

impl Session {
    /// The session of this user: the files in their usual places and the session bus. Without
    /// a home directory nothing is written.
    pub async fn open() -> Self {
        let mut session = Self::default();
        if let Some(files) = Files::from_env() {
            let bus = Notifications::session().await.ok();
            session.set_files(files, bus);
        }
        session
    }

    /// Writes the files for the notification daemons to `files` from now on, and reaches the
    /// daemon on `bus`. A session made for tests writes none until told.
    pub fn set_files(&mut self, files: Files, bus: Option<Notifications>) {
        self.daemon = Some(DaemonFiles { files, bus });
    }

    /// The files for the notification daemons, if they are written.
    pub fn files(&self) -> Option<&Files> {
        self.daemon.as_ref().map(|daemon| &daemon.files)
    }

    /// The session bus the notification daemon is reached on, if any.
    pub fn bus(&self) -> Option<&Notifications> {
        self.daemon.as_ref().and_then(|daemon| daemon.bus.as_ref())
    }

    /// What went wrong with the files of the notification daemon since last asked.
    pub fn take_problem(&mut self) -> Option<Text> {
        self.problem.take()
    }

    /// Notes that `setting` changed: the daemon chosen to start, or a setting its files hold.
    pub fn touched(&mut self, setting: &Setting) {
        if setting.key() == START {
            self.changes.start = true;
        }
        if setting.key().starts_with("notifications.")
            || setting.key().starts_with("windows.focused.")
        {
            self.changes.settings = true;
        }
    }

    /// Has our files for mako and swaync say what is stored, when a setting of the page (or the
    /// window colors it follows) changed, or the daemon chosen on the page lacks them: swaync
    /// falls back to the user's own config when the file it was started with is missing, and
    /// mako rejects its whole config over an include it can't find. mako's file is written while
    /// mako is installed or has a config; the user's mako config is only created for a mako
    /// chosen on the page, and never where mako runs with a config of its own (`-c`) or a
    /// system-wide one exists. When a file changed, the daemon that runs reads its config again.
    /// Best effort: a problem is kept for [`Session::take_problem`].
    pub async fn keep_files(&mut self, live: &mut Live<'_>) {
        let Some(daemon) = self.daemon.clone() else {
            return;
        };
        let Changes {
            settings: touched,
            start,
        } = std::mem::take(&mut self.changes);
        let chosen = chosen(live.state);
        let files = &daemon.files;
        let mako_wanted = touched
            || (chosen == Some(Daemon::Mako) && !files.mako_ours.is_file())
            || (files.mako_inclusion() == Inclusion::Included && !files.mako_ours.is_file());
        let swaync_wanted = touched
            || (chosen == Some(Daemon::Swaync)
                && !(files.swaync_config.is_file() && files.swaync_style.is_file()));
        if !(mako_wanted || swaync_wanted || start) {
            return;
        }
        let mut problem = None;
        let server = match &daemon.bus {
            Some(bus) => bus.server().await.unwrap_or_else(|error| {
                problem = Some(error.text());
                None
            }),
            None => None,
        };
        // A mako started with `-c` reads that config.
        let files = match server
            .as_ref()
            .filter(|server| server.daemon == Daemon::Mako)
            .and_then(|server| server.pid)
            .and_then(starts::config_arg)
        {
            Some(config) => files.clone().with_mako_config(config),
            None => files.clone(),
        };
        let stored = Stored::new(live.state);
        let mut written = false;
        let makes_mako =
            Daemon::Mako.installed() || files.mako_config.exists() || chosen == Some(Daemon::Mako);
        if mako_wanted && makes_mako {
            let create = chosen == Some(Daemon::Mako);
            let (writer, text) = (files.clone(), mako::generate(&stored));
            match blocking::unblock(move || writer.write_mako(&text, create)).await {
                Ok(changed) => written |= changed,
                Err(error) => problem = Some(error.text()),
            }
        }
        if swaync_wanted && (Daemon::Swaync.installed() || files.swaync_config.exists()) {
            let gtk = match &server {
                Some(server) if server.daemon == Daemon::Swaync => {
                    swaync::Gtk::of_version(&server.version)
                }
                // Asks `swaync --version` the first time: off the executor.
                _ => blocking::unblock(swaync::Gtk::installed).await,
            };
            let texts = swaync::texts(&stored, swaync::default_config(), gtk);
            let writer = files.clone();
            match blocking::unblock(move || writer.write_swaync(&texts)).await {
                Ok(changed) => written |= changed,
                Err(error) => problem = Some(error.text()),
            }
        }
        if let (Some(bus), Some(server), true) = (&daemon.bus, &server, written)
            && let Err(error) = bus.reload(server).await
        {
            problem = Some(error.text());
        }
        if let (Some(bus), true) = (&daemon.bus, start)
            && let Some(refused) = switch_daemon(live, bus, server.as_ref(), chosen).await
        {
            problem = Some(refused);
        }
        self.problem = problem;
    }
}

/// Has sway start the daemon `chosen` on the page at once (the line in our include only runs
/// when sway starts or reloads), if none runs. A daemon that runs and isn't the one chosen is
/// ended first only if our hook started it ([`super::started_by_us`]); one the user started (a
/// line of their config, a systemd unit, D-Bus activation) is left alone, and the returned text
/// says how to switch.
async fn switch_daemon(
    live: &mut Live<'_>,
    bus: &Notifications,
    running: Option<&Server>,
    chosen: Option<Daemon>,
) -> Option<Text> {
    let chosen = chosen?;
    if let Some(running) = running {
        if running.daemon == chosen {
            return None;
        }
        let ours = running.pid.filter(|pid| super::started_by_us(*pid));
        let Some(pid) = ours else {
            let name = match running.daemon {
                Daemon::Other => running.name.clone(),
                daemon => daemon.title().to_owned(),
            };
            return Some(
                Text::new(msg!(
                    "{running} runs and wasn't started by Sway Things, so it is left alone. Quit \
                     it and remove what starts it, a line of your sway config or a systemd unit. \
                     Then {chosen} starts with the next login."
                ))
                .arg("running", name)
                .arg("chosen", chosen.title()),
            );
        };
        blocking::unblock(move || crate::session::process::signal(&[pid], "TERM")).await;
        // It gives up the name as it ends.
        for _ in 0..30 {
            if matches!(bus.server().await, Ok(None)) {
                break;
            }
            async_io::Timer::after(std::time::Duration::from_millis(100)).await;
        }
    }
    // Nothing starts it before sway reloads: the page says why none runs.
    if let Some(client) = live.client.as_deref_mut()
        && let Err(error) = client.run(&super::start_now()).await
    {
        return Some(error.text());
    }
    None
}

/// The daemon chosen on the page to start with sway.
fn chosen(state: &crate::state::State) -> Option<Daemon> {
    match state.get(START, None) {
        Some(Value::Choice(program)) => Daemon::from_program(program),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use async_io::block_on;

    use super::Session;
    use crate::live::{Live, Waiting};
    use crate::notifications::files::Files;
    use crate::paths::Paths;
    use crate::registry::notifications::{POSITION, START, swaync::TIMEOUT};
    use crate::registry::{Registry, Value};
    use crate::state::State;

    /// Settings in `dir`, and the daemon's files under `dir/home`, written to by `session`.
    fn setup(dir: &std::path::Path) -> (State, Files, Session) {
        fs::write(dir.join("settings.toml"), "version = 1\n").unwrap();
        let state = State::load(Registry::builtin(), Paths::new(dir, dir, "host").unwrap());
        let home = dir.join("home");
        let files = Files::new(Some(home.clone()), &home.join(".config"));
        let mut session = Session::default();
        session.set_files(files.clone(), None);
        (state, files, session)
    }

    /// Stores `value` for `key` and tells `session`, as the applier does.
    fn change(state: &mut State, session: &mut Session, key: &str, value: Value) {
        state.set(key, None, value, None).unwrap();
        session.touched(Registry::builtin().get(key).unwrap());
    }

    /// [`Session::keep_files`] on a `Live` without a session of sway.
    fn keep(state: &mut State, session: &mut Session) {
        let mut waiting = Waiting::default();
        let mut live = Live {
            client: None,
            state,
            waiting: &mut waiting,
            pending: None,
            // The daemon's part reads nothing of sway's files.
            generated: std::path::Path::new("/nonexistent"),
        };
        block_on(session.keep_files(&mut live));
    }

    #[test]
    fn the_files_of_the_notification_daemons_follow_the_settings() {
        let dir = tempfile::tempdir().unwrap();
        let (mut state, files, mut session) = setup(dir.path());
        // mako has a config and swaync our (empty) file, so both are written whatever is
        // installed.
        fs::create_dir_all(files.mako_config.parent().unwrap()).unwrap();
        fs::write(&files.mako_config, "font=x\n").unwrap();
        fs::create_dir_all(files.swaync_config.parent().unwrap()).unwrap();
        fs::write(&files.swaync_config, "").unwrap();
        change(
            &mut state,
            &mut session,
            POSITION,
            Value::Choice("bottom-left".to_owned()),
        );
        change(&mut state, &mut session, TIMEOUT, Value::Integer(3));
        keep(&mut state, &mut session);
        assert!(session.take_problem().is_none());
        let mako = fs::read_to_string(&files.mako_ours).unwrap();
        assert!(mako.contains("\nanchor=bottom-left\n"), "{mako}");
        let swaync = fs::read_to_string(&files.swaync_config).unwrap();
        assert!(swaync.contains("\"timeout\": 3"), "{swaync}");
        assert!(swaync.contains("\"positionX\": \"left\""), "{swaync}");
        assert!(files.swaync_style.is_file());
        // The user's mako config stays as it was.
        assert_eq!(fs::read_to_string(&files.mako_config).unwrap(), "font=x\n");
        // A file in our place that isn't ours is reported, not written, and told once.
        fs::write(&files.mako_ours, "width=9\n").unwrap();
        change(
            &mut state,
            &mut session,
            POSITION,
            Value::Choice("top-left".to_owned()),
        );
        keep(&mut state, &mut session);
        assert!(session.take_problem().is_some());
        assert!(session.take_problem().is_none());
        assert_eq!(fs::read_to_string(&files.mako_ours).unwrap(), "width=9\n");
    }

    #[test]
    fn the_daemon_files_are_left_alone_until_the_page_asks_for_them() {
        let dir = tempfile::tempdir().unwrap();
        let (mut state, files, mut session) = setup(dir.path());
        // Another page's setting writes nothing for a notification daemon.
        change(
            &mut state,
            &mut session,
            "windows.gaps.inner",
            Value::Integer(4),
        );
        keep(&mut state, &mut session);
        assert!(!files.mako_ours.exists());
        assert!(!files.mako_config.exists());
        // A setting of the page writes ours while mako is installed, but creates no mako config
        // of the user's.
        change(
            &mut state,
            &mut session,
            POSITION,
            Value::Choice("top-left".to_owned()),
        );
        keep(&mut state, &mut session);
        assert!(!files.mako_config.exists());
        // Choosing mako creates it, with the include line only.
        change(
            &mut state,
            &mut session,
            START,
            Value::Choice("mako".to_owned()),
        );
        keep(&mut state, &mut session);
        let config = fs::read_to_string(&files.mako_config).unwrap();
        assert!(
            config.ends_with("include=~/.config/mako/sway-things\n"),
            "{config}"
        );
    }
}
