// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! What a row of the app shows for a setting: the value in effect, where it comes from, the line
//! of the sway config that sets it, and why it can't be changed, if it can't.
//!
//! The value in effect is the one Sway Things stores; without one, the value the user's own config
//! sets; without that, sway's default. A row and the command line show the same, because both
//! come from [`SettingView::of`].
//!
//! ```
//! use std::path::Path;
//! use sway_things_core::conflict::Known;
//! use sway_things_core::generate::Locations;
//! use sway_things_core::include::IncludeStatus;
//! use sway_things_core::ipc::Compositor;
//! use sway_things_core::registry::{Registry, Value};
//! use sway_things_core::paths::Paths;
//! use sway_things_core::state::State;
//! use sway_things_core::sway_config::MemoryFiles;
//! use sway_things_core::version::SwayVersion;
//! use sway_things_core::view::{SettingView, Source};
//!
//! # let dir = tempfile::tempdir()?;
//! let state = State::load(Registry::builtin(), Paths::new(dir.path(), dir.path(), "host")?);
//! let locations = Locations::new(&dir.path().join("sway-things"), dir.path());
//! let files = MemoryFiles::new().file("/config", "gaps inner 6\n");
//! let status = IncludeStatus::detect(Some(Path::new("/config")), &files, &locations);
//! let sway = Compositor::Sway { version: SwayVersion::new(1, 10, 1) };
//!
//! let gaps = Registry::builtin().get("windows.gaps.inner").ok_or("no such setting")?;
//! let view = SettingView::of(gaps, None, &state, &status, sway, Known::default());
//! assert_eq!(view.value, Value::Integer(6));
//! assert!(matches!(view.source, Source::Config { line: 1, .. }));
//! assert_eq!(view.line.as_deref(), Some("gaps inner 6"));
//! // The config doesn't include the generated files, so nothing can be changed yet.
//! assert!(view.locked.is_some());
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::path::PathBuf;

use crate::conflict::{Known, Report};
use crate::gsettings::{self, GSettingsStore};
use crate::helpers::Lack;
use crate::i18n::Text;
use crate::include::IncludeStatus;
use crate::ipc::{Compositor, Unmet};
use crate::msg;
use crate::paths::Layer;
use crate::registry::look::{STYLE, follows_the_time};
use crate::registry::{Kind, Registry, Setting, Value, Values, When};
use crate::state::State;

/// Where the value a row shows comes from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Source {
    /// Sway Things stores it, in this file. `for_type` if it is the value of the device's input
    /// type, shown for a device that has none of its own.
    Stored {
        /// The settings file.
        layer: Layer,
        /// Whether it is the value of the input type.
        for_type: bool,
    },
    /// The user's own config sets it, at this line.
    Config {
        /// The file.
        file: PathBuf,
        /// The number of the line, counted from 1.
        line: usize,
    },
    /// Nothing sets it: sway's default, or the default Sway Things writes for a setting whose
    /// directive it stores other values of.
    Default,
    /// Nothing sets it, and sway chose the value itself: an output's preferred mode, its place in
    /// the layout or a scale for its pixel density, as the session runs with it now.
    Session,
    /// Sway Things stores nothing for a setting that lives only in GSettings (the GTK theme), so
    /// the value is the one GSettings has now: set with another tool, or the schema's default.
    Desktop,
}

/// Why a setting can't be changed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Locked {
    /// The user's config doesn't include the generated files (or not all of them); the text says
    /// what to do.
    ReadOnly(Text),
    /// The running compositor doesn't support the setting.
    Unsupported(Unmet),
    /// A program the setting needs isn't installed.
    Missing(Lack),
    /// The setting only matters while another one is set differently; the text says which
    /// ("Turn on “Blur” first").
    Needs(Text),
}

impl Locked {
    /// Why, to show next to the row. For [`Locked::ReadOnly`], only that the include line is
    /// missing: the explanation is long and the same for every setting, so the app shows it once.
    pub fn text(&self) -> Text {
        match self {
            Self::ReadOnly(_) => msg!("Add the include line to change settings").into(),
            Self::Unsupported(Unmet::Sway { needed }) => {
                Text::new(msg!("Requires sway {version}")).arg("version", needed)
            }
            Self::Unsupported(Unmet::SwayFx { needed }) => {
                Text::new(msg!("Requires SwayFX {version}")).arg("version", needed)
            }
            Self::Missing(lack) => lack.text(),
            Self::Needs(text) => text.clone(),
        }
    }
}

impl fmt::Display for Locked {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.text().english())
    }
}

/// What a row shows for a setting.
#[derive(Debug, Clone, PartialEq)]
pub struct SettingView {
    /// The value in effect.
    pub value: Value,
    /// Where it comes from.
    pub source: Source,
    /// The line of the sway config that sets it, as the app shows it (`pointer_accel 0.3`), or
    /// `None` for a preference of Sway Things itself.
    pub line: Option<String>,
    /// Why it can't be changed, or `None` if it can.
    pub locked: Option<Locked>,
    /// Whether it is a switch that was turned on and can still be turned off: only a missing
    /// program locks it.
    pub switches_off: bool,
    /// For a stored setting that lives only in GSettings: what GSettings has now, if another tool
    /// changed it since. Apps use that until Sway Things writes its value again, at the next login
    /// or reload of sway.
    pub changed_elsewhere: Option<Value>,
}

impl SettingView {
    /// What a row shows for `setting`, for the whole session, input type or every output, or
    /// for the input `device` or output with this identifier. `known` matches the lines of the
    /// user's config with the devices and outputs (see [`Report::check`]); with the outputs, a
    /// value of an output that nothing sets is what the session runs with ([`Source::Session`]).
    pub fn of(
        setting: &'static Setting,
        device: Option<&str>,
        state: &State,
        status: &IncludeStatus,
        compositor: Compositor,
        known: Known<'_>,
    ) -> Self {
        Self::build(setting, device, state, status, compositor, known, None)
    }

    /// What a row shows for `setting` like [`SettingView::of`], with what GSettings has now for a
    /// setting without a sway directive ([`gsettings::current`]): its value where Sway Things
    /// stores none (source [`Source::Desktop`]), and where it stores one that another tool changed
    /// since, that value ([`SettingView::changed_elsewhere`]). The settings another one depends
    /// on are read the same way.
    pub fn with_desktop(
        setting: &'static Setting,
        device: Option<&str>,
        state: &State,
        status: &IncludeStatus,
        compositor: Compositor,
        known: Known<'_>,
        desktop: &dyn GSettingsStore,
    ) -> Self {
        Self::build(
            setting,
            device,
            state,
            status,
            compositor,
            known,
            Some(desktop),
        )
    }

    /// The settings whose stored values a view of `setting` reads, by key: its own, the others
    /// of its directive (they make up its line), and the setting it depends on, with what that
    /// one's view reads. A view needs building again only when one of them changed, or what it
    /// reads besides the stored values (the user's config, the devices, the compositor).
    pub fn reads(setting: &'static Setting, registry: &'static Registry) -> BTreeSet<&'static str> {
        let mut keys = BTreeSet::new();
        let mut next = vec![setting];
        while let Some(setting) = next.pop() {
            if !keys.insert(setting.key()) {
                continue;
            }
            keys.extend(registry.group(setting).map(Setting::key));
            if let Some(other) = setting
                .dependency()
                .and_then(|dependency| registry.get(dependency.key))
            {
                next.push(other);
            }
        }
        keys
    }

    fn build(
        setting: &'static Setting,
        device: Option<&str>,
        state: &State,
        status: &IncludeStatus,
        compositor: Compositor,
        known: Known<'_>,
        desktop: Option<&dyn GSettingsStore>,
    ) -> Self {
        let registry = state.registry();
        let key = setting.key();
        let stored = state.values(device);
        let group: Vec<&Setting> = registry.group(setting).collect();
        let group_stored = group
            .iter()
            .any(|member| stored.get(member.key()).is_some());

        // What the user's config sets, for the settings of the directive, if Sway Things stores
        // none of them: one line of theirs sets all of them.
        let mut users = BTreeMap::new();
        let mut user_line = None;
        if !group_stored
            && let Some(line) = Report::check(status, setting, device, known)
                .as_ref()
                .and_then(Report::user_value)
        {
            for member in &group {
                if let Some(Ok(value)) = member.read(&line.directive) {
                    users.insert(member.key().to_owned(), value);
                }
            }
            if users.contains_key(key) {
                user_line = Some((line.file().to_owned(), line.line()));
            }
        }

        let (value, source) = if let Some(value) = stored.get(key) {
            let own = state.layer(key, device);
            let layer = own
                .or_else(|| state.layer(key, None))
                .unwrap_or(Layer::Shared);
            let source = Source::Stored {
                layer,
                for_type: own.is_none(),
            };
            (value.clone(), source)
        } else if let (Some(value), Some((file, line))) = (users.get(key), user_line) {
            (value.clone(), Source::Config { file, line })
        } else if let Some(value) = session_value(setting, device, known) {
            (value, Source::Session)
        } else {
            (setting.default_value(), Source::Default)
        };
        let current = desktop
            .filter(|_| setting.sway().is_none() && device.is_none())
            // What follows the time of day changes by itself.
            .filter(|_| !follows_the_time(key, state.get(STYLE, None)))
            .and_then(|desktop| gsettings::current(desktop, setting));
        let (value, source, changed_elsewhere) = match (current, source) {
            (Some(current), Source::Default) => (current, Source::Desktop, None),
            (Some(current), source @ Source::Stored { .. }) if current != value => {
                (value, source, Some(current))
            }
            (_, source) => (value, source, None),
        };

        let line = setting.sway().and_then(|_| {
            registry
                .config_line(
                    setting,
                    &Over {
                        over: &users,
                        under: &stored,
                    },
                    device,
                )
                .ok()
                // A value can set nothing, like idle inhibition that is off.
                .filter(|line| !line.is_empty())
        });

        let requirements = setting.requirements();
        let locked = match compositor.check(requirements.min_sway, requirements.min_swayfx) {
            Err(unmet) => Some(Locked::Unsupported(unmet)),
            Ok(()) => status
                .write_access()
                .err()
                .map(|read_only| Locked::ReadOnly(read_only.explanation().clone()))
                .or_else(|| {
                    unmet_dependency(setting, device, state, status, compositor, known, desktop)
                }),
        };

        Self {
            value,
            source,
            line,
            locked,
            switches_off: false,
            changed_elsewhere,
        }
    }
}

impl SettingView {
    /// This view of a setting that lacks the programs of `lack`, which lock it if there are any.
    /// What the compositor doesn't support and the include line come first.
    #[must_use]
    pub fn lacking(mut self, lack: Lack) -> Self {
        let first = matches!(
            self.locked,
            Some(Locked::Unsupported(_) | Locked::ReadOnly(_))
        );
        if !first && !lack.is_empty() {
            // What is on by default, or waits for another setting, does nothing to switch off.
            self.switches_off = self.locked.is_none()
                && self.value == Value::Bool(true)
                && matches!(self.source, Source::Stored { .. });
            self.locked = Some(Locked::Missing(lack));
        }
        self
    }
}

/// What the output `device` runs with for `setting`, if it is a setting of outputs and the
/// output is known.
fn session_value(setting: &Setting, device: Option<&str>, known: Known<'_>) -> Option<Value> {
    if !setting.sets_up_display() {
        return None;
    }
    known
        .outputs?
        .session_value(device?, setting.key())
        .filter(|value| setting.check(value).is_ok())
}

/// Why `setting` doesn't matter with the values in effect, if its dependency isn't met.
fn unmet_dependency(
    setting: &'static Setting,
    device: Option<&str>,
    state: &State,
    status: &IncludeStatus,
    compositor: Compositor,
    known: Known<'_>,
    desktop: Option<&dyn GSettingsStore>,
) -> Option<Locked> {
    let dependency = setting.dependency()?;
    let other = state.registry().get(dependency.key)?;
    let view = SettingView::build(other, device, state, status, compositor, known, desktop);
    // The setting it depends on needs another one itself: that one comes first.
    if let Some(Locked::Needs(text)) = view.locked {
        return Some(Locked::Needs(text));
    }
    let value = view.value;
    if dependency.when.holds(&value) {
        return None;
    }
    if let (Some((id, first)), Value::Choice(choice)) = (other.first(), &value)
        && choice == id
    {
        return Some(Locked::Needs(first.into()));
    }
    let title = other.title();
    let text = match dependency.when {
        When::On => Text::new(msg!("Turn on “{title}” first")).text("title", title),
        When::OneOf(ids) | When::NoneOf(ids) => {
            let labels: Vec<Text> = match other.kind() {
                Kind::Choice { choices, .. } => choices
                    .iter()
                    .filter(|choice| ids.contains(&choice.id))
                    .map(|choice| choice.label.into())
                    .collect(),
                _ => ids.iter().map(|id| Text::data(*id)).collect(),
            };
            let choices = labels
                .into_iter()
                // TRANSLATORS: The name of a choice in a sentence, in quotes.
                .map(|label| Text::new(msg!("“{choice}”")).text("choice", label))
                .reduce(|first, second| {
                    // TRANSLATORS: Two choices of a setting, or a list of them and one more.
                    Text::new(msg!("{first} or {second}"))
                        .text("first", first)
                        .text("second", second)
                })
                .unwrap_or_else(|| Text::data(""));
            let message = if matches!(dependency.when, When::NoneOf(_)) {
                msg!("Only when “{title}” isn't {choices}")
            } else {
                msg!("Only with “{title}” set to {choices}")
            };
            Text::new(message)
                .text("title", title)
                .text("choices", choices)
        }
        When::Above(limit) => Text::new(msg!("Only with “{title}” above {limit}"))
            .text("title", title)
            .arg("limit", limit),
        When::Set => Text::new(msg!("Only with “{title}” set")).text("title", title),
    };
    Some(Locked::Needs(text))
}

/// The values in `over`, and those of `under` for the other keys.
struct Over<'a, V> {
    over: &'a BTreeMap<String, Value>,
    under: &'a V,
}

impl<V: Values> Values for Over<'_, V> {
    fn get(&self, key: &str) -> Option<&Value> {
        self.over.get(key).or_else(|| self.under.get(key))
    }

    fn wallpaper_picture(&self, output: Option<&str>) -> Option<PathBuf> {
        self.under.wallpaper_picture(output)
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::{Locked, SettingView, Source};
    use crate::command::Color;
    use crate::conflict::Known;
    use crate::generate::Locations;
    use crate::gsettings::{GSettingsStore, MemoryGSettings};
    use crate::helpers::{Lack, Look};
    use crate::include::IncludeStatus;
    use crate::ipc::{Compositor, Unmet};
    use crate::paths::Layer;
    use crate::registry::{Registry, Value};
    use crate::state::State;
    use crate::sway_config::MemoryFiles;
    use crate::version::{SwayFxVersion, SwayVersion};

    const MAIN: &str = "/home/me/.config/sway/config";
    const INCLUDE: &str = "include ~/.config/sway/sway-things/*.conf\n";
    const SWAY: Compositor = Compositor::Sway {
        version: SwayVersion::new(1, 10, 1),
    };
    const TOUCHPAD: &str = "1267:12377:ELAN1300:00_04F3:3059_Touchpad";

    struct Setup {
        _dir: tempfile::TempDir,
        state: State,
    }

    fn setup(shared: &str) -> Setup {
        let (dir, state) = crate::generate::tests::state(shared, "version = 1\n");
        Setup { _dir: dir, state }
    }

    fn status(main: &str) -> IncludeStatus {
        let locations = Locations::new(
            Path::new("/home/me/.config/sway/sway-things"),
            Path::new("/home/me/.local/state/sway-things"),
        );
        let files = MemoryFiles::new().var("HOME", "/home/me").file(MAIN, main);
        IncludeStatus::detect(Some(Path::new(MAIN)), &files, &locations)
    }

    fn view(setup: &Setup, key: &str, device: Option<&str>, main: &str) -> SettingView {
        let setting = Registry::builtin().get(key).unwrap();
        SettingView::of(
            setting,
            device,
            &setup.state,
            &status(main),
            SWAY,
            Known::default(),
        )
    }

    #[test]
    fn an_output_shows_what_sway_chose_where_nothing_sets_it() {
        let json = r#"[{"name": "eDP-1", "active": true, "primary": false, "make": "A",
            "model": "B", "serial": "C", "scale": 2.0, "transform": "normal", "modes": [],
            "current_mode": {"width": 2880, "height": 1800, "refresh": 120000},
            "rect": {"x": 0, "y": 0, "width": 1440, "height": 900}}]"#;
        let outputs =
            crate::sway_outputs::Outputs::new(&serde_json::from_str::<Vec<_>>(json).unwrap());
        let known = Known {
            devices: None,
            outputs: Some(&outputs),
        };
        let setup = setup("version = 1\n\n[display.\"A B C\".output]\ntransform = \"90\"\n");
        let status = status(&format!("output eDP-1 pos 10 20\n{INCLUDE}"));
        let view = |key: &str| {
            let setting = Registry::builtin().get(key).unwrap();
            SettingView::of(setting, Some("A B C"), &setup.state, &status, SWAY, known)
        };
        let scale = view("output.scale");
        assert_eq!(
            (scale.value, scale.source),
            (Value::Decimal(2.0), Source::Session)
        );
        // Nothing to show as a config line: sway chose it.
        assert_eq!(scale.line, None);
        assert_eq!(
            view("output.mode").value,
            Value::Text("2880x1800@120Hz".to_owned())
        );
        // The user's config and the stored value come first.
        assert!(matches!(
            view("output.position").source,
            Source::Config { line: 1, .. }
        ));
        assert_eq!(
            view("output.position").value,
            Value::Text("10,20".to_owned())
        );
        assert!(matches!(
            view("output.transform").source,
            Source::Stored { .. }
        ));
        // An output that isn't known shows the default.
        let setting = Registry::builtin().get("output.scale").unwrap();
        let unknown = SettingView::of(setting, Some("X Y Z"), &setup.state, &status, SWAY, known);
        assert_eq!(unknown.source, Source::Default);
    }

    #[test]
    fn a_stored_value_wins_over_the_users_config() {
        let setup = setup("version = 1\n\n[windows.gaps]\ninner = 8\n");
        let view = view(
            &setup,
            "windows.gaps.inner",
            None,
            &format!("gaps inner 4\n{INCLUDE}"),
        );
        assert_eq!(view.value, Value::Integer(8));
        assert_eq!(
            view.source,
            Source::Stored {
                layer: Layer::Shared,
                for_type: false
            }
        );
        assert_eq!(view.line.as_deref(), Some("gaps inner 8"));
        assert_eq!(view.locked, None);
    }

    #[test]
    fn without_a_stored_value_the_users_config_and_then_the_default_show() {
        let setup = setup("version = 1\n");
        let view = view(
            &setup,
            "input.touchpad.tap",
            None,
            &format!("{INCLUDE}input type:touchpad tap enabled\n"),
        );
        assert_eq!(view.value, Value::Bool(true));
        assert_eq!(
            view.source,
            Source::Config {
                file: MAIN.into(),
                line: 2
            }
        );
        assert_eq!(view.line.as_deref(), Some("tap enabled"));

        let view = super::tests::view(&setup, "input.touchpad.tap", None, INCLUDE);
        assert_eq!(
            (view.value, view.source),
            (Value::Bool(false), Source::Default)
        );
        assert_eq!(view.line.as_deref(), Some("tap disabled"));
    }

    #[test]
    fn a_gsettings_only_setting_shows_what_gsettings_has_unless_one_is_stored() {
        let store = MemoryGSettings::default();
        let theme = Registry::builtin().get("look.gtk_theme").unwrap();
        let style = Registry::builtin().get("look.style").unwrap();
        let cursor = Registry::builtin().get("cursor.theme").unwrap();
        let setup = setup("version = 1\n\n[look]\nicon_theme = \"Papirus\"\n");
        let views = |key: &str| {
            let setting = Registry::builtin().get(key).unwrap();
            SettingView::with_desktop(
                setting,
                None,
                &setup.state,
                &status(INCLUDE),
                SWAY,
                Known::default(),
                &store,
            )
        };
        // Nothing readable: the default stays.
        assert_eq!(views("look.gtk_theme").source, Source::Default);

        store
            .set(theme.gsettings().unwrap(), &Value::Text("Arc".into()))
            .unwrap();
        store
            .set(
                style.gsettings().unwrap(),
                &Value::Choice("prefer-dark".into()),
            )
            .unwrap();
        store
            .set(cursor.gsettings().unwrap(), &Value::Text("Bibata".into()))
            .unwrap();
        let view = views("look.gtk_theme");
        assert_eq!(
            (view.value, view.source),
            (Value::Text("Arc".into()), Source::Desktop)
        );
        assert_eq!(view.line, None);
        // An enum key's string is a choice.
        assert_eq!(
            views("look.style").value,
            Value::Choice("prefer-dark".into())
        );
        // A stored value wins.
        store
            .set(
                Registry::builtin()
                    .get("look.icon_theme")
                    .unwrap()
                    .gsettings()
                    .unwrap(),
                &Value::Text("Adwaita".into()),
            )
            .unwrap();
        let icons = views("look.icon_theme");
        assert_eq!(icons.value, Value::Text("Papirus".into()));
        // But what another tool set since shows too.
        assert_eq!(icons.changed_elsewhere, Some(Value::Text("Adwaita".into())));
        assert_eq!(views("look.gtk_theme").changed_elsewhere, None);
        // A setting depends on what GSettings has: subpixel smoothing set elsewhere unlocks the
        // subpixel order.
        assert!(views("look.subpixel_order").locked.is_some());
        store
            .set(
                Registry::builtin()
                    .get("look.antialiasing")
                    .unwrap()
                    .gsettings()
                    .unwrap(),
                &Value::Choice("rgba".into()),
            )
            .unwrap();
        assert_eq!(views("look.subpixel_order").locked, None);
        // Sway draws the cursor: its theme is what sway has, whatever GTK's is.
        assert_eq!(views("cursor.theme").source, Source::Default);
        // A value that doesn't fit the setting isn't shown.
        store
            .set(
                style.gsettings().unwrap(),
                &Value::Text("prefer-purple".into()),
            )
            .unwrap();
        assert_eq!(views("look.style").source, Source::Default);
    }

    #[test]
    fn a_users_client_line_shows_for_every_color_unless_one_is_stored() {
        let main = format!("client.focused #111111 #222222 #333333\n{INCLUDE}");
        let setup = setup("version = 1\n");
        let view = view(&setup, "windows.focused.child_border", None, &main);
        assert_eq!(view.value, Value::Color(Color::rgb(0x22, 0x22, 0x22)));
        assert_eq!(
            view.line.as_deref(),
            Some("client.focused #111111 #222222 #333333 #2e9ef4 #222222")
        );
        // With one color stored, Sway Things writes the whole line: the others are its defaults.
        let setup = super::tests::setup("version = 1\n\n[windows.focused]\ntext = \"#000000\"\n");
        let view = super::tests::view(&setup, "windows.focused.child_border", None, &main);
        assert_eq!(view.value, Value::Color(Color::rgb(0x28, 0x55, 0x77)));
        assert_eq!(view.source, Source::Default);
        assert_eq!(
            view.line.as_deref(),
            Some("client.focused #4c7899 #285577 #000000 #2e9ef4 #285577")
        );
    }

    #[test]
    fn a_device_shows_its_own_value_or_that_of_its_type() {
        let setup = setup(&format!(
            "version = 1\n\n[input.touchpad]\ntap = true\npointer_accel = 0.5\n\n\
             [device.\"{TOUCHPAD}\".input.touchpad]\npointer_accel = -0.2\n"
        ));
        let accel = view(
            &setup,
            "input.touchpad.pointer_accel",
            Some(TOUCHPAD),
            INCLUDE,
        );
        assert_eq!(accel.value, Value::Decimal(-0.2));
        assert!(matches!(
            accel.source,
            Source::Stored {
                for_type: false,
                ..
            }
        ));
        let tap = view(&setup, "input.touchpad.tap", Some(TOUCHPAD), INCLUDE);
        assert_eq!(tap.value, Value::Bool(true));
        assert!(matches!(tap.source, Source::Stored { for_type: true, .. }));
    }

    #[test]
    fn rows_are_locked_without_the_include_and_on_a_compositor_too_old() {
        let setup = setup("version = 1\n");
        let view = view(&setup, "windows.gaps.inner", None, "gaps inner 4\n");
        assert!(matches!(view.locked, Some(Locked::ReadOnly(_))));
        assert_eq!(
            view.locked.as_ref().map(ToString::to_string).as_deref(),
            Some("Add the include line to change settings")
        );
        // The value still shows.
        assert_eq!(view.value, Value::Integer(4));

        let radius = Registry::builtin().get("effects.corner_radius").unwrap();
        let view = SettingView::of(
            radius,
            None,
            &setup.state,
            &status(INCLUDE),
            SWAY,
            Known::default(),
        );
        let locked = view.locked.unwrap();
        assert_eq!(
            locked,
            Locked::Unsupported(Unmet::SwayFx {
                needed: SwayFxVersion::OLDEST_SUPPORTED
            })
        );
        assert_eq!(locked.to_string(), "Requires SwayFX 0.5");
    }

    #[test]
    fn a_setting_is_locked_while_the_one_it_depends_on_is_set_otherwise() {
        let width = "windows.border.width";
        let empty = setup("version = 1\n");
        assert_eq!(view(&empty, width, None, INCLUDE).locked, None);
        // The value in effect counts, also one from the user's config.
        let users = format!("default_border none\n{INCLUDE}");
        assert_eq!(
            view(&empty, width, None, &users)
                .locked
                .map(|locked| locked.text().english()),
            Some(
                "Only with “Tiled windows” set to “Border and title bar” or “Border only”"
                    .to_owned()
            )
        );
        let pixel = setup("version = 1\n\n[windows.border]\nstyle = \"pixel\"\n");
        assert_eq!(view(&pixel, width, None, &users).locked, None);
        // A choice that must not be some: the count of placed workspaces.
        assert_eq!(
            view(&empty, "workspaces.count", None, INCLUDE)
                .locked
                .map(|locked| locked.text().english()),
            Some("Only when “Place workspaces” isn't “Off (sway decides)”".to_owned())
        );
        let placed = setup("version = 1\n\n[workspaces]\nplacement = \"blocks\"\n");
        assert_eq!(
            view(&placed, "workspaces.count", None, INCLUDE).locked,
            None
        );
        // Being read-only says more.
        assert!(matches!(
            view(&empty, width, None, "default_border none\n").locked,
            Some(Locked::ReadOnly(_))
        ));
    }

    #[test]
    fn a_setting_names_what_comes_first_of_all_it_depends_on() {
        let reason = |stored: &str, key: &str| {
            let setup = setup(stored);
            view(&setup, key, None, INCLUDE)
                .locked
                .map(|locked| locked.text().english())
        };
        let nothing = "version = 1\n";
        // “Lock the screen” is on by default, but the whole section is off.
        let master = Some("Turn on “Lock and turn off automatically” first".to_owned());
        assert_eq!(reason(nothing, "idle.lock_after"), master);
        // Two steps are missing: the first one is named.
        assert_eq!(reason(nothing, "idle.suspend_battery_after"), master);
        let on = "version = 1\n\n[idle]\nenabled = true\n";
        assert_eq!(reason(on, "idle.lock_after"), None);
        assert_eq!(
            reason(on, "idle.suspend_battery_after"),
            Some("Turn on “Suspend on battery” first".to_owned())
        );
        // The page shows the bar program in its own words, so the reason uses them.
        let bar = Some("Set up a bar first".to_owned());
        for key in ["bar.height", "bar.layer", "bar.style.background"] {
            assert_eq!(reason(nothing, key), bar, "{key}");
        }
    }

    #[test]
    fn preferences_of_sway_things_have_no_line() {
        let setup = setup("version = 1\n\n[app]\nsafety_net_timeout = 30\n");
        let view = view(&setup, "app.safety_net_timeout", None, INCLUDE);
        assert_eq!(view.value, Value::Integer(30));
        assert_eq!(view.line, None);
        assert_eq!(view.locked, None);
    }

    #[test]
    fn a_view_reads_its_directive_and_what_it_depends_on() {
        let registry = Registry::builtin();
        let Some(after) = registry.get("cursor.hide_after") else {
            panic!("cursor.hide_after isn't registered");
        };
        let reads = SettingView::reads(after, registry);
        assert!(reads.contains("cursor.hide_after"), "{reads:?}");
        assert!(reads.contains("cursor.hide"), "{reads:?}");
        assert!(
            registry
                .group(after)
                .all(|member| reads.contains(member.key())),
            "{reads:?}"
        );
        assert!(!reads.contains("cursor.theme"), "{reads:?}");
    }

    #[test]
    fn a_missing_program_locks_a_setting_that_can_still_be_switched_off() {
        let key = "idle.enabled";
        let lack = |state: &State| {
            Lack::of(
                state,
                Registry::builtin().get(key).unwrap(),
                &Look::default(),
            )
        };
        let off = setup("version = 1\n");
        let locked = view(&off, key, None, INCLUDE).lacking(lack(&off.state));
        assert_eq!(
            locked.locked.as_ref().unwrap().to_string(),
            "Requires swayidle"
        );
        assert!(!locked.switches_off);

        let on = setup("version = 1\n\n[idle]\nenabled = true\n");
        assert!(
            view(&on, key, None, INCLUDE)
                .lacking(lack(&on.state))
                .switches_off
        );
        // On by default, and the switch above it is off: there is nothing to switch off.
        let step = view(&off, "idle.lock", None, INCLUDE).lacking(lack(&off.state));
        assert_eq!(step.value, Value::Bool(true));
        assert!(!step.switches_off);
        // Nothing lacks, nothing is locked.
        let there = view(&on, key, None, INCLUDE).lacking(Lack::default());
        assert_eq!(there.locked, None);
        assert!(!there.switches_off);
        // Without the include line nothing can be changed, installed or not.
        let read_only = view(&on, key, None, "").lacking(lack(&on.state));
        assert!(matches!(read_only.locked, Some(Locked::ReadOnly(_))));
        assert!(!read_only.switches_off);
    }
}
