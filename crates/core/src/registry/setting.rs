// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The definition of one setting.

use super::environment::{EnvironmentFn, EnvironmentMapping};
use super::output_line;
use super::page::Page;
use super::read::{ReadError, ReadFn};
use super::sway::Also;
use super::sway::{ConfigFile, Directive, RenderFn, SwayMapping};
use super::value::{Choice, Kind, Value, ValueError};
use crate::command::Color;
use crate::command::input::{InputSelector, InputType};
use crate::command::output::OutputSelector;
use crate::command::window::{App, Workspace};
pub use crate::i18n::Msg;
use crate::msg;
use crate::version::{SwayFxVersion, SwayVersion};

/// The row the settings of one directive with several values are shown under: the five colors of
/// `client.focused` are five settings, grouped as "Focused window". Every member names the same
/// group; see [`Registry::group`](super::Registry::group). Settings without a directive that are
/// read together, such as the margins of the bar, can share a row too; each is still stored and
/// reset on its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SettingGroup {
    id: &'static str,
    title: Msg,
}

impl SettingGroup {
    /// The id, e.g. `windows.focused`: unique among the groups, and no key of a setting.
    pub const fn id(self) -> &'static str {
        self.id
    }

    /// The title of the group's row.
    pub const fn title(self) -> Msg {
        self.title
    }
}

/// Why a value of a setting can't be stored for a device or output
/// ([`Setting::check_device`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeviceError {
    /// The setting applies to the whole session.
    NotPerDevice,
    /// The text isn't an input device's identifier (for a per-device setting) or an output's
    /// identifier or name (for a per-output setting).
    Invalid,
}

/// What a setting applies to. The scope also decides where a value is stored by default: in the
/// shared `settings.toml`, or in the overlay of this machine.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Scope {
    /// The whole session. Stored in the shared file by default.
    Global,
    /// The whole session, but the value usually differs between machines. Stored in the host
    /// overlay by default.
    PerHost,
    /// Every input device of a type, or one device. The value for the type is stored in the shared
    /// file by default, a value for one device in the host overlay.
    PerDevice(InputType),
    /// Every output, or one output. The value for all outputs is stored in the shared file by
    /// default, a value for one output in the host overlay.
    PerOutput,
    /// One wallpaper collection, by its name. A value is always stored for one collection, in the
    /// shared file by default.
    PerCollection,
    /// One workspace, by its name. A value is always stored for one workspace, in the shared file
    /// by default.
    PerWorkspace,
    /// One app, by the `app_id` or `class` of its windows. A value is always stored for one app,
    /// in the shared file by default.
    PerApp,
}

impl Scope {
    /// Whether a value can be stored for one input device, output, collection, workspace or app.
    pub const fn has_instances(self) -> bool {
        matches!(
            self,
            Self::PerDevice(_)
                | Self::PerOutput
                | Self::PerCollection
                | Self::PerWorkspace
                | Self::PerApp
        )
    }
}

/// How a changed value takes effect.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Apply {
    /// Sent over IPC right away, then saved.
    Live,
    /// Saved, then sway reloads its config. For directives sway only reads from config files.
    Reload,
    /// Saved, then the tool behind the setting reloads its config.
    ToolReload,
    /// Saved; takes effect at the next login.
    Relogin,
    /// Sent over IPC right away, but only saved once the user confirms it (the safety net).
    Risky,
}

impl Apply {
    /// Whether a change is sent to sway over IPC.
    pub const fn is_live(self) -> bool {
        matches!(self, Self::Live | Self::Risky)
    }
}

/// What a setting needs from the system.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Requirements {
    /// The oldest sway that understands the setting (SwayFX counts by its base sway version).
    pub min_sway: SwayVersion,
    /// The oldest SwayFX that understands the setting, or `None` if vanilla sway does too.
    pub min_swayfx: Option<SwayFxVersion>,
    /// Programs that must be installed, e.g. `swayidle`.
    pub tools: &'static [&'static str],
    /// Programs of which one must be installed, e.g. `wlsunset` or `gammastep`; empty for none.
    pub one_of: &'static [&'static str],
}

/// The range a slider covers for a number setting, and the step it moves in. It can be narrower
/// than the values the setting accepts: sway takes a repeat delay of a minute, but a slider over
/// that would be useless.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Slider {
    /// The value at the left end.
    pub min: f64,
    /// The value at the right end.
    pub max: f64,
    /// The step between two positions.
    pub step: f64,
}

/// What another setting must be set to for a setting to matter: blur passes only change
/// anything while blur is on.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Dependency {
    /// The key of the setting it depends on.
    pub key: &'static str,
    /// The values of that setting under which it matters.
    pub when: When,
}

/// The values a setting a [`Dependency`] names must have.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum When {
    /// An on/off setting is on.
    On,
    /// A choice is one of these ids.
    OneOf(&'static [&'static str]),
    /// A choice is none of these ids.
    NoneOf(&'static [&'static str]),
    /// A number is above this.
    Above(f64),
    /// A text isn't empty.
    Set,
}

impl When {
    /// Whether `value` meets the condition. A value of another type never does.
    pub fn holds(self, value: &Value) -> bool {
        match (self, value) {
            (Self::On, Value::Bool(on)) => *on,
            (Self::OneOf(ids), Value::Choice(id)) => ids.contains(&id.as_str()),
            (Self::NoneOf(ids), Value::Choice(id)) => !ids.contains(&id.as_str()),
            #[expect(
                clippy::cast_precision_loss,
                reason = "the ranges of whole-number settings are far below 2^52"
            )]
            (Self::Above(limit), Value::Integer(number)) => *number as f64 > limit,
            (Self::Above(limit), Value::Decimal(number)) => *number > limit,
            (Self::Set, Value::Text(text)) => !text.is_empty(),
            _ => false,
        }
    }
}

/// A check of text values beyond their type, e.g. that a command can be split into words.
pub type TextCheck = fn(&str) -> Result<(), ValueError>;

/// The unit of a number setting, shown after its value where the value stands alone, as in the
/// summary of a group: "3 s", with a space as the SI writes it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Unit {
    /// Pixels, `px`.
    Pixels,
    /// Seconds, `s`.
    Seconds,
    /// Minutes, `min`.
    Minutes,
    /// Kelvin, `K`: a color temperature.
    Kelvin,
}

impl Unit {
    /// The symbol, translatable.
    pub fn symbol(self) -> Msg {
        // TRANSLATORS: Unit symbols, shown after a number with a space: "12 px", "3 s", "5 min",
        // "4000 K".
        match self {
            Self::Pixels => msg!("px"),
            Self::Seconds => msg!("s"),
            Self::Minutes => msg!("min"),
            Self::Kelvin => msg!("K"),
        }
    }
}

/// A GSettings key a setting is copied to, for the apps that read it instead of asking sway: the
/// cursor theme of GTK apps, their theme, fonts and light or dark style. A text or a choice maps
/// to a string key (an enum key takes the choice's id), a whole number to an integer key, a
/// decimal to a double key, a switch to a boolean key. A switch takes the key as it is: it is on
/// when the key is true.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct GSettingsKey {
    /// The schema, e.g. `org.gnome.desktop.interface`.
    pub schema: &'static str,
    /// The key, e.g. `cursor-theme`.
    pub key: &'static str,
}

/// The definition of one setting. Everything about a setting derives from it: the row in the app,
/// the search entry, the command line key, the checks on stored values, the default, the sway
/// commands and the config lines.
///
/// Start with a constructor for the value type ([`Setting::toggle`], [`Setting::integer`], …) and
/// add the rest with the methods of the [`SettingBuilder`] it returns.
#[derive(Debug, Clone)]
pub struct Setting {
    key: &'static str,
    kind: Kind,
    title: Msg,
    short: Option<Msg>,
    subtitle: Option<Msg>,
    keywords: &'static [Msg],
    page: Page,
    section: Msg,
    group: Option<SettingGroup>,
    slider: Option<Slider>,
    number_control: NumberControl,
    scope: Scope,
    apply: Apply,
    requirements: Requirements,
    dependency: Option<Dependency>,
    first: Option<(&'static str, Msg)>,
    sway: Option<SwayMapping>,
    /// Which lines of its directive set it; `None` for all of them.
    set_only_if: Option<fn(&[String]) -> bool>,
    also: Vec<Also>,
    clears_first: Option<&'static str>,
    open_instance: Option<RenderFn>,
    overrides: Option<&'static str>,
    placeholder: Option<Msg>,
    check_text: Option<TextCheck>,
    host_by_default: bool,
    gsettings: Option<GSettingsKey>,
    environment: Option<EnvironmentMapping>,
    unit: Option<Unit>,
    one_at_a_time: bool,
    font: Option<Font>,
    sets_up_display: bool,
    holds: Holds,
}

/// What the text of a setting holds ([`SettingBuilder::holds`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Holds {
    /// A name, a path or the like, in one line.
    Text,
    /// Commands, or something else that decides what runs, in one line.
    Commands,
    /// JSON that can hold commands, with line breaks.
    Json,
}

/// What a number setting is changed with ([`Setting::number_control`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NumberControl {
    /// A slider, unless its range is too fine for one.
    Slider,
    /// A field with buttons for less and more.
    Field,
}

/// What kind of font a text setting holds ([`Setting::font`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Font {
    /// Any font.
    Any,
    /// A font whose letters all have the same width, for terminals and code.
    Monospace,
}

impl Setting {
    fn builder(key: &'static str, kind: Kind, page: Page) -> SettingBuilder {
        SettingBuilder(Self {
            key,
            kind,
            title: Msg::new(""),
            short: None,
            subtitle: None,
            keywords: &[],
            page,
            section: Msg::new(""),
            group: None,
            slider: None,
            number_control: NumberControl::Slider,
            scope: Scope::Global,
            apply: Apply::Live,
            requirements: Requirements {
                min_sway: SwayVersion::OLDEST_SUPPORTED,
                min_swayfx: None,
                tools: &[],
                one_of: &[],
            },
            dependency: None,
            first: None,
            sway: None,
            clears_first: None,
            open_instance: None,
            set_only_if: None,
            also: Vec::new(),
            overrides: None,
            placeholder: None,
            check_text: None,
            host_by_default: false,
            gsettings: None,
            environment: None,
            unit: None,
            one_at_a_time: false,
            font: None,
            sets_up_display: false,
            holds: Holds::Text,
        })
    }

    /// An on/off setting.
    pub fn toggle(key: &'static str, page: Page, default: bool) -> SettingBuilder {
        Self::builder(key, Kind::Bool { default }, page)
    }

    /// A whole number within `min ..= max`.
    pub fn integer(
        key: &'static str,
        page: Page,
        default: i64,
        min: i64,
        max: i64,
    ) -> SettingBuilder {
        Self::builder(key, Kind::Integer { default, min, max }, page)
    }

    /// A decimal number within `min ..= max`.
    pub fn decimal(
        key: &'static str,
        page: Page,
        default: f64,
        min: f64,
        max: f64,
    ) -> SettingBuilder {
        Self::builder(key, Kind::Decimal { default, min, max }, page)
    }

    /// One of `choices`; `default` is the id of the default choice.
    pub fn choice(
        key: &'static str,
        page: Page,
        default: &'static str,
        choices: &'static [Choice],
    ) -> SettingBuilder {
        Self::builder(key, Kind::Choice { default, choices }, page)
    }

    /// A color, translucent or not.
    pub fn color(key: &'static str, page: Page, default: Color) -> SettingBuilder {
        Self::builder(
            key,
            Kind::Color {
                default,
                alpha: true,
            },
            page,
        )
    }

    /// An opaque color (`#rrggbb`; `#rrggbbff` is the same color).
    pub fn opaque_color(key: &'static str, page: Page, default: Color) -> SettingBuilder {
        Self::builder(
            key,
            Kind::Color {
                default,
                alpha: false,
            },
            page,
        )
    }

    /// Free text.
    pub fn text(key: &'static str, page: Page, default: &'static str) -> SettingBuilder {
        Self::builder(key, Kind::Text { default }, page)
    }

    /// An ordered list of texts.
    pub fn list(key: &'static str, page: Page, default: &'static [&'static str]) -> SettingBuilder {
        Self::builder(key, Kind::List { default }, page)
    }

    /// The key, e.g. `input.touchpad.tap`: the command line key and the path in `settings.toml`.
    pub fn key(&self) -> &'static str {
        self.key
    }

    /// The value type with its default and limits.
    pub fn kind(&self) -> &Kind {
        &self.kind
    }

    /// The default: what applies when sway is configured with nothing.
    pub fn default_value(&self) -> Value {
        self.kind.default_value()
    }

    /// Checks that `value` fits the setting.
    ///
    /// # Errors
    ///
    /// See [`Kind::check`]; [`ValueError::ControlCharacter`] for a text with one, but for tabs, and
    /// line breaks in JSON ([`Holds::Json`]); a text the
    /// setting's own check refuses (see [`SettingBuilder::check_text`]) gives its error.
    pub fn check(&self, value: &Value) -> Result<(), ValueError> {
        self.kind.check(value)?;
        match value {
            Value::Text(text) => self.check_one(text),
            Value::List(items) => items.iter().try_for_each(|item| self.check_one(item)),
            _ => Ok(()),
        }
    }

    /// [`Setting::check`] for a text or one item of a list.
    fn check_one(&self, text: &str) -> Result<(), ValueError> {
        if let Some(check) = self.check_text {
            check(text)?;
        }
        let refused = |char: char| {
            char.is_control()
                && char != '\t'
                && !(self.holds == Holds::Json && matches!(char, '\n' | '\r'))
        };
        if text.contains(refused) {
            return Err(ValueError::ControlCharacter);
        }
        Ok(())
    }

    /// Whether its value holds commands, or something else that decides what runs: shown first
    /// and in full before settings from elsewhere are taken.
    pub fn runs_commands(&self) -> bool {
        self.holds != Holds::Text
    }

    /// The items of the list `value` that the checks of one item take, if they fit the setting
    /// together, so a list read from a file keeps them when one item is refused. `None` for
    /// other values.
    pub fn fitting_items(&self, value: &Value) -> Option<Value> {
        let Value::List(items) = value else {
            return None;
        };
        let kept = Value::List(
            items
                .iter()
                .filter(|item| self.check_one(item).is_ok())
                .cloned()
                .collect(),
        );
        self.check(&kept).is_ok().then_some(kept)
    }

    /// The hint an empty text field shows, e.g. what an empty value stands for.
    pub fn placeholder(&self) -> Option<Msg> {
        self.placeholder
    }

    /// The title of the row.
    pub fn title(&self) -> Msg {
        self.title
    }

    /// What it is called beside the title of its group ([`SettingBuilder::short`]).
    pub fn short(&self) -> Option<Msg> {
        self.short
    }

    /// The explanation under the title.
    pub fn subtitle(&self) -> Option<Msg> {
        self.subtitle
    }

    /// Extra search terms; each is a translatable source string.
    pub fn keywords(&self) -> impl Iterator<Item = Msg> + '_ {
        self.keywords.iter().copied()
    }

    /// The page the setting is shown on.
    pub fn page(&self) -> Page {
        self.page
    }

    /// The section of the page the setting is shown in, e.g. "Touchpad". Settings of a section
    /// are next to each other in the registry.
    pub fn section(&self) -> Msg {
        self.section
    }

    /// The group the setting is shown in, for a value of a directive with several values. The
    /// members of a group are next to each other in the registry, in one section.
    pub fn group(&self) -> Option<SettingGroup> {
        self.group
    }

    /// What tells the setting from others with the same title: the title of its group, or else its
    /// section.
    pub fn place(&self) -> Msg {
        self.group.map_or(self.section, |group| group.title)
    }

    /// The slider of a number setting: the range given with [`SettingBuilder::slider`], or else
    /// the setting's whole range, in steps of 1 for whole numbers and of a hundredth of the range
    /// for decimals. `None` for other value types.
    pub fn slider(&self) -> Option<Slider> {
        #[expect(
            clippy::cast_precision_loss,
            reason = "the ranges of whole-number settings are far below 2^52"
        )]
        let whole = |min: i64, max: i64| Slider {
            min: min as f64,
            max: max as f64,
            step: 1.0,
        };
        match self.kind {
            Kind::Integer { min, max, .. } => Some(self.slider.unwrap_or_else(|| whole(min, max))),
            Kind::Decimal { min, max, .. } => Some(self.slider.unwrap_or(Slider {
                min,
                max,
                step: (max - min) / 100.0,
            })),
            _ => None,
        }
    }

    /// What a number setting is changed with.
    pub fn number_control(&self) -> NumberControl {
        self.number_control
    }

    /// What the setting applies to.
    pub fn scope(&self) -> Scope {
        self.scope
    }

    /// Checks that a value of the setting can be stored for `device`: the identifier of an input
    /// device for a setting with [`Scope::PerDevice`], the identifier or name of an output for
    /// one with [`Scope::PerOutput`], the name of a collection for one with
    /// [`Scope::PerCollection`], the name of a workspace for one with [`Scope::PerWorkspace`], the
    /// `app_id` or `class` of an app for one with [`Scope::PerApp`].
    ///
    /// # Errors
    ///
    /// [`DeviceError::NotPerDevice`] for a setting of another scope, [`DeviceError::Invalid`] if
    /// `device` can't select a device or output.
    pub fn check_device(&self, device: &str) -> Result<(), DeviceError> {
        let fits = match self.scope {
            Scope::PerDevice(_) => InputSelector::device(device).is_ok(),
            Scope::PerOutput => OutputSelector::output(device).is_ok(),
            Scope::PerCollection => super::wallpaper::is_collection_name(device),
            Scope::PerWorkspace => Workspace::new(device).is_ok(),
            Scope::PerApp => App::new(device).is_ok(),
            Scope::Global | Scope::PerHost => return Err(DeviceError::NotPerDevice),
        };
        if fits {
            Ok(())
        } else {
            Err(DeviceError::Invalid)
        }
    }

    /// Whether a value is only stored for one device or output at a time, never for all of them:
    /// a position in the layout would put every output on the same spot.
    pub fn is_one_at_a_time(&self) -> bool {
        self.one_at_a_time
    }

    /// Whether the setting sets a display up: its mode, position, scale, rotation, or whether it
    /// is on. kanshi takes these over while it runs, they are remembered per combination of
    /// displays, and a stored one brings the display guard. Other settings of outputs, like the
    /// wallpaper, don't.
    pub fn sets_up_display(&self) -> bool {
        self.sets_up_display
    }

    /// The table of a settings file that holds values for one device, output, collection,
    /// workspace or app: `device`, `display` (`output` is taken by the values for every output,
    /// `output.scale`), `collection`, `workspace` or `app_rule` (`app` holds the preferences of
    /// Sway Things). `None` for a setting that isn't stored per device.
    pub fn device_table(&self) -> Option<&'static str> {
        match self.scope {
            Scope::PerDevice(_) => Some("device"),
            Scope::PerOutput => Some("display"),
            Scope::PerCollection => Some("collection"),
            Scope::PerWorkspace => Some("workspace"),
            Scope::PerApp => Some("app_rule"),
            Scope::Global | Scope::PerHost => None,
        }
    }

    /// How a change takes effect.
    pub fn apply(&self) -> Apply {
        self.apply
    }

    /// What the setting needs from the system.
    pub fn requirements(&self) -> Requirements {
        self.requirements
    }

    /// The setting a risky change sends at its default first when it tries both
    /// ([`SettingBuilder::clears_first`]).
    pub fn clears_first(&self) -> Option<&'static str> {
        self.clears_first
    }

    /// The commands that bring an open instance up to date, beyond what the setting renders: an
    /// open workspace keeps its gaps when `workspace <name> gaps` changes. They are sent over IPC
    /// after the setting's own and may fail, when the instance isn't open
    /// ([`SettingBuilder::open_instance`]).
    pub fn open_instance(&self) -> Option<RenderFn> {
        self.open_instance
    }

    /// The setting for every instance that a value of this one takes the place of: a live change
    /// of that setting reaches the open instances too, so this one's values are sent again after
    /// it ([`SettingBuilder::overrides`]).
    pub fn overrides(&self) -> Option<&'static str> {
        self.overrides
    }

    /// The setting this one only matters with, and how that one must be set.
    pub fn dependency(&self) -> Option<Dependency> {
        self.dependency
    }

    /// What the settings that depend on this one say while it is the choice with this id
    /// ([`SettingBuilder::first`]).
    pub fn first(&self) -> Option<(&'static str, Msg)> {
        self.first
    }

    /// Whether a new value goes to the host overlay even where the [scope](Setting::scope) would
    /// share it: the value names something of this machine, like an output.
    pub fn host_by_default(&self) -> bool {
        self.host_by_default
    }

    /// The GSettings key the setting is copied to, if any.
    pub fn gsettings(&self) -> Option<GSettingsKey> {
        self.gsettings
    }

    /// The environment variables the setting writes into Sway Things' environment.d file, if
    /// any ([`crate::environment`]).
    pub fn environment(&self) -> Option<&EnvironmentMapping> {
        self.environment.as_ref()
    }

    /// The unit of a number setting, if it has one.
    pub fn unit(&self) -> Option<Unit> {
        self.unit
    }

    /// Whether the text is a Pango font description (`Adwaita Sans 11`), which the app picks with
    /// a font dialog, and of which fonts.
    pub fn font(&self) -> Option<Font> {
        self.font
    }

    /// The sway directive behind the setting, or `None` for a preference of Sway Things itself.
    pub fn sway(&self) -> Option<&SwayMapping> {
        self.sway.as_ref()
    }

    /// The value a directive of the user's config sets this setting to, as sway reads it, or
    /// `None` if the directive isn't this setting's (see [`SwayMapping::matches`]).
    ///
    /// # Errors
    ///
    /// [`ReadError::Rejected`] if sway refuses the line, and [`ReadError::Unsupported`] if the
    /// value doesn't fit the setting.
    pub fn read(
        &self,
        directive: &crate::sway_config::Directive,
    ) -> Option<Result<Value, ReadError>> {
        let mapping = self.sway.as_ref()?;
        let check = |value: Value| {
            self.check(&value)
                .map(|()| value)
                .map_err(|error| ReadError::Unsupported(error.text()))
        };
        if mapping.directive().block == super::Block::Output && output_line::is_output(directive) {
            // One line can set several values of an output; the last one of this setting counts.
            return output_line::split(directive)?
                .iter()
                .rev()
                .find_map(|part| mapping.matches(part).map(|args| (mapping.read)(args)))
                .map(|read| read.and_then(check));
        }
        let read = match mapping.matches(directive) {
            Some(args) if self.set_only_if.is_some_and(|sets| !sets(args)) => return None,
            Some(args) => (mapping.read)(args),
            None => self
                .also
                .iter()
                .find_map(|also| (also.read)(also.directive.arguments_in(directive)?))?,
        };
        Some(read.and_then(check))
    }

    /// The directives that set this setting: its own, then the others that decide it.
    #[cfg(test)]
    pub(crate) fn directives(&self) -> impl Iterator<Item = Directive> {
        let own = self.sway.as_ref().map(SwayMapping::directive);
        own.into_iter()
            .chain(self.also.iter().map(|also| also.directive))
    }

    /// Whether `directive`, a line that sets this setting, decides it wherever it stands: a line
    /// of Sway Things after it doesn't take its place.
    pub fn is_always_decided_by(&self, directive: &crate::sway_config::Directive) -> bool {
        self.also
            .iter()
            .any(|also| also.always && also.directive.arguments_in(directive).is_some())
    }
}

/// Builds a [`Setting`]. Created by the constructors of [`Setting`], finished with
/// [`SettingBuilder::build`].
#[derive(Debug, Clone)]
#[must_use]
pub struct SettingBuilder(Setting);

impl SettingBuilder {
    /// Sets the title of the row: American English, marked with [`msg!`](crate::msg).
    pub fn title(mut self, title: Msg) -> Self {
        self.0.title = title;
        self
    }

    /// Names the value in the summary of its [group](SettingBuilder::group), where the title says
    /// more than is needed beside the group's: “Above” for “Margin above” in “Margins”.
    pub fn short(mut self, short: Msg) -> Self {
        self.0.short = Some(short);
        self
    }

    /// Sets the explanation under the title (translatable).
    pub fn subtitle(mut self, subtitle: Msg) -> Self {
        self.0.subtitle = Some(subtitle);
        self
    }

    /// Sets the section of the page the setting is shown in (translatable), e.g. "Touchpad".
    pub fn section(mut self, section: Msg) -> Self {
        self.0.section = section;
        self
    }

    /// Shows the setting in the group with `id` and `title` (translatable), e.g.
    /// `windows.focused`, "Focused window". Every setting of a directive with several values
    /// names the same group.
    pub fn group(mut self, id: &'static str, title: Msg) -> Self {
        self.0.group = Some(SettingGroup { id, title });
        self
    }

    /// The range and step of the slider of a number setting, if narrower than the values the
    /// setting accepts (which stay valid, e.g. typed into the row's number field).
    pub fn slider(mut self, min: f64, max: f64, step: f64) -> Self {
        self.0.slider = Some(Slider { min, max, step });
        self
    }

    /// Gives a number setting a field with buttons for less and more instead of a slider, as each
    /// step changes what the page shows below it.
    pub fn number_field(mut self) -> Self {
        self.0.number_control = NumberControl::Field;
        self
    }

    /// Sets extra search terms and synonyms (translatable), beyond the words of the title.
    pub fn keywords(mut self, keywords: &'static [Msg]) -> Self {
        self.0.keywords = keywords;
        self
    }

    /// Sets what the setting applies to. The default is [`Scope::Global`].
    pub fn scope(mut self, scope: Scope) -> Self {
        self.0.scope = scope;
        self
    }

    /// Sets how a change takes effect. The default is [`Apply::Live`].
    pub fn apply(mut self, apply: Apply) -> Self {
        self.0.apply = apply;
        self
    }

    /// Records that the setting needs at least this sway.
    pub fn min_sway(mut self, version: SwayVersion) -> Self {
        self.0.requirements.min_sway = version;
        self
    }

    /// Records that the setting only works on SwayFX, at least `version`.
    pub fn swayfx_only(mut self, version: SwayFxVersion) -> Self {
        self.0.requirements.min_swayfx = Some(version);
        self
    }

    /// Records the programs that must be installed for the setting to work.
    pub fn requires_tools(mut self, tools: &'static [&'static str]) -> Self {
        self.0.requirements.tools = tools;
        self
    }

    /// Records the programs of which one must be installed for the setting to work.
    pub fn requires_one_of(mut self, tools: &'static [&'static str]) -> Self {
        self.0.requirements.one_of = tools;
        self
    }

    /// Records that the setting only matters while the setting `key` is set as `when` says (on
    /// the same page, before this one). The app greys the row out otherwise; the value is still
    /// stored and generated.
    pub fn depends_on(mut self, key: &'static str, when: When) -> Self {
        self.0.dependency = Some(Dependency { key, when });
        self
    }

    /// Has the settings that depend on this one say `first` while it is the choice `id`, where
    /// the page shows it in words of its own: without a bar there is no row “Bar program” to
    /// find, only the button that sets one up.
    pub fn first(mut self, id: &'static str, first: Msg) -> Self {
        self.0.first = Some((id, first));
        self
    }

    /// Maps the setting to a sway directive: `directive` names it for conflict detection, `file`
    /// is the generated file its config lines go to, `render` builds the commands, and `read`
    /// reads the setting's value back from a line of the user's config.
    ///
    /// Settings that are values of the same directive (the five colors of `client.focused`) pass
    /// the same `directive`, `file` and `render`, which reads all of them; each has its own
    /// `read`, and they form a [group](SettingBuilder::group).
    pub fn sway(
        mut self,
        directive: Directive,
        file: ConfigFile,
        render: RenderFn,
        read: ReadFn,
    ) -> Self {
        self.0.sway = Some(SwayMapping {
            directive,
            file,
            render,
            read,
        });
        self
    }

    /// Says which lines of the setting's directive set it, where some leave it as it was.
    pub fn set_only_if(mut self, sets: fn(&[String]) -> bool) -> Self {
        self.0.set_only_if = Some(sets);
        self
    }

    /// Records another line that decides the setting: `read` gives the value, or `None` for a
    /// line that leaves this one alone. Conflicts with it are found like those with the
    /// setting's own directive.
    pub fn also_set_by(
        mut self,
        directive: Directive,
        read: fn(&[String]) -> Option<Result<Value, ReadError>>,
    ) -> Self {
        self.0.also.push(Also {
            directive,
            read,
            always: false,
        });
        self
    }

    /// [`SettingBuilder::also_set_by`] for a line that decides wherever it stands.
    pub fn always_set_by(
        mut self,
        directive: Directive,
        read: fn(&[String]) -> Option<Result<Value, ReadError>>,
    ) -> Self {
        self.0.also.push(Also {
            directive,
            read,
            always: true,
        });
        self
    }

    /// Records a setting whose values only fit some values of this one (the variants of the
    /// layouts): when a risky change tries both, `key` is sent at its default before this
    /// setting's new value and the new value of `key`, so no command in between pairs values that
    /// don't fit together.
    pub fn clears_first(mut self, key: &'static str) -> Self {
        self.0.clears_first = Some(key);
        self
    }

    /// Sends the commands of `render` over IPC after the setting's own, at best, to bring an open
    /// instance up to date (see [`Setting::open_instance`]).
    pub fn open_instance(mut self, render: RenderFn) -> Self {
        self.0.open_instance = Some(render);
        self
    }

    /// Makes a value of the setting take the place of `key` for its instance (see
    /// [`Setting::overrides`]).
    pub fn overrides(mut self, key: &'static str) -> Self {
        self.0.overrides = Some(key);
        self
    }

    /// Sets the hint an empty text field shows (translatable).
    pub fn placeholder(mut self, placeholder: Msg) -> Self {
        self.0.placeholder = Some(placeholder);
        self
    }

    /// Stores a value only for one device or output at a time (see
    /// [`Setting::is_one_at_a_time`]).
    pub fn one_at_a_time(mut self) -> Self {
        self.0.one_at_a_time = true;
        self
    }

    /// Makes the setting one of outputs that sets a display up: [`Scope::PerOutput`] and
    /// [`Setting::sets_up_display`].
    pub fn sets_up_display(mut self) -> Self {
        self.0.scope = Scope::PerOutput;
        self.0.sets_up_display = true;
        self
    }

    /// Checks text values with `check` too, beyond their type.
    pub fn check_text(mut self, check: TextCheck) -> Self {
        self.0.check_text = Some(check);
        self
    }

    /// What its text holds, if not plain text ([`Setting::runs_commands`]).
    pub fn holds(mut self, what: Holds) -> Self {
        self.0.holds = what;
        self
    }

    /// Stores new values in the host overlay, also for a whole input type
    /// ([`Setting::host_by_default`]).
    pub fn host_by_default(mut self) -> Self {
        self.0.host_by_default = true;
        self
    }

    /// Sets the unit of a number setting ([`Setting::unit`]).
    pub fn unit(mut self, unit: Unit) -> Self {
        self.0.unit = Some(unit);
        self
    }

    /// Records that the text is a description of a font of `kind` ([`Setting::font`]).
    pub fn font(mut self, kind: Font) -> Self {
        self.0.font = Some(kind);
        self
    }

    /// Copies the value to the GSettings `key` of `schema` ([`Setting::gsettings`]).
    pub fn gsettings(mut self, schema: &'static str, key: &'static str) -> Self {
        self.0.gsettings = Some(GSettingsKey { schema, key });
        self
    }

    /// Writes the variables `write` makes from the value into Sway Things' environment.d file
    /// ([`Setting::environment`]); the setting owns `names` (a name ending in `*` stands for
    /// every name it starts).
    pub fn environment(mut self, names: &'static [&'static str], write: EnvironmentFn) -> Self {
        self.0.environment = Some(EnvironmentMapping { names, write });
        self
    }

    /// The finished setting.
    pub fn build(self) -> Setting {
        self.0
    }
}
