// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The bar's part of the model: what the Bar page reads of the bar besides its settings (the
//! module definitions in `bar.jsonc`, the user's own stylesheet, the bars of the user's sway
//! config that Sway Things can take over, whether waybar is installed) and what it makes of the
//! settings (the look, the stylesheet of the preview, waybar's files). The page reaches them
//! through a [`BarController`].
//!
//! The reads run off the main context ([`BarController::refresh`], in `gio::spawn_blocking`)
//! after every change while the page follows them, and their results are kept: the parts of the
//! page read what is kept, never the files. The model says it changed when a read found
//! something else than what was kept.

use std::borrow::Cow;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gtk::glib;
use gtk::prelude::*;
use gtk::subclass::prelude::*;
use sway_things_core::bar::fresh::{self, Setup};
use sway_things_core::bar::icon_fonts::Families;
use sway_things_core::bar::import::{self, Found};
use sway_things_core::bar::preview::{PreviewCss, Scoped, UserCss, stylesheet};
use sway_things_core::bar::style::{self, Desktop, Look};
use sway_things_core::bar::takeover::{self, Bar};
use sway_things_core::bar::{Modules, ModulesError, WaybarFiles, process, waybar};
use sway_things_core::registry::{Value, bar as keys};
use sway_things_core::state::State;
use sway_things_core::sway_config::SwayConfig;

use super::{Changed, Model, Op, SessionOp};

/// How long the installed fonts are taken as read: asking for them starts a program, and the
/// rest is read again after every change.
const FONTS_KEEP: Duration = Duration::from_secs(10);

/// What the bar's part read last, off the main context.
#[derive(Debug, Clone, Default, PartialEq)]
pub(super) struct BarReads {
    /// The module definitions; `None` before the first read and without a settings directory.
    modules: Option<Result<Modules, ModulesError>>,
    /// The user's own stylesheet, if one is set.
    user_css: Option<UserCss>,
    /// The bars of the user's sway config ([`takeover::bars`]).
    bars: Vec<Bar>,
    /// The user's own waybar config, if there is one.
    own_config: Option<Found>,
    /// Whether waybar is installed.
    installed: bool,
    /// Whether a waybar of Sway Things runs or would be started, as nothing else starts one.
    can_start: bool,
    /// The fonts waybar's stylesheet names, which the preview shows too.
    families: Families,
}

impl BarReads {
    /// Reads everything for the settings `state` and the user's sway config `config`, whose
    /// generated files are in `generated`; with the fonts `families` where they were read a moment
    /// ago.
    ///
    /// # Blocking
    ///
    /// Reads `bar.jsonc`, the user's stylesheet and their sway config files, looks through
    /// `PATH` and `/proc`, and asks for the installed icon fonts.
    fn read(
        state: &State,
        config: &SwayConfig,
        generated: &std::path::Path,
        families: Option<Families>,
    ) -> Self {
        let running = process::running();
        let can_start = WaybarFiles::of(state).is_some_and(|files| {
            running.iter().any(|waybar| waybar.runs(&files))
                || !process::Starter::detect(config, generated, &running, &files).is_elsewhere()
        });
        Self {
            can_start,
            modules: Modules::path_of(state).map(|path| Modules::load(&path)),
            user_css: UserCss::read(state),
            bars: takeover::bars(config, generated),
            own_config: WaybarFiles::of(state).and_then(|files| import::find_on_disk(&files.dir)),
            installed: process::installed(),
            families: families.unwrap_or_else(Families::read),
        }
    }
}

/// The bar's part of the model, kept between reads.
#[derive(Debug, Default)]
pub(super) struct BarCache {
    /// What was read last.
    read: BarReads,
    /// The bar the page shows while none is set up.
    suggested: Option<Rc<Setup>>,
    /// When the fonts were read last; `None` before the first read.
    fonts_read: Option<Instant>,
    /// Whether a read runs now.
    reading: bool,
    /// Whether the model changed while a read ran, so another one follows it.
    again: bool,
    /// Whether the reads follow the changes of the model.
    following: bool,
}

/// The bar's part of the model, a handle on it.
#[derive(Debug, Clone)]
pub struct BarController {
    pub(super) model: Model,
}

impl Model {
    /// The bar's part of the model.
    pub fn bar(&self) -> BarController {
        BarController {
            model: self.clone(),
        }
    }
}

impl BarController {
    /// Reads what the page shows now, and again after every change of the model, off the main
    /// context. The Bar page starts it when it is built.
    pub fn follow(&self) {
        {
            let mut cache = self.model.imp().bar.borrow_mut();
            if cache.following {
                return;
            }
            cache.following = true;
        }
        self.model.connect_changed(|model| model.bar().refresh());
        self.refresh();
    }

    /// Reads the module definitions, the user's stylesheet and their config's bars again off the
    /// main context, and says the model changed if something else was read. A read asked for
    /// while one runs follows it.
    pub fn refresh(&self) {
        let inputs = {
            let imp = self.model.imp();
            let mut cache = imp.bar.borrow_mut();
            if cache.reading {
                cache.again = true;
                return;
            }
            let core = imp.core.borrow();
            let Some(core) = core.as_ref() else {
                return;
            };
            cache.reading = true;
            (
                core.state.clone(),
                core.status.config().clone(),
                core.locations.directory().to_path_buf(),
                cache
                    .fonts_read
                    .filter(|read| read.elapsed() < FONTS_KEEP)
                    .map(|_| cache.read.families.clone()),
            )
        };
        let model = self.model.downgrade();
        glib::spawn_future_local(async move {
            let (state, config, generated, families): (
                State,
                SwayConfig,
                PathBuf,
                Option<Families>,
            ) = inputs;
            let new_fonts = families.is_none();
            let read = gtk::gio::spawn_blocking(move || {
                BarReads::read(&state, &config, &generated, families)
            })
            .await;
            let Some(model) = model.upgrade() else {
                return;
            };
            let (changed, again) = {
                let mut cache = model.imp().bar.borrow_mut();
                cache.reading = false;
                let again = std::mem::take(&mut cache.again);
                let first = cache.fonts_read.is_none();
                if new_fonts {
                    cache.fonts_read = Some(Instant::now());
                }
                match read {
                    Ok(read) if read != cache.read => {
                        cache.read = read;
                        (true, again)
                    }
                    Ok(_) => (first, again),
                    Err(_) => {
                        glib::g_warning!("sway-things", "Bar: reading its files stopped");
                        (false, again)
                    }
                }
            };
            if changed {
                model.changed(Changed::nothing());
            }
            if again {
                model.bar().refresh();
            }
        });
    }

    /// Whether the first read is over. Before it, what is drawn from the reads is drawn again a
    /// moment later.
    pub fn is_read(&self) -> bool {
        self.model.imp().bar.borrow().fonts_read.is_some()
    }

    /// The module definitions of the bar as last read from `bar.jsonc` (it may have been edited
    /// by hand), or as last stored here.
    ///
    /// # Errors
    ///
    /// The file can't be read; `None` before the first read.
    pub fn modules(&self) -> Option<Result<Modules, ModulesError>> {
        self.model.imp().bar.borrow().read.modules.clone()
    }

    /// The user's own stylesheet of the bar as last read; `None` while none is set or before the
    /// first read.
    pub fn user_css(&self) -> Option<UserCss> {
        self.model.imp().bar.borrow().read.user_css.clone()
    }

    /// The bars of the user's sway config as last read, in the order sway makes them.
    pub fn bars(&self) -> Vec<Bar> {
        self.model.imp().bar.borrow().read.bars.clone()
    }

    /// The user's own waybar config as last found.
    pub fn own_config(&self) -> Option<Found> {
        self.model.imp().bar.borrow().read.own_config.clone()
    }

    /// Whether waybar was installed when last looked.
    pub fn installed(&self) -> bool {
        self.model.imp().bar.borrow().read.installed
    }

    /// Whether another bar would show right away, of swaybar or else of waybar: only then can the
    /// user say whether to keep it. Not without a session, without waybar, or where the user's own
    /// config starts theirs.
    pub fn shows_at_once(&self, swaybar: bool) -> bool {
        let read = &self.model.imp().bar.borrow().read;
        self.model.socket().is_some() && (swaybar || (read.installed && read.can_start))
    }

    /// The files Sway Things writes for waybar.
    pub fn waybar_files(&self) -> Option<WaybarFiles> {
        let core = self.model.imp().core.borrow();
        WaybarFiles::of(&core.as_ref()?.state)
    }

    /// Stores `modules` as the module definitions of the bar and sets up the bar with them. They
    /// are what the page shows from now on, before they are written. Only what differs from what
    /// it showed until now is written: a hand edit of anything else stays.
    pub fn set_modules(&self, modules: Modules) {
        let shown = {
            let read = &mut self.model.imp().bar.borrow_mut().read;
            read.modules.replace(Ok(modules.clone()))
        };
        let shown = shown.and_then(Result::ok).unwrap_or_default();
        let change = modules.changed_from(&shown);
        self.model.queue(Op::Session(SessionOp::BarModules(change)));
    }

    /// Takes `modules` as what the file of the definitions has now.
    pub(super) fn know_modules(&self, modules: Modules) {
        self.model.imp().bar.borrow_mut().read.modules = Some(Ok(modules));
    }

    /// Has the waybar processes of the session that run our config read it again.
    pub fn reload(&self) {
        self.model.queue(Op::Session(SessionOp::ReloadBar));
    }

    /// The families for texts of the app that show icons of the bar: the interface font, then
    /// the installed icon font, as a CSS `font-family`; `None` without an icon font.
    pub fn icon_families(&self) -> Option<String> {
        let families = self.model.imp().bar.borrow().read.families.after("");
        (!families.is_empty()).then(|| style::css_font_family(&families))
    }

    /// What the bar the settings set up looks like, for the preview on the Bar page; with
    /// `preset`, what it would look like with that preset.
    pub fn look(&self, preset: Option<&str>) -> Option<Look> {
        let core = self.model.imp().core.borrow();
        let core = core.as_ref()?;
        let sway = Some(core.status.config());
        let state = self.shown_state(&core.state);
        Some(match preset {
            Some(id) => style::preview(&style::with_preset(&state, id), sway),
            None => style::preview(&state, sway),
        })
    }

    /// What the bar `state` sets up looks like.
    pub fn look_of(&self, state: &State) -> Option<Look> {
        let core = self.model.imp().core.borrow();
        Some(style::preview(state, Some(core.as_ref()?.status.config())))
    }

    /// The stylesheet of the Bar page's preview of waybar with the module definitions `modules`
    /// ([`Self::modules`]) and the user's own stylesheet `user` ([`Self::user_css`]), under the
    /// class `root`: ours and the user's own, confined to the preview; `scoped` keeps what was
    /// confined before.
    pub fn preview_css(
        &self,
        root: &str,
        modules: &Modules,
        user: Option<&UserCss>,
        scoped: &mut Scoped,
    ) -> Option<PreviewCss> {
        self.preset_css(None, root, modules, user, scoped)
    }

    /// The stylesheet of a preview like [`Self::preview_css`], with `preset` applied in memory if
    /// one is given: what the bar would look like with that look.
    pub fn preset_css(
        &self,
        preset: Option<&str>,
        root: &str,
        modules: &Modules,
        user: Option<&UserCss>,
        scoped: &mut Scoped,
    ) -> Option<PreviewCss> {
        let core = self.model.imp().core.borrow();
        let state = self.shown_state(&core.as_ref()?.state);
        match preset {
            Some(id) => self.css_of(&style::on_card(&state, id), root, modules, user, scoped),
            None => self.css_of(&state, root, modules, user, scoped),
        }
    }

    /// The stylesheet of a preview like [`Self::preview_css`], of the bar `state` sets up.
    pub fn css_of(
        &self,
        state: &State,
        root: &str,
        modules: &Modules,
        user: Option<&UserCss>,
        scoped: &mut Scoped,
    ) -> Option<PreviewCss> {
        let core = self.model.imp().core.borrow();
        let cache = self.model.imp().bar.borrow();
        let desktop = Desktop {
            sway: Some(core.as_ref()?.status.config()),
            families: Some(&cache.read.families),
        };
        Some(stylesheet(state, desktop, modules, root, user, scoped))
    }

    /// Keeps `setup` as the bar the page shows while none is set up.
    pub fn suggest(&self, setup: Setup) {
        self.model.imp().bar.borrow_mut().suggested = Some(Rc::new(setup));
    }

    /// The bar the page shows while none is set up: the one a user would start with.
    pub fn suggested(&self) -> Option<Rc<Setup>> {
        let core = self.model.imp().core.borrow();
        self.suggested_for(&core.as_ref()?.state)
    }

    /// The bar suggested where `state` has none.
    fn suggested_for(&self, state: &State) -> Option<Rc<Setup>> {
        let cache = self.model.imp().bar.borrow();
        let suggested = cache.suggested.as_ref()?;
        let chosen = state.get(keys::BACKEND, None);
        let none = chosen.is_none_or(|value| *value == Value::Choice("none".to_owned()));
        let modules = match &cache.read.modules {
            Some(Ok(modules)) => Some(modules),
            _ => None,
        };
        (none && !fresh::is_set_up(state, modules)).then(|| Rc::clone(suggested))
    }

    /// `state`, or with the bar suggested where it has none, for the previews.
    fn shown_state<'a>(&self, state: &'a State) -> Cow<'a, State> {
        self.suggested_for(state)
            .map_or(Cow::Borrowed(state), |setup| {
                Cow::Owned(setup.shown_in(state))
            })
    }

    /// The preset whose values the bar has, if one has them all.
    pub fn preset(&self) -> Option<&'static str> {
        let core = self.model.imp().core.borrow();
        let core = core.as_ref()?;
        style::current_preset(&self.shown_state(&core.state), core.compositor.is_swayfx())
    }

    /// The files Sway Things writes for waybar, with what it writes to them for the settings now
    /// and the module definitions as last read.
    pub fn texts(&self) -> Vec<(PathBuf, String)> {
        let Some(Ok(modules)) = self.modules() else {
            return Vec::new();
        };
        let core = self.model.imp().core.borrow();
        let Some(core) = core.as_ref() else {
            return Vec::new();
        };
        let Some(files) = WaybarFiles::of(&core.state) else {
            return Vec::new();
        };
        let cache = self.model.imp().bar.borrow();
        let desktop = Desktop {
            sway: Some(core.status.config()),
            families: Some(&cache.read.families),
        };
        waybar::texts(&files, &core.state, &modules, desktop)
            .into_iter()
            .map(|(path, _, text)| (path, text))
            .collect()
    }
}
