// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The automatic style: light by day and dark at night, from sunset to sunrise ([`super::sun`]) or
//! at fixed times.
//!
//! What the apps read is written to GSettings, the style and the GTK theme together
//! ([`Schedule::values_now`]): when a setting changes, by `sway-things hook style` at every start and
//! reload of sway, and by a timer of the systemd user manager that runs the same hook when the
//! style turns ([`follow`]). Fixed times are a timer that comes back every day, in local time.
//! Sunset and sunrise differ each day, so the hook starts the timer for the next one each time.
//! Without systemd, the style turns only at a start or reload of sway.
//!
//! darkman does the same job. While it runs ([`darkman_runs`]), the hook changes nothing.

use std::ffi::OsStr;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};

use jiff::civil::Time;
use jiff::tz::TimeZone;
use jiff::{RoundMode, SignedDuration, Timestamp, TimestampRound, ToSpan, Unit, ZonedDateTime};

use super::sun;
use crate::gsettings::{self, GSettingsError, GSettingsStore};
use crate::i18n::Text;
use crate::msg;
use crate::night_light::{self, Coordinates, zone_location};
use crate::registry::look::{
    DARK, DARK_FROM, DARK_TO, GTK_THEME, GTK_THEME_DARK, GTK_THEME_LIGHT, LIGHT, SCHEDULE, STYLE,
    follows_the_time,
};
use crate::registry::night_light::{LATITUDE, LOCATION, LONGITUDE, parse_time};
use crate::registry::{Registry, Setting, Value};
use crate::state::State;
use crate::systemd;

/// Every setting the automatic style follows: its own, and the location entered by hand for the
/// night light.
pub const KEYS: [&str; 10] = [
    STYLE,
    SCHEDULE,
    DARK_FROM,
    DARK_TO,
    GTK_THEME,
    GTK_THEME_LIGHT,
    GTK_THEME_DARK,
    LOCATION,
    LATITUDE,
    LONGITUDE,
];

/// What the names of its timers start with. Each timer has a name of its own: the hook it runs
/// starts the next one while its own service still has its name.
const UNIT: &str = "sway-things-style";

/// What the hook needs of this process: sway's socket, and where the settings are.
const VARIABLES: [&str; 4] = ["SWAYSOCK", "XDG_CONFIG_HOME", "XDG_STATE_HOME", "TZ"];

/// How long after it looked for a sunset or sunrise that doesn't come, as in the polar summer, the
/// hook looks again.
const LOOK_AGAIN: SignedDuration = SignedDuration::from_hours(24);

/// How far ahead a timer is at least: systemd never runs one whose time has passed.
const AHEAD: SignedDuration = SignedDuration::from_secs(2);

/// When the automatic style turns.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Turns {
    /// Dark from sunset to sunrise, at the place entered by hand or that of the time zone.
    Sunset(Option<Coordinates>),
    /// Dark from the first time to the second one.
    Times(Time, Time),
}

/// The automatic style as set.
#[derive(Debug, Clone, PartialEq)]
pub struct Schedule {
    /// When it turns.
    pub turns: Turns,
    /// The GTK theme while it is light.
    pub light_theme: String,
    /// The GTK theme while it is dark.
    pub dark_theme: String,
}

/// The automatic style at a moment.
#[derive(Debug, Clone, PartialEq)]
pub struct Moment {
    /// Whether it is dark.
    pub dark: bool,
    /// When it turns next. `None` if the sun neither rises nor sets within a day.
    pub next: Option<ZonedDateTime>,
}

impl Moment {
    /// The time of day it turns next, `HH:MM`.
    pub fn until(&self) -> Option<String> {
        let next = self.next.as_ref()?;
        Some(next.strftime("%H:%M").to_string())
    }
}

/// Why the style can't follow the time.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Problem {
    /// The time zone (named, if known) has no place in the database, as UTC.
    NoLocation(Option<String>),
    /// It would turn dark and light at the same time.
    SameTimes,
}

impl Problem {
    /// What is wrong, to show.
    pub fn text(&self) -> Text {
        match self {
            Self::NoLocation(Some(zone)) => Text::new(msg!(
                "The time zone {zone} has no place to take sunset and sunrise from. Use fixed \
                 times."
            ))
            .arg("zone", zone),
            Self::NoLocation(None) => Text::new(msg!(
                "The time zone isn't known, so sunset and sunrise can't be worked out. Use fixed \
                 times."
            )),
            Self::SameTimes => Text::new(msg!(
                "It can't turn dark and light at the same time. Set two different times."
            )),
        }
    }
}

/// The time of day the setting `key` holds in `value`.
fn time_of(value: &Value) -> Option<Time> {
    let Value::Text(text) = value else {
        return None;
    };
    let (hour, minute) = parse_time(text)?;
    Time::new(i8::try_from(hour).ok()?, i8::try_from(minute).ok()?, 0, 0).ok()
}

impl Schedule {
    /// The automatic style in `state`, `None` unless it is chosen.
    pub fn of(state: &State) -> Option<Self> {
        Self::read(|key| state.get(key, None).cloned())
    }

    /// The automatic style with the values `value` gives for the keys, the defaults where it gives
    /// none. `None` unless it is chosen.
    pub fn read(value: impl Fn(&str) -> Option<Value>) -> Option<Self> {
        if !follows_the_time(STYLE, value(STYLE).as_ref()) {
            return None;
        }
        let default = |key: &str| Registry::builtin().get(key).map(Setting::default_value);
        let text = |key: &str| match value(key).or_else(|| default(key)) {
            Some(Value::Text(text) | Value::Choice(text)) => text,
            _ => String::new(),
        };
        let time = |key: &str| {
            value(key)
                .as_ref()
                .and_then(time_of)
                .or_else(|| default(key).as_ref().and_then(time_of))
                .unwrap_or_default()
        };
        let turns = if text(SCHEDULE) == "times" {
            Turns::Times(time(DARK_FROM), time(DARK_TO))
        } else {
            Turns::Sunset(night_light::Settings::read(&value).custom)
        };
        Some(Self {
            turns,
            light_theme: text(GTK_THEME_LIGHT),
            dark_theme: text(GTK_THEME_DARK),
        })
    }

    /// Whether it is dark now, and when it turns next.
    ///
    /// # Errors
    ///
    /// The [`Problem`] that keeps it from following the time.
    pub fn now(&self) -> Result<Moment, Problem> {
        self.at(&ZonedDateTime::now())
    }

    /// Whether it is dark at `now`, in its time zone, and when it turns next.
    ///
    /// # Errors
    ///
    /// The [`Problem`] that keeps it from following the time.
    pub fn at(&self, now: &ZonedDateTime) -> Result<Moment, Problem> {
        match self.turns {
            Turns::Sunset(custom) => {
                let place = custom.map_or_else(zone_location, Ok);
                let place = place.map_err(Problem::NoLocation)?;
                let next = sun::next(place, now.timestamp());
                Ok(Moment {
                    dark: !sun::is_up(place, now.timestamp()),
                    next: next.map(|next| next.to_zoned_datetime(now.time_zone().clone())),
                })
            }
            Turns::Times(from, to) if from == to => Err(Problem::SameTimes),
            Turns::Times(from, to) => {
                let time = now.time();
                let dark = if from < to {
                    (from..to).contains(&time)
                } else {
                    time >= from || time < to
                };
                let turn = if dark { to } else { from };
                let next = [0, 1].into_iter().find_map(|days| {
                    let date = now.date().checked_add(days.days()).ok()?;
                    let next = date
                        .to_datetime(turn)
                        .to_zoned_datetime(now.time_zone().clone());
                    next.ok().filter(|next| next > now)
                });
                Ok(Moment { dark, next })
            }
        }
    }

    /// The style and the GTK theme it is time for at `now`, by the keys of their settings. Nothing
    /// if it can't follow the time.
    fn values(&self, now: &ZonedDateTime) -> Vec<(&'static str, Value)> {
        let Ok(moment) = self.at(now) else {
            return Vec::new();
        };
        let (style, theme) = if moment.dark {
            (DARK, &self.dark_theme)
        } else {
            (LIGHT, &self.light_theme)
        };
        vec![
            (STYLE, Value::Choice(style.to_owned())),
            (GTK_THEME, Value::Text(theme.clone())),
        ]
    }

    /// The style and the GTK theme it is time for now, by the keys of their settings.
    pub fn values_now(&self) -> Vec<(&'static str, Value)> {
        self.values(&ZonedDateTime::now())
    }

    /// Writes the style and the GTK theme it is time for at `now` to `store`. Returns the errors of
    /// the keys that couldn't be written.
    pub fn write(&self, store: &dyn GSettingsStore, now: &ZonedDateTime) -> Vec<GSettingsError> {
        self.values(now)
            .iter()
            .filter_map(|(key, value)| {
                let setting = Registry::builtin().get(key)?;
                gsettings::copy(store, setting, Some(value)).err()
            })
            .collect()
    }

    /// When its timer runs after `now`, as options of `systemd-run`: in full seconds, never before
    /// the turn, and not before `earliest`.
    fn when(&self, now: &ZonedDateTime, earliest: Timestamp) -> Result<Vec<String>, Problem> {
        let moment = self.at(now)?;
        Ok(match self.turns {
            Turns::Times(from, to) => [from, to]
                .map(|time| format!("--on-calendar=*-*-* {}", time.strftime("%H:%M:%S")))
                .to_vec(),
            Turns::Sunset(_) => {
                let next = moment.next.map(|next| next.timestamp());
                let next = next.unwrap_or_else(|| {
                    let again = now.timestamp().checked_add(LOOK_AGAIN);
                    again.unwrap_or(Timestamp::MAX)
                });
                let next = next.max(earliest);
                // Cutting the fraction off would run it before the turn.
                let up = TimestampRound::new()
                    .smallest(Unit::Second)
                    .mode(RoundMode::Ceil);
                let utc = next
                    .round(up)
                    .unwrap_or(next)
                    .to_zoned_datetime(TimeZone::UTC);
                vec![format!(
                    "--on-calendar={} UTC",
                    utc.strftime("%Y-%m-%d %H:%M:%S")
                )]
            }
        })
    }
}

/// The time now, in the time zone of the computer.
pub fn clock() -> ZonedDateTime {
    ZonedDateTime::now()
}

/// Starts the timer that turns the style as `schedule` says, in place of the one that runs, or only
/// stops that one for `None`. Nothing without a systemd user manager. `program` is `sway-things`.
/// `now` is the moment the style was written for: a turn since then is caught up on at once.
///
/// # Errors
///
/// Why the style can't follow the time, or the message of `systemd-run`.
pub async fn follow(
    schedule: Option<&Schedule>,
    program: &Path,
    now: &ZonedDateTime,
) -> Result<(), Text> {
    if !systemd::has_timers() {
        return Ok(());
    }
    systemd::stop_timers(&format!("{UNIT}-*.timer")).await;
    let Some(schedule) = schedule else {
        return Ok(());
    };
    let clock = Timestamp::now();
    let earliest = clock.checked_add(AHEAD).unwrap_or(clock);
    let when = schedule
        .when(now, earliest)
        .map_err(|problem| problem.text())?;
    let unit = format!("{UNIT}-{}", clock.as_millisecond());
    let command = [program.as_os_str(), OsStr::new("hook"), OsStr::new("style")];
    systemd::start_timer(&unit, &when, &VARIABLES, &command)
        .await
        .map_err(|error| Text::new(msg!("the timer can't be started: {error}")).arg("error", error))
}

/// Whether something takes connections at the socket `path`.
async fn answers(path: PathBuf) -> bool {
    blocking::unblock(move || UnixStream::connect(path).is_ok()).await
}

/// Whether the sway of `$SWAYSOCK` is gone: a timer can outlive the session that started it, and
/// the style is none of its business in another desktop then.
pub async fn session_is_gone() -> bool {
    match std::env::var_os("SWAYSOCK") {
        Some(socket) => !answers(socket.into()).await,
        None => true,
    }
}

/// Whether darkman runs: its socket (since 2.1) takes a connection, or its name is on the session
/// bus.
pub async fn darkman_runs() -> bool {
    let socket = std::env::var_os("XDG_RUNTIME_DIR")
        .map(|dir| PathBuf::from(dir).join("darkman").join("control.sock"));
    if let Some(socket) = socket
        && answers(socket).await
    {
        return true;
    }
    let asked = async {
        let bus = zbus::Connection::session().await.ok()?;
        let dbus = zbus::fdo::DBusProxy::new(&bus).await.ok()?;
        let name = zbus::names::BusName::from_static_str(DARKMAN).ok()?;
        dbus.name_has_owner(name).await.ok()
    };
    asked.await.unwrap_or(false)
}

/// darkman's name on the session bus.
const DARKMAN: &str = "nl.whynothugo.darkman";

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use jiff::ZonedDateTime;

    use super::{Problem, Schedule, Turns};
    use crate::night_light::Coordinates;
    use crate::registry::Value;

    /// The schedule with these settings, all of them texts and choices.
    fn schedule(settings: &[(&str, &str)]) -> Option<Schedule> {
        let settings: BTreeMap<&str, &str> = settings.iter().copied().collect();
        Schedule::read(|key| {
            let text = (*settings.get(key)?).to_owned();
            Some(match key {
                "look.style" | "look.schedule" => Value::Choice(text),
                _ => Value::Text(text),
            })
        })
    }

    fn times(from: &str, to: &str) -> Schedule {
        schedule(&[
            ("look.style", "auto"),
            ("look.schedule", "times"),
            ("look.dark_from", from),
            ("look.dark_to", to),
        ])
        .unwrap()
    }

    fn berlin() -> Schedule {
        Schedule {
            turns: Turns::Sunset(Some(Coordinates {
                latitude: 52.5,
                longitude: 13.37,
            })),
            light_theme: "Adwaita".to_owned(),
            dark_theme: "Adwaita-dark".to_owned(),
        }
    }

    fn now(text: &str) -> ZonedDateTime {
        format!("{text}[Europe/Berlin]").parse().unwrap()
    }

    /// Whether it is dark at `at`, and when it turns next, to the minute.
    fn moment(schedule: &Schedule, at: &str) -> (bool, String) {
        let moment = schedule.at(&now(at)).unwrap();
        let next = moment.next.unwrap();
        (moment.dark, next.strftime("%Y-%m-%d %H:%M").to_string())
    }

    #[test]
    fn only_the_automatic_style_has_a_schedule() {
        assert_eq!(schedule(&[]), None);
        assert_eq!(schedule(&[("look.style", "prefer-dark")]), None);
        let automatic = schedule(&[("look.style", "auto")]).unwrap();
        assert_eq!(automatic.turns, Turns::Sunset(None));
        assert_eq!(automatic.light_theme, "Adwaita");
        assert_eq!(automatic.dark_theme, "Adwaita-dark");
    }

    #[test]
    fn fixed_times_span_midnight_or_not() {
        let night = times("20:00", "07:00");
        let next = |day: &str| (true, format!("2026-12-{day} 07:00"));
        assert_eq!(moment(&night, "2026-12-29T20:00:00"), next("30"));
        assert_eq!(moment(&night, "2026-12-29T06:59:59"), next("29"));
        let day = (false, "2026-12-29 20:00".to_owned());
        assert_eq!(moment(&night, "2026-12-29T07:00:00"), day);
        assert_eq!(moment(&night, "2026-12-29T19:59:59"), day);

        let noon = times("12:00", "13:30");
        assert_eq!(
            moment(&noon, "2026-12-29T12:30:00"),
            (true, "2026-12-29 13:30".to_owned())
        );
        assert_eq!(
            moment(&noon, "2026-12-29T13:30:00"),
            (false, "2026-12-30 12:00".to_owned())
        );
    }

    #[test]
    fn the_same_time_twice_is_a_problem_and_writes_nothing() {
        let same = times("08:00", "08:00");
        let now = now("2026-12-29T12:00:00");
        assert_eq!(same.at(&now), Err(Problem::SameTimes));
        assert_eq!(same.when(&now, now.timestamp()), Err(Problem::SameTimes));
        assert_eq!(same.values(&now), []);
    }

    #[test]
    fn the_timer_of_fixed_times_comes_back_and_that_of_the_sun_runs_once() {
        let at = now("2026-12-21T12:00:00");
        assert_eq!(
            times("20:00", "7:05").when(&at, at.timestamp()).unwrap(),
            [
                "--on-calendar=*-*-* 20:00:00",
                "--on-calendar=*-*-* 07:05:00"
            ]
        );
        let sunset = berlin().when(&at, at.timestamp()).unwrap();
        assert_eq!(sunset.len(), 1);
        assert!(
            sunset[0].starts_with("--on-calendar=2026-12-21 14:5") && sunset[0].ends_with(" UTC"),
            "{sunset:?}"
        );
    }

    /// The time in the only option of `when`.
    fn printed(when: &[String]) -> jiff::Timestamp {
        let text = when[0].strip_prefix("--on-calendar=").unwrap();
        let text = text.strip_suffix(" UTC").unwrap().replace(' ', "T");
        format!("{text}Z").parse().unwrap()
    }

    #[test]
    fn the_timer_never_runs_before_the_sun_has_turned() {
        let schedule = berlin();
        let mut at = now("2027-01-01T00:00:00");
        for _ in 0..730 {
            let dark = schedule.at(&at).unwrap().dark;
            let runs = printed(&schedule.when(&at, at.timestamp()).unwrap());
            at = runs.to_zoned_datetime(at.time_zone().clone());
            assert_eq!(schedule.at(&at).unwrap().dark, !dark, "{at}");
        }
    }

    #[test]
    fn a_turn_that_passed_meanwhile_is_caught_up_on() {
        let before = now("2026-12-21T12:00:00");
        let late = now("2026-12-21T18:00:00.5").timestamp();
        let runs = printed(&berlin().when(&before, late).unwrap());
        assert_eq!(runs, now("2026-12-21T18:00:01").timestamp());
    }

    #[test]
    fn where_the_sun_does_not_set_it_looks_again_a_day_later() {
        let mut schedule = berlin();
        schedule.turns = Turns::Sunset(Some(Coordinates {
            latitude: 69.65,
            longitude: 18.96,
        }));
        let at = now("2026-06-21T12:00:00");
        let moment = schedule.at(&at).unwrap();
        assert!(!moment.dark);
        assert_eq!(moment.next, None);
        assert_eq!(
            schedule.when(&at, at.timestamp()).unwrap(),
            ["--on-calendar=2026-06-22 10:00:00 UTC"]
        );
    }

    #[test]
    fn the_style_and_the_theme_turn_together() {
        let values = |style: &str, theme: &str| {
            vec![
                ("look.style", Value::Choice(style.to_owned())),
                ("look.gtk_theme", Value::Text(theme.to_owned())),
            ]
        };
        assert_eq!(
            berlin().values(&now("2026-12-21T12:00:00")),
            values("prefer-light", "Adwaita")
        );
        assert_eq!(
            berlin().values(&now("2026-12-21T17:00:00")),
            values("prefer-dark", "Adwaita-dark")
        );
    }
}
