// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Taking turns: the current picture of an output's collection, and what changes it.
//!
//! The `bg` line of an output with a collection names a symbolic link in the state folder
//! ([`Paths::wallpaper_link`](crate::paths::Paths::wallpaper_link)), which points at the current
//! picture. The generated config stays the same while the pictures change, and sway shows the
//! current picture at login and after a reload. The time of the last change is the link's own
//! modification time.
//!
//! The next picture is shown by `sway-things wallpaper next`: the link moves on, and the `bg`
//! command goes to sway, which starts swaybg again. Sway Things runs no process of its own (no
//! daemon): the generated config runs `sway-things hook wallpaper` at login ([`login`]), which
//! changes the picture of every output with a collection if its time has come and starts a
//! systemd user timer for collections that change daily or after an interval. A daily collection
//! changes with the local date: at the first login of a day, or when the hourly timer runs past
//! midnight. Without systemd, pictures change at login only.

use std::collections::BTreeSet;
use std::ffi::{OsStr, OsString};
use std::fmt;
use std::hash::{BuildHasher, Hasher};
use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use jiff::Timestamp;
use jiff::civil::Date;
use jiff::tz::TimeZone;

use super::before;
use super::collection::{COLLECTION, Change, Collection, Order, home, is_picture, pictures_in};
use crate::command::{SwayCmd, Target};
use crate::i18n::Text;
use crate::ipc::{Client, IpcError};
use crate::live::Live;
use crate::msg;
use crate::paths::escape;
use crate::registry::{Registry, RenderError, Value};
use crate::state::State;
use crate::systemd::{self, stop_timers};

/// The name of the timer and service units, for every output; one output's add
/// `-<identifier>`, [escaped](escape).
const UNIT: &str = "sway-things-wallpaper";

/// A login this little before the end of an interval changes the picture already.
const SLACK: Duration = Duration::from_secs(5 * 60);

/// `exec sway-things hook wallpaper`: the config line that shows the current picture of every
/// output's collection at login and starts their timers ([`login`]). It runs once, when sway
/// starts: a reload would move on a collection that changes at login. It names no output, so no
/// identifier of a screen reaches the shell that runs the line.
pub(crate) fn start_command() -> SwayCmd {
    crate::command::hook_at_start(crate::command::Hook::Wallpaper)
}

/// The picture `link` points at.
pub fn current(link: &Path) -> Option<PathBuf> {
    std::fs::read_link(link).ok()
}

/// When `link` last changed.
fn changed_at(link: &Path) -> Option<SystemTime> {
    std::fs::symlink_metadata(link).ok()?.modified().ok()
}

/// The picture after `current` (`onward`) or before it in the order of `all`, among the `turns` that
/// aren't left out. Without `current`, the first of them.
fn in_order<'a>(
    all: &[PathBuf],
    turns: &'a [PathBuf],
    current: Option<&Path>,
    onward: bool,
) -> Option<&'a PathBuf> {
    let at = |picture: &Path| all.iter().position(|other| other == picture);
    let Some(current) = current.and_then(at) else {
        return turns.first();
    };
    if onward {
        turns
            .iter()
            .find(|turn| at(turn).is_some_and(|at| at > current))
            .or_else(|| turns.first())
    } else {
        turns
            .iter()
            .rfind(|turn| at(turn).is_some_and(|at| at < current))
            .or_else(|| turns.last())
    }
}

/// The picture after `current` among `turns`, the pictures of `all` that aren't left out. `random`
/// picks it for [`Order::Shuffle`]: never the current one, unless it is the only one.
fn choose<'a>(
    all: &[PathBuf],
    turns: &'a [PathBuf],
    current: Option<&Path>,
    order: Order,
    random: u64,
) -> Option<&'a PathBuf> {
    match order {
        Order::InOrder => in_order(all, turns, current, true),
        Order::Shuffle => {
            let others: Vec<&PathBuf> = turns
                .iter()
                .filter(|picture| Some(picture.as_path()) != current)
                .collect();
            if others.is_empty() {
                return turns.first();
            }
            let index = usize::try_from(random % others.len() as u64).unwrap_or(0);
            others.get(index).copied()
        }
    }
}

/// A number that differs from call to call.
pub(crate) fn random() -> u64 {
    let mut hasher = std::collections::hash_map::RandomState::new().build_hasher();
    if let Ok(since) = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH) {
        hasher.write_u128(since.as_nanos());
    }
    hasher.finish()
}

/// Points `link` at `picture`, atomically: a new link replaces the old one.
///
/// # Errors
///
/// The error of the operating system if the folder or the link can't be made.
pub fn point(link: &Path, picture: &Path) -> io::Result<()> {
    let (Some(dir), Some(name)) = (link.parent(), link.file_name()) else {
        return Err(io::Error::from(io::ErrorKind::InvalidInput));
    };
    std::fs::create_dir_all(dir)?;
    let mut staged = OsString::from(".");
    staged.push(name);
    staged.push(format!(".{}", std::process::id()));
    let staged = dir.join(staged);
    match std::fs::remove_file(&staged) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
        _ => {}
    }
    std::os::unix::fs::symlink(picture, &staged)?;
    std::fs::rename(&staged, link).inspect_err(|_| crate::atomic::remove_leftover(&staged))
}

/// Why the picture would change now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Moment {
    /// The session starts (`hook wallpaper`).
    Login,
    /// The timer fired (`wallpaper next --due`).
    Timer,
    /// The user asked for the next picture.
    Now,
}

/// Whether the picture of a collection that changes at `change`, and last changed at `changed`,
/// changes at `moment`. A daily collection changes once the date in `zone` differs from the date
/// of the last change; an interval once it has passed.
pub fn is_due(
    change: Change,
    changed: Option<SystemTime>,
    now: SystemTime,
    moment: Moment,
    zone: &TimeZone,
) -> bool {
    match (moment, change) {
        // The timer of an interval fires when the interval has passed.
        (Moment::Now, _) | (Moment::Login, Change::Login) | (Moment::Timer, Change::Every(_)) => {
            true
        }
        (Moment::Timer, Change::Login) | (Moment::Login | Moment::Timer, Change::Never) => false,
        (Moment::Login | Moment::Timer, Change::Daily) => {
            match changed.map(|changed| (date(changed, zone), date(now, zone))) {
                Some((Some(changed), Some(today))) => changed != today,
                _ => true,
            }
        }
        (Moment::Login, Change::Every(period)) => changed.is_none_or(|changed| {
            now.duration_since(changed).unwrap_or_default() + SLACK >= period
        }),
    }
}

/// The date of `time` in `zone`.
fn date(time: SystemTime, zone: &TimeZone) -> Option<Date> {
    let timestamp = Timestamp::try_from(time).ok()?;
    Some(zone.to_datetime(timestamp).date())
}

/// An output, or every output, that shows a collection.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shown {
    /// The output; `None` for every output.
    pub output: Option<String>,
    /// The collection.
    pub collection: Collection,
}

/// The outputs that show a collection, by the stored values of `state`: every output first.
pub fn shown(state: &State) -> Vec<Shown> {
    state
        .entries()
        .into_iter()
        .filter(|entry| entry.setting.key() == COLLECTION)
        .filter_map(|entry| match entry.value {
            Value::Text(name) if !name.is_empty() => Some(Shown {
                output: entry.device.map(ToOwned::to_owned),
                collection: Collection::load(state, name),
            }),
            _ => None,
        })
        .collect()
}

/// The collection `output` shows (`None`: every output), if it has one of its own.
pub fn shown_on(state: &State, output: Option<&str>) -> Option<Shown> {
    shown(state)
        .into_iter()
        .find(|shown| shown.output.as_deref() == output)
}

/// Makes sure the link of every output with a collection points at a picture of it, before the
/// config names the link: a link that is missing, broken or points elsewhere moves on to the
/// next picture. A collection without pictures is skipped.
///
/// # Blocking
///
/// Reads the folders of the collections.
///
/// # Errors
///
/// The first error of the operating system; the other links are made anyway.
pub fn prepare(state: &State) -> io::Result<()> {
    let home = home();
    let mut result = Ok(());
    for shown in shown(state) {
        let link = state.paths().wallpaper_link(shown.output.as_deref());
        let all = Collection::all_pictures(&shown.collection, home.as_deref());
        // One that is left out stays until its time is over.
        let current = current(&link).filter(|current| all.contains(current));
        if current.is_some() {
            continue;
        }
        let turns = Collection::pictures(&shown.collection, home.as_deref());
        if let Some(picture) = choose(&all, &turns, None, shown.collection.order, random())
            && let Err(error) = point(&link, picture)
            && result.is_ok()
        {
            result = Err(error);
        }
    }
    result
}

/// Shows the next picture of the collection of `output` (`None`: every output) if it is due at
/// `moment`: moves the link on and sends the `bg` command. Returns the picture, or `None` if
/// nothing changed. The folders are read on the blocking thread pool.
///
/// # Errors
///
/// [`CycleError`] if the output has no collection, the link can't be moved, or sway rejects the
/// command.
pub(crate) async fn next(
    client: Option<&mut Client>,
    state: &State,
    output: Option<&str>,
    moment: Moment,
) -> Result<Option<PathBuf>, CycleError> {
    let shown = shown_on(state, output).ok_or(CycleError::NoCollection)?;
    let link = state.paths().wallpaper_link(output);
    let current = current(&link);
    let collection = shown.collection.clone();
    let (all, turns) = blocking::unblock(move || {
        let home = home();
        let all = collection.all_pictures(home.as_deref());
        let turns = collection.taking_turns(&all, home.as_deref());
        (all, turns)
    })
    .await;
    let still_there = current.as_ref().filter(|current| all.contains(current));
    if still_there.is_some()
        && !is_due(
            shown.collection.change,
            changed_at(&link),
            SystemTime::now(),
            moment,
            &TimeZone::system(),
        )
    {
        return Ok(None);
    }
    let Some(picture) = choose(
        &all,
        &turns,
        current.as_deref(),
        shown.collection.order,
        random(),
    ) else {
        return Err(CycleError::NoPictures);
    };
    let picture = picture.clone();
    point(&link, &picture).map_err(CycleError::Io)?;
    before::remember(state.paths().wallpaper_before(output), current).await;
    if let Some(client) = client {
        show(client, state, output).await?;
    }
    Ok(Some(picture))
}

/// The picture `output` (`None`: every output) goes back to: the one it showed before, or for a
/// collection in order the one before in that order.
///
/// # Blocking
///
/// Reads the folders of the collection.
pub(super) fn picture_before(state: &State, output: Option<&str>) -> Option<PathBuf> {
    let collection = shown_on(state, output)?.collection;
    let current = current(&state.paths().wallpaper_link(output));
    let home = home();
    let all = collection.all_pictures(home.as_deref());
    let turns = collection.taking_turns(&all, home.as_deref());
    match collection.order {
        Order::InOrder => in_order(&all, &turns, current.as_deref(), false)
            .filter(|picture| Some(picture.as_path()) != current.as_deref())
            .cloned(),
        Order::Shuffle => before::last(&state.paths().wallpaper_before(output), |picture| {
            turns.iter().any(|other| other == picture) && Some(picture) != current.as_deref()
        }),
    }
}

/// Goes back to the picture before the current one of the collection of `output` (`None`: every
/// output). Returns the picture, or `None` if there is none before.
///
/// # Errors
///
/// Those of [`next`].
pub(crate) async fn previous(
    client: Option<&mut Client>,
    state: &State,
    output: Option<&str>,
) -> Result<Option<PathBuf>, CycleError> {
    if shown_on(state, output).is_none() {
        return Err(CycleError::NoCollection);
    }
    let before = {
        let (state, output) = (state.clone(), output.map(ToOwned::to_owned));
        blocking::unblock(move || picture_before(&state, output.as_deref())).await
    };
    let Some(picture) = before else {
        return Ok(None);
    };
    point(&state.paths().wallpaper_link(output), &picture).map_err(CycleError::Io)?;
    before::forget_from(state.paths().wallpaper_before(output), picture.clone()).await;
    if let Some(client) = client {
        show(client, state, output).await?;
    }
    Ok(Some(picture))
}

/// Shows `entry` of the collection of `output` (`None`: every output) now: a picture, or the
/// first picture of a folder by name. The link points at it, so the collection goes on from
/// there. The timer isn't touched, so the next one comes when it would have come anyway. Returns
/// the picture. The folders are read on the blocking thread pool.
///
/// # Errors
///
/// [`CycleError::NoCollection`] if the output shows no collection, [`CycleError::NoPicture`]
/// if `entry` is no picture of it or a folder without pictures, and those of the link and of
/// sway as for [`next`].
pub(crate) async fn show_picture(
    client: Option<&mut Client>,
    state: &State,
    output: Option<&str>,
    entry: &Path,
) -> Result<PathBuf, CycleError> {
    let shown = shown_on(state, output).ok_or(CycleError::NoCollection)?;
    let entry = entry.to_path_buf();
    let picture = blocking::unblock(move || {
        let pictures = shown.collection.all_pictures(home().as_deref());
        first_picture(&entry)
            .filter(|picture| pictures.contains(picture))
            .ok_or_else(|| entry.is_dir())
    })
    .await
    .map_err(CycleError::NoPicture)?;
    let link = state.paths().wallpaper_link(output);
    let shown_before = current(&link).filter(|before| *before != picture);
    point(&link, &picture).map_err(CycleError::Io)?;
    before::remember(state.paths().wallpaper_before(output), shown_before).await;
    if let Some(client) = client {
        show(client, state, output).await?;
    }
    Ok(picture)
}

/// The picture `entry` of a collection shows: itself, or the first picture of a folder by name.
///
/// # Blocking
///
/// Reads the folder.
pub fn first_picture(entry: &Path) -> Option<PathBuf> {
    if entry.is_dir() {
        pictures_in(entry).ok()?.into_iter().next()
    } else {
        (entry.is_file() && is_picture(entry)).then(|| entry.to_path_buf())
    }
}

/// The wallpaper's operations in the session an applier changes
/// (`applier.sessions_mut().wallpaper()`), on what it lends ([`Live`]).
#[derive(Debug)]
pub struct Cycle<'a> {
    live: Live<'a>,
}

impl<'a> Cycle<'a> {
    /// The operations on `live`.
    pub fn new(live: Live<'a>) -> Self {
        Self { live }
    }

    /// Whether there is a session to show the pictures in.
    pub fn in_session(&self) -> bool {
        self.live.client.is_some()
    }

    /// The next picture of the collection of `output` (`None`: every output) if it is due at
    /// `moment` ([`next`]); without a session the link moves on, and sway shows the picture when
    /// it starts.
    ///
    /// # Errors
    ///
    /// Those of [`next`].
    pub async fn next(
        &mut self,
        output: Option<&str>,
        moment: Moment,
    ) -> Result<Option<PathBuf>, CycleError> {
        next(
            self.live.client.as_deref_mut(),
            self.live.state,
            output,
            moment,
        )
        .await
    }

    /// Goes back to the picture before the current one of `output`'s collection ([`previous`]).
    ///
    /// # Errors
    ///
    /// Those of [`previous`].
    pub async fn previous(&mut self, output: Option<&str>) -> Result<Option<PathBuf>, CycleError> {
        previous(self.live.client.as_deref_mut(), self.live.state, output).await
    }

    /// Shows `entry` of the collection of `output` (`None`: every output) now
    /// ([`show_picture`]); without a session the link moves, and sway shows the picture when it
    /// starts.
    ///
    /// # Errors
    ///
    /// Those of [`show_picture`].
    pub async fn show_picture(
        &mut self,
        output: Option<&str>,
        entry: &Path,
    ) -> Result<PathBuf, CycleError> {
        show_picture(
            self.live.client.as_deref_mut(),
            self.live.state,
            output,
            entry,
        )
        .await
    }

    /// `hook wallpaper` in this session ([`login`]): the pictures whose time has come, and the
    /// timers with `program`. Nothing without a session.
    pub async fn login(&mut self, program: Option<&Path>) -> Vec<CycleError> {
        match self.live.client.as_deref_mut() {
            Some(client) => login(client, self.live.state, program).await,
            None => Vec::new(),
        }
    }
}

/// `hook wallpaper`, at login: shows the next picture of every output's collection whose time
/// has come, and with `program` (the `sway-things` for the timers; `None` without a systemd user
/// manager) starts the timers of the collections that change daily or after an interval.
/// Returns what failed; every output is tried.
pub(crate) async fn login(
    client: &mut Client,
    state: &State,
    program: Option<&Path>,
) -> Vec<CycleError> {
    let mut failed = Vec::new();
    for shown in shown(state) {
        let output = shown.output.as_deref();
        if let Err(error) = next(Some(&mut *client), state, output, Moment::Login).await {
            failed.push(error);
            continue;
        }
        // Timers are transient: none runs yet at login, and not every collection needs one.
        if let Some(program) = program.filter(|_| shown.collection.change.has_timer())
            && let Err(error) = schedule(output, shown.collection.change, program).await
        {
            failed.push(error);
        }
    }
    failed
}

/// Sends the `bg` command of `output` (`None`: every output) again, so swaybg reads the picture
/// the link points at. For every output, the outputs with a background of their own get theirs
/// again after it: `output *` at runtime replaces it.
///
/// # Errors
///
/// [`CycleError::Render`] or [`CycleError::Ipc`] if a command can't be built or sway rejects it.
pub(crate) async fn show(
    client: &mut Client,
    state: &State,
    output: Option<&str>,
) -> Result<(), CycleError> {
    let registry = Registry::builtin();
    let Some(setting) = registry.get(COLLECTION) else {
        return Ok(());
    };
    let mut targets = vec![output.map(ToOwned::to_owned)];
    if output.is_none() {
        let own: BTreeSet<String> = state
            .entries()
            .into_iter()
            .filter(|entry| {
                registry
                    .group(setting)
                    .any(|member| member.key() == entry.setting.key())
            })
            .filter_map(|entry| entry.device.map(ToOwned::to_owned))
            .collect();
        targets.extend(own.into_iter().map(Some));
    }
    for target in targets {
        let commands = registry
            .render(
                setting,
                &state.values(target.as_deref()),
                target.as_deref(),
                Target::Ipc,
            )
            .map_err(CycleError::Render)?;
        for command in &commands {
            client.run(command).await.map_err(CycleError::Ipc)?;
        }
    }
    Ok(())
}

/// The name of the timer and service of `output` (`None`: every output).
pub fn unit(output: Option<&str>) -> String {
    match output {
        None => UNIT.to_owned(),
        Some(identifier) => format!("{UNIT}-{}", escape(identifier)),
    }
}

/// Stops the timer of `output` (`None`: every output), if one runs.
pub async fn unschedule(output: Option<&str>) {
    stop_timers(&format!("{}.timer", unit(output))).await;
}

/// Starts the timer that changes the picture of `output` (`None`: every output) for `change`, in
/// place of the one that runs. A collection that changes at login or never needs none. The timer is
/// transient: systemd forgets it when the user's session ends, and no unit file is written.
///
/// # Errors
///
/// [`CycleError::Systemd`] if `systemd-run` can't be run or fails.
pub async fn schedule(
    output: Option<&str>,
    change: Change,
    program: &Path,
) -> Result<(), CycleError> {
    unschedule(output).await;
    let when = match change {
        Change::Login | Change::Never => return Ok(()),
        // At the start of every hour of the local time: the first one of a new date changes the
        // picture, also after a suspend or a change of the time zone.
        Change::Daily => vec!["--on-calendar=hourly".to_owned()],
        Change::Every(period) => {
            let seconds = period.as_secs().max(60);
            vec![
                format!("--on-active={seconds}s"),
                format!("--on-unit-active={seconds}s"),
            ]
        }
    };
    let mut command: Vec<&OsStr> = vec![program.as_os_str()];
    command.extend(["wallpaper", "next", "--due"].map(OsStr::new));
    // An argument of its own, never a shell's word.
    if let Some(identifier) = output {
        command.extend(["--device", identifier].map(OsStr::new));
    }
    // The timer's service runs outside the session: it needs the socket of this sway, and the
    // state folder this process uses.
    let variables = ["SWAYSOCK", "XDG_STATE_HOME"];
    systemd::start_timer(&unit(output), &when, &variables, &command)
        .await
        .map_err(CycleError::Systemd)
}

/// A timer that changes the picture of an output's collection.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Timer {
    /// The output; `None` for every output.
    pub output: Option<String>,
    /// When its picture changes: daily or after an interval.
    pub change: Change,
}

/// The timers `state` asks for: one for each output with a collection that changes daily or
/// after an interval.
pub fn timers(state: &State) -> Vec<Timer> {
    shown(state)
        .into_iter()
        .filter(|shown| shown.collection.change.has_timer())
        .map(|shown| Timer {
            output: shown.output,
            change: shown.collection.change,
        })
        .collect()
}

/// Brings the running timers in line with `timers`: stops every timer of Sway Things, then
/// starts one for each of `timers`.
///
/// # Errors
///
/// The first [`CycleError::Systemd`]; the other timers are started anyway.
pub async fn reschedule(timers: &[Timer], program: &Path) -> Result<(), CycleError> {
    stop_timers(&format!("{UNIT}*.timer")).await;
    let mut result = Ok(());
    for timer in timers {
        if let Err(error) = schedule(timer.output.as_deref(), timer.change, program).await
            && result.is_ok()
        {
            result = Err(error);
        }
    }
    result
}

/// Why the picture can't change.
#[derive(Debug)]
pub enum CycleError {
    /// The output shows no collection.
    NoCollection,
    /// The collection has no pictures.
    NoPictures,
    /// A picture to show is gone, or a folder to show has no pictures (`true`).
    NoPicture(bool),
    /// The link can't be made.
    Io(io::Error),
    /// The `bg` command can't be built.
    Render(RenderError),
    /// sway rejected the command or can't be reached.
    Ipc(IpcError),
    /// `systemd-run` can't be run or failed, with its message.
    Systemd(String),
}

impl CycleError {
    /// What went wrong, to show.
    pub fn text(&self) -> Text {
        match self {
            Self::NoCollection => msg!("the display shows no collection").into(),
            Self::NoPictures => msg!("the collection has no pictures").into(),
            Self::NoPicture(false) => msg!("the picture can't be found").into(),
            Self::NoPicture(true) => msg!("the folder has no pictures").into(),
            Self::Io(error) => {
                Text::new(msg!("the picture can't be changed: {error}")).arg("error", error)
            }
            Self::Render(error) => error.text(),
            Self::Ipc(error) => error.text(),
            Self::Systemd(message) => {
                Text::new(msg!("the timer can't be started: {error}")).arg("error", message)
            }
        }
    }
}

impl fmt::Display for CycleError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.text().english())
    }
}

impl std::error::Error for CycleError {}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::time::{Duration, SystemTime};

    use jiff::Timestamp;
    use jiff::tz::{Offset, TimeZone};

    use super::{Moment, choose, current, escape, in_order, is_due, point, start_command, unit};
    use crate::command::Target;
    use crate::paths::Paths;
    use crate::wallpaper::{Change, Order};

    /// The moment `time` (RFC 3339, with its offset).
    fn at(time: &str) -> SystemTime {
        SystemTime::try_from(time.parse::<Timestamp>().unwrap()).unwrap()
    }

    /// A zone `hours` ahead of UTC.
    fn zone(hours: i8) -> TimeZone {
        TimeZone::fixed(Offset::constant(hours))
    }

    fn pictures() -> Vec<PathBuf> {
        ["/p/a.png", "/p/b.png", "/p/c.png"]
            .into_iter()
            .map(PathBuf::from)
            .collect()
    }

    #[test]
    fn an_entry_that_isn_t_a_picture_shows_none() {
        let dir = tempfile::tempdir().unwrap();
        let notes = dir.path().join("notes.txt");
        std::fs::write(&notes, "").unwrap();
        let picture = dir.path().join("a.png");
        std::fs::write(&picture, "").unwrap();
        assert_eq!(super::first_picture(&notes), None);
        assert_eq!(super::first_picture(&dir.path().join("gone.png")), None);
        assert_eq!(super::first_picture(&picture), Some(picture));
    }

    #[test]
    fn in_order_goes_round() {
        let pictures = pictures();
        let next = |current: &str| {
            choose(
                &pictures,
                &pictures,
                Some(current.as_ref()),
                Order::InOrder,
                0,
            )
            .unwrap()
            .clone()
        };
        assert_eq!(next("/p/a.png"), pictures[1]);
        assert_eq!(next("/p/c.png"), pictures[0]);
        assert_eq!(next("/elsewhere.png"), pictures[0]);
        assert_eq!(choose(&[], &[], None, Order::InOrder, 0), None);
    }

    #[test]
    fn in_order_goes_on_from_a_picture_that_is_left_out() {
        let all = pictures();
        let turns = [all[0].clone(), all[2].clone()];
        let from =
            |current: &str, onward| in_order(&all, &turns, Some(current.as_ref()), onward).unwrap();
        assert_eq!(from("/p/b.png", true), &all[2]);
        assert_eq!(from("/p/b.png", false), &all[0]);
        assert_eq!(from("/p/a.png", true), &all[2]);
        assert_eq!(from("/p/a.png", false), &all[2]);
    }

    #[test]
    fn shuffle_never_repeats_the_current_picture() {
        let pictures = pictures();
        for random in 0..20 {
            let next = choose(
                &pictures,
                &pictures,
                Some("/p/b.png".as_ref()),
                Order::Shuffle,
                random,
            );
            assert_ne!(next, Some(&pictures[1]));
            assert!(next.is_some());
        }
        let one = &pictures[..1];
        assert_eq!(
            choose(one, one, Some("/p/a.png".as_ref()), Order::Shuffle, 7),
            Some(&pictures[0])
        );
    }

    #[test]
    fn changes_are_due_by_their_kind() {
        let utc = TimeZone::UTC;
        let now = at("2026-11-30T12:00:00Z");
        let ago = |seconds: u64| Some(now - Duration::from_secs(seconds));
        let hour = Change::Every(Duration::from_secs(3600));
        assert!(is_due(Change::Login, ago(1), now, Moment::Login, &utc));
        assert!(!is_due(Change::Login, ago(1), now, Moment::Timer, &utc));
        assert!(is_due(Change::Login, ago(1), now, Moment::Now, &utc));
        assert!(is_due(Change::Daily, ago(1), now, Moment::Now, &utc));
        assert!(is_due(Change::Daily, None, now, Moment::Login, &utc));
        assert!(is_due(Change::Daily, None, now, Moment::Timer, &utc));
        assert!(!is_due(hour, ago(600), now, Moment::Login, &utc));
        assert!(is_due(hour, ago(3600 - 60), now, Moment::Login, &utc));
        assert!(is_due(hour, ago(7200), now, Moment::Login, &utc));
        assert!(is_due(hour, ago(600), now, Moment::Timer, &utc));
        assert!(is_due(hour, None, now, Moment::Login, &utc));
        for moment in [Moment::Login, Moment::Timer] {
            assert!(!is_due(Change::Never, ago(1 << 30), now, moment, &utc));
        }
        assert!(is_due(Change::Never, ago(1), now, Moment::Now, &utc));
    }

    #[test]
    fn a_daily_collection_changes_with_the_local_date() {
        let utc = TimeZone::UTC;
        let daily = |changed: &str, now: &str, moment| {
            is_due(Change::Daily, Some(at(changed)), at(now), moment, &utc)
        };
        for moment in [Moment::Login, Moment::Timer] {
            // Later the same day: not yet, even almost 24 hours after the last change.
            assert!(!daily(
                "2026-11-30T00:05:00Z",
                "2026-11-30T23:55:00Z",
                moment
            ));
            // A change shortly before midnight: due right after it.
            assert!(!daily(
                "2026-11-30T23:55:00Z",
                "2026-11-30T23:59:59Z",
                moment
            ));
            assert!(daily(
                "2026-11-30T23:55:00Z",
                "2026-12-01T00:00:00Z",
                moment
            ));
            // A login on a new day, whatever the hour of the last change.
            assert!(daily(
                "2026-11-30T08:00:00Z",
                "2026-12-01T07:00:00Z",
                moment
            ));
            assert!(daily(
                "2026-11-28T12:00:00Z",
                "2026-11-30T12:00:00Z",
                moment
            ));
        }
    }

    #[test]
    fn the_date_is_that_of_the_local_time_zone() {
        let berlin = zone(1);
        let new_york = zone(-5);
        let daily = |changed: &str, now: &str, zone: &TimeZone| {
            is_due(
                Change::Daily,
                Some(at(changed)),
                at(now),
                Moment::Timer,
                zone,
            )
        };
        // 23:30 and 00:30 UTC are the same day in New York, and two days in Berlin.
        assert!(!daily(
            "2026-11-30T23:30:00Z",
            "2026-12-01T00:30:00Z",
            &new_york
        ));
        assert!(daily(
            "2026-11-30T22:30:00Z",
            "2026-11-30T23:30:00Z",
            &berlin
        ));
        // After a move west, the last change counts in the new zone: 23:00 in Berlin is 17:00
        // in New York, the same day as 20:00 there.
        assert!(!daily(
            "2026-11-30T23:00:00+01:00",
            "2026-11-30T20:00:00-05:00",
            &new_york
        ));
        // After a move east: 20:00 in New York is 02:00 of the next day in Berlin, and so is
        // 07:00 there.
        assert!(!daily(
            "2026-11-30T20:00:00-05:00",
            "2026-12-01T07:00:00+01:00",
            &berlin
        ));
        assert!(daily(
            "2026-11-30T17:00:00-05:00",
            "2026-12-01T07:00:00+01:00",
            &berlin
        ));
        // A last change after now (a clock set back) is of another day, too.
        assert!(daily(
            "2026-12-05T12:00:00Z",
            "2026-11-30T12:00:00Z",
            &berlin
        ));
    }

    #[test]
    fn links_move_atomically() {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::new(&dir.path().join("config"), dir.path(), "host").unwrap();
        let link = paths.wallpaper_link(Some("Dell Inc. U2415/7MT0"));
        assert!(link.ends_with("wallpaper/output-Dell\\x20Inc.\\x20U2415-7MT0"));
        assert_eq!(current(&link), None);
        point(&link, "/p/a.png".as_ref()).unwrap();
        point(&link, "/p/b.png".as_ref()).unwrap();
        assert_eq!(current(&link), Some(PathBuf::from("/p/b.png")));
        assert_eq!(
            std::fs::read_dir(dir.path().join("wallpaper"))
                .unwrap()
                .count(),
            1
        );
        assert!(paths.wallpaper_link(None).ends_with("wallpaper/all"));
    }

    #[test]
    fn a_bg_line_names_the_link_only_while_it_points_at_a_picture() {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::new(&dir.path().join("config"), dir.path(), "host").unwrap();
        assert_eq!(paths.wallpaper_picture(None), None);
        let link = paths.wallpaper_link(None);
        point(&link, &dir.path().join("gone.png")).unwrap();
        assert_eq!(paths.wallpaper_picture(None), None);
        let picture = dir.path().join("lake.png");
        std::fs::write(&picture, b"").unwrap();
        point(&link, &picture).unwrap();
        assert_eq!(paths.wallpaper_picture(None), Some(link));
    }

    #[test]
    fn the_config_starts_every_collection_without_naming_an_output() {
        assert_eq!(
            start_command().render(Target::Config).unwrap(),
            "exec sway-things hook wallpaper"
        );
        assert!(start_command().render(Target::Ipc).is_err());
    }

    #[test]
    fn identifiers_are_escaped_like_systemd_escape() {
        assert_eq!(escape("DP-3"), "DP\\x2d3");
        assert_eq!(
            escape("Fake Make Co.,Ltd/Model $(id) .5"),
            "Fake\\x20Make\\x20Co.\\x2cLtd-Model\\x20\\x24\\x28id\\x29\\x20.5"
        );
        assert_eq!(escape(".hidden"), "\\x2ehidden");
        assert_eq!(
            unit(Some("HDMI-A-1")),
            "sway-things-wallpaper-HDMI\\x2dA\\x2d1"
        );
        assert_eq!(unit(None), "sway-things-wallpaper");
    }

    #[test]
    fn a_picture_or_the_first_of_a_folder_is_shown_and_the_collection_goes_on_from_there() {
        use async_io::block_on;

        use super::{CycleError, next, show_picture};
        use crate::registry::Registry;
        use crate::state::State;

        let pictures = tempfile::tempdir().unwrap();
        let folder = pictures.path().join("Nature");
        let empty = pictures.path().join("Empty");
        std::fs::create_dir(&folder).unwrap();
        std::fs::create_dir(&empty).unwrap();
        for name in ["b.png", "a.png", "notes.txt"] {
            std::fs::write(folder.join(name), b"").unwrap();
        }
        let lake = pictures.path().join("lake.png");
        std::fs::write(&lake, b"").unwrap();
        let other = pictures.path().join("other.png");
        std::fs::write(&other, b"").unwrap();

        let dir = tempfile::tempdir().unwrap();
        let config = dir.path().join("config");
        std::fs::create_dir_all(&config).unwrap();
        std::fs::write(
            config.join("settings.toml"),
            format!(
                "version = 1\n\n[wallpaper]\ncollection = \"Nature\"\n\n[collection.Nature]\n\
                 pictures = [\"{}\", \"{}\", \"{}\"]\norder = \"in_order\"\n\
                 change = \"login\"\n",
                lake.display(),
                folder.display(),
                empty.display()
            ),
        )
        .unwrap();
        let paths = Paths::new(&config, &dir.path().join("state"), "host").unwrap();
        let state = State::load(Registry::builtin(), paths);
        assert_eq!(state.problems(), []);
        let link = state.paths().wallpaper_link(None);

        // A folder shows its first picture by name.
        let shown = block_on(show_picture(None, &state, None, &folder)).unwrap();
        assert_eq!(shown, folder.join("a.png"));
        assert_eq!(current(&link), Some(folder.join("a.png")));
        // In order, the collection goes on with the picture after it.
        let after = block_on(next(None, &state, None, Moment::Now)).unwrap();
        assert_eq!(after, Some(folder.join("b.png")));

        let shown = block_on(show_picture(None, &state, None, &lake)).unwrap();
        assert_eq!(shown, lake);
        assert_eq!(current(&link), Some(lake.clone()));

        // Back in that order, from the first one to the last.
        let before = block_on(super::previous(None, &state, None)).unwrap();
        assert_eq!(before, Some(folder.join("b.png")));
        // Shuffled, back to what was shown before, one after the other.
        let mut state = state;
        let shuffle = crate::registry::Value::Choice("shuffle".to_owned());
        state
            .set(crate::wallpaper::ORDER, Some("Nature"), shuffle, None)
            .unwrap();
        block_on(show_picture(None, &state, None, &lake)).unwrap();
        for expected in [folder.join("b.png"), folder.join("a.png")] {
            let before = block_on(super::previous(None, &state, None)).unwrap();
            assert_eq!(before, Some(expected));
        }
        assert_eq!(block_on(super::previous(None, &state, None)).unwrap(), None);
        block_on(show_picture(None, &state, None, &lake)).unwrap();
        // Not to one that doesn't take turns any more.
        assert_eq!(
            super::picture_before(&state, None),
            Some(folder.join("a.png"))
        );
        let mut without = state.clone();
        let left_out = vec![folder.join("a.png").display().to_string()];
        let left_out = crate::registry::Value::List(left_out);
        without
            .set(crate::wallpaper::LEFT_OUT, Some("Nature"), left_out, None)
            .unwrap();
        assert_ne!(
            super::picture_before(&without, None),
            Some(folder.join("a.png"))
        );

        // A folder without pictures, a picture that is gone, or one of another collection.
        assert!(matches!(
            block_on(show_picture(None, &state, None, &empty)),
            Err(CycleError::NoPicture(true))
        ));
        assert!(matches!(
            block_on(show_picture(
                None,
                &state,
                None,
                &pictures.path().join("gone.png")
            )),
            Err(CycleError::NoPicture(false))
        ));
        assert!(matches!(
            block_on(show_picture(None, &state, None, &other)),
            Err(CycleError::NoPicture(false))
        ));
        assert_eq!(current(&link), Some(lake));
        // An output without a collection of its own.
        assert!(matches!(
            block_on(show_picture(None, &state, Some("HDMI-A-1"), &other)),
            Err(CycleError::NoCollection)
        ));
    }

    #[test]
    fn a_display_without_a_collection_shows_none() {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::new(&dir.path().join("c"), &dir.path().join("s"), "host").unwrap();
        let mut state = crate::state::State::load(crate::registry::Registry::builtin(), paths);
        for (output, name) in [(None, "Holidays"), (Some("DP-1"), "")] {
            let value = crate::registry::Value::Text(name.to_owned());
            state.set(super::COLLECTION, output, value, None).unwrap();
        }
        let shown = super::shown(&state);
        assert_eq!(shown.len(), 1);
        assert_eq!(shown[0].output, None);
    }
}
