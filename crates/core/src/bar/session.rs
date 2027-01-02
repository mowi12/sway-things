// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The bar's part of applying ([`crate::participant::Sessions`]): keeping the bar set up as the
//! settings say after each save, and the bar's operations for the Bar page.
//!
//! With waybar, the config and stylesheet of Sway Things are written where they changed, and
//! the waybar processes of this session that run them read them again (`SIGUSR2`). If nothing
//! else starts waybar and none of ours runs yet, sway starts it now through the hook, as
//! `75-bar.conf` will at the next login (once per run of the app, and again for a bar that is set
//! up anew). With swaybar, its `bar` lines
//! are sent over IPC when they changed, which makes the bar or changes it live. Handing the bar
//! back hides swaybar until sway reloads, and ends a waybar our hook started.

use super::icon_fonts::Families;
use super::process::{self, Starter};
use super::style::Desktop;
use super::{Backend, Modules, ModulesError, WaybarFiles, swaybar, waybar};
use crate::command::{SwayCmd, Target};
use crate::i18n::Text;
use crate::include::WriteAccess;
use crate::live::Live;
use crate::msg;
use crate::state::State;
use crate::sway_config::SwayConfig;

/// What is known and was done about the bar between changes.
#[derive(Debug, Default)]
pub struct Session {
    /// Whether processes are looked at, signaled and started: only for the user's own applier
    /// ([`Session::for_user`]), never for one made for tests.
    processes: bool,
    /// The user's sway config, for the colors of the windows and for what starts waybar.
    sway: Option<SwayConfig>,
    /// The swaybar lines sent last in this run, so the same ones aren't sent again.
    sent: Option<Vec<String>>,
    /// Whether sway was asked to start waybar already.
    started: bool,
    /// What went wrong, to tell the user once.
    problem: Option<Text>,
}

impl Session {
    /// The part for the user's own applier, which looks at, signals and starts the processes.
    pub fn for_user() -> Self {
        Self {
            processes: true,
            ..Self::default()
        }
    }

    /// Follows the user's sway config: the bar's style can follow the colors it sets for the
    /// windows, and what starts waybar decides whether ours is started.
    pub fn follow(&mut self, config: SwayConfig) {
        self.sway = Some(config);
    }

    /// What went wrong with the bar since last asked.
    pub fn take_problem(&mut self) -> Option<Text> {
        self.problem.take()
    }

    /// The module definitions of the bar, read from `bar.jsonc` again (it may have been edited
    /// by hand).
    ///
    /// # Errors
    ///
    /// A [`ModulesError`] if the file can't be read.
    ///
    /// # Blocking
    ///
    /// Reads `bar.jsonc`, which the user may edit.
    pub fn modules(state: &State) -> Result<Modules, ModulesError> {
        match Modules::path_of(state) {
            Some(path) => Modules::load(&path),
            None => Ok(Modules::default()),
        }
    }

    /// [`Session::modules`] on the blocking pool.
    ///
    /// # Errors
    ///
    /// Those of [`Session::modules`].
    pub async fn modules_unblocked(state: &State) -> Result<Modules, ModulesError> {
        match Modules::path_of(state) {
            Some(path) => blocking::unblock(move || Modules::load(&path)).await,
            None => Ok(Modules::default()),
        }
    }

    /// Stores `modules` in `bar.jsonc` and sets up the bar with them.
    ///
    /// # Errors
    ///
    /// A [`ModulesError`] if the file can't be written (or isn't ours).
    pub async fn set_modules(
        &mut self,
        live: &mut Live<'_>,
        modules: &Modules,
        access: &WriteAccess,
    ) -> Result<(), ModulesError> {
        if let Some(path) = Modules::path_of(live.state) {
            // The history brings them back together with the settings that name them.
            if let Err(error) = live.state.snapshot_unblocked().await {
                return Err(ModulesError::Io(
                    live.state.paths().history().to_owned(),
                    error.to_string(),
                ));
            }
            modules.save_unblocked(&path, access).await?;
        }
        self.keep(live, access).await;
        Ok(())
    }

    /// Has the waybar processes of this session that run our config read it again; one that
    /// ends then is started again once. What went wrong is noted for
    /// [`Session::take_problem`].
    pub async fn reload(&mut self, live: &mut Live<'_>) {
        if let (true, Some(files)) = (self.processes, WaybarFiles::of(live.state)) {
            self.reload_waybar(&files).await;
        }
    }

    /// [`process::reload`], with what went wrong noted.
    async fn reload_waybar(&mut self, files: &WaybarFiles) {
        match process::reload(files).await {
            Ok(process::Reloaded::Restarted) => {
                self.problem = Some(
                    msg!(
                        "waybar ended when it read its config again, and was started again. If it \
                         ends again, a module may have an option it can't take."
                    )
                    .into(),
                );
            }
            Ok(_) => process::note(None),
            Err(error) => {
                process::note(Some(error));
                self.problem = Some(error.text());
            }
        }
    }

    /// How waybar is started outside Sway Things' files, as the user's sway config and the
    /// running processes say; `/proc` and the user's files are read on the blocking pool.
    pub async fn starter(&self, live: &Live<'_>) -> Starter {
        let (Some(config), Some(files)) = (self.sway.clone(), WaybarFiles::of(live.state)) else {
            return Starter::Nothing;
        };
        let running = if self.processes {
            process::running_unblocked().await
        } else {
            Vec::new()
        };
        let generated = live.generated.to_path_buf();
        blocking::unblock(move || Starter::detect(&config, &generated, &running, &files)).await
    }

    /// Sets up the bar as the settings say: see the module's description. What runs is looked
    /// at each time, not remembered, so a change from the command line or the first one after
    /// the app started hands the bar back as well.
    pub async fn keep(&mut self, live: &mut Live<'_>, access: &WriteAccess) {
        let backend = Backend::of(live.state);
        let Some(files) = WaybarFiles::of(live.state) else {
            return;
        };
        if backend == Backend::Waybar {
            self.keep_waybar(live, &files, access).await;
            self.note_waybar_hold(live).await;
        } else if self.processes && !self.starter(live).await.is_elsewhere() {
            // Handed back: a waybar of ours that our include started ends.
            match process::stop_async(&files).await {
                // Set up again, it is started again.
                Ok(_) => self.started = false,
                Err(error) => self.problem = Some(error.text()),
            }
        }
        // Only the user's own applier looks for a swaybar of ours to hide; one made for tests
        // asks sway nothing it didn't ask before.
        if backend != Backend::Swaybar && !self.processes {
            return;
        }
        let Some(client) = live.client.as_deref_mut() else {
            return;
        };
        let id = crate::command::bar::ID;
        let ours_exists = client
            .bar_ids()
            .await
            .is_ok_and(|ids| ids.iter().any(|known| known == id));
        if backend != Backend::Swaybar {
            // A swaybar of ours made in this session or from the last config stays until sway
            // reloads: hidden meanwhile.
            if ours_exists
                && client
                    .bar_mode(id)
                    .await
                    .is_ok_and(|mode| mode != "invisible")
            {
                // Nothing hides it before sway reloads: the page says why it still shows.
                if let Err(error) = client.run(&crate::command::bar::mode(false)).await {
                    self.problem = Some(error.text());
                }
            }
            self.sent = None;
            return;
        }
        let commands: Vec<SwayCmd> = swaybar::lines(live.state, None)
            .into_iter()
            .filter_map(|line| match line {
                swaybar::Line::Command(_, command) => Some(command),
                swaybar::Line::Skipped(..) => None,
            })
            .collect();
        let sent: Vec<String> = commands
            .iter()
            .filter_map(|command| command.render(Target::Ipc).ok())
            .collect();
        if !ours_exists || self.sent.as_ref() != Some(&sent) {
            for command in &commands {
                // A command sway refuses is a comment in the file too, which the next reload
                // reads.
                crate::best_effort::repeated_later(client.run(command).await);
            }
        }
        self.sent = Some(sent);
    }

    /// While waybar shows only while a key is held, sway needs the bar config waybar follows
    /// (`75-bar.conf` has it, but only a reload of sway reads it: over IPC its first line would
    /// start a swaybar). Until sway has it, the change waits for a reload, so the reload banner
    /// offers one; the hook has waybar ask for the bar config again then.
    async fn note_waybar_hold(&mut self, live: &mut Live<'_>) {
        use crate::registry::bar as keys;
        if !self.processes {
            return;
        }
        let Some(client) = live.client.as_deref_mut() else {
            return;
        };
        let hold = crate::bar::hold_key(live.state);
        let known = client
            .bar_ids()
            .await
            .is_ok_and(|ids| ids.iter().any(|id| id == crate::command::bar::WAYBAR_ID));
        if let (Some(key), true) = (hold, known) {
            // The bar config is there: another key reaches it at once (its last line; the
            // first one is config-only).
            let [_, _, modifier] = crate::command::bar::waybar_hold(key);
            crate::best_effort::repeated_later(client.run(&modifier).await);
        }
        if hold.is_some() && !known {
            live.waiting.note(
                keys::VISIBILITY,
                None,
                crate::live::Until::Reload,
                Some(crate::registry::ConfigFile::Bar),
                Some(crate::registry::Value::Choice("always".to_owned())),
            );
        } else {
            live.waiting.forget(keys::VISIBILITY, None);
        }
    }

    /// Writes waybar's files and has ours read them, or has sway start it through the hook.
    async fn keep_waybar(
        &mut self,
        live: &mut Live<'_>,
        files: &WaybarFiles,
        access: &WriteAccess,
    ) {
        let modules = match Self::modules_unblocked(live.state).await {
            Ok(modules) => modules,
            Err(error) => {
                self.problem = Some(error.text());
                return;
            }
        };
        // Only the user's own applier looks at the fonts of this computer.
        let families = if self.processes {
            Some(blocking::unblock(Families::read).await)
        } else {
            None
        };
        let desktop = Desktop {
            sway: self.sway.as_ref(),
            families: families.as_ref(),
        };
        match waybar::write_unblocked(files, live.state, &modules, desktop, access).await {
            Ok(true) if self.processes => self.reload_waybar(files).await,
            Ok(_) => {}
            Err(error) => self.problem = Some(error.text()),
        }
        if !self.processes || self.started || live.client.is_none() {
            return;
        }
        if !process::ours_unblocked(files).await.is_empty()
            || self.starter(live).await.is_elsewhere()
        {
            return;
        }
        if !process::installed() {
            self.problem = Some(process::ProcessError::NotInstalled.text());
            return;
        }
        // The hook starts it under its lock, with sway's environment, as at the next login.
        self.started = true;
        if let Some(client) = live.client.as_deref_mut() {
            let start = SwayCmd::new("exec")
                .keyword("sway-things")
                .keyword("hook")
                .keyword("waybar");
            // Nothing starts it before the next login: the page says why it doesn't run.
            if let Err(error) = client.run(&start).await {
                self.problem = Some(error.text());
            }
        }
    }
}

/// The bar's part with what it may use of the applier, for the Bar page's operations
/// (`applier.sessions_mut().bar()`).
#[derive(Debug)]
pub struct Bar<'a> {
    session: &'a mut Session,
    live: Live<'a>,
}

impl<'a> Bar<'a> {
    /// The part `session` on `live`.
    pub fn new(session: &'a mut Session, live: Live<'a>) -> Self {
        Self { session, live }
    }

    /// The module definitions of the bar, read from `bar.jsonc` again.
    ///
    /// # Errors
    ///
    /// A [`ModulesError`] if the file can't be read.
    ///
    /// # Blocking
    ///
    /// Reads `bar.jsonc`, which the user may edit.
    pub fn modules(&self) -> Result<Modules, ModulesError> {
        Session::modules(self.live.state)
    }

    /// Stores `modules` in `bar.jsonc` and sets up the bar with them.
    ///
    /// # Errors
    ///
    /// A [`ModulesError`] if the file can't be written (or isn't ours).
    pub async fn set_modules(
        &mut self,
        modules: &Modules,
        access: &WriteAccess,
    ) -> Result<(), ModulesError> {
        self.session
            .set_modules(&mut self.live, modules, access)
            .await
    }

    /// Has the waybar processes of this session that run our config read it again.
    pub async fn reload(&mut self) {
        self.session.reload(&mut self.live).await;
    }

    /// Another bar is about to be set up, or the one before again: waybar is started for it even
    /// if the one of before ended, and what went wrong with that one no longer counts.
    pub fn start_anew(&mut self) {
        self.session.started = false;
        if self.session.processes {
            process::note(None);
        }
    }

    /// How waybar is started outside Sway Things' files.
    pub async fn starter(&self) -> Starter {
        self.session.starter(&self.live).await
    }
}
