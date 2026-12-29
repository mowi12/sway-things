// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! What is ahead of a collection an output shows: when its next picture comes, and whether there
//! are others to go to.

use std::time::{Duration, SystemTime};

use super::collection::{Change, home};
use super::cycle::{current, picture_before, shown_on, unit};
use super::has_timers;
use crate::state::State;

/// When the next picture of a collection comes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Upcoming {
    /// Once the user asks for it.
    Never,
    /// At the next login, also for a collection whose timer can't run.
    Login,
    /// After midnight.
    Tomorrow,
    /// In about this time.
    In(Duration),
}

/// What is ahead of the collection an output shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Outlook {
    /// When the next picture comes.
    pub next: Upcoming,
    /// Whether there is another picture to go on to.
    pub has_next: bool,
    /// Whether there is a picture to go back to.
    pub has_previous: bool,
}

/// What is ahead of the collection `output` (`None`: every output) shows, if it shows one. Reads
/// the folders on the blocking thread pool, and asks systemd for the timer of an interval.
pub async fn outlook(state: &State, output: Option<&str>) -> Option<Outlook> {
    let collection = shown_on(state, output)?.collection;
    let change = collection.change;
    let (has_next, has_previous) = {
        let (state, output) = (state.clone(), output.map(ToOwned::to_owned));
        blocking::unblock(move || {
            let current = current(&state.paths().wallpaper_link(output.as_deref()));
            let turns = collection.pictures(home().as_deref());
            (
                turns
                    .iter()
                    .any(|picture| Some(picture) != current.as_ref()),
                picture_before(&state, output.as_deref()).is_some(),
            )
        })
        .await
    };
    let next = match change {
        Change::Never => Upcoming::Never,
        Change::Daily if has_timers() => Upcoming::Tomorrow,
        Change::Every(_) if has_timers() => match left(&format!("{}.timer", unit(output))).await {
            Some(left) => Upcoming::In(left),
            None => Upcoming::Login,
        },
        Change::Login | Change::Daily | Change::Every(_) => Upcoming::Login,
    };
    Some(Outlook {
        next,
        has_next,
        has_previous,
    })
}

/// How long until `timer` of the user runs next; `None` if it doesn't.
async fn left(timer: &str) -> Option<Duration> {
    let answer = async_process::Command::new("systemctl")
        .args(["--user", "list-timers", "--output=json", timer])
        .output()
        .await
        .ok()?;
    let next = next_run(&answer.stdout)?;
    Some(next.duration_since(SystemTime::now()).unwrap_or_default())
}

/// When the timer in `list`, the answer of `systemctl list-timers --output=json`, runs next.
fn next_run(list: &[u8]) -> Option<SystemTime> {
    #[derive(serde::Deserialize)]
    struct Timer {
        /// In microseconds since 1970, `null` or 0 for a timer that doesn't run again.
        next: Option<u64>,
    }
    let timers: Vec<Timer> = serde_json::from_slice(list).ok()?;
    let next = timers.first()?.next.filter(|next| *next > 0)?;
    SystemTime::UNIX_EPOCH.checked_add(Duration::from_micros(next))
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, SystemTime};

    use super::next_run;

    #[test]
    fn there_is_a_next_picture_if_another_one_takes_turns() {
        use crate::registry::{Registry, Value};
        use crate::state::State;
        use crate::wallpaper::cycle::point;
        use crate::wallpaper::{CHANGE, COLLECTION, LEFT_OUT, PICTURES};

        let dir = tempfile::tempdir().unwrap();
        let picture = |name: &str| dir.path().join(name);
        let list = |names: &[&str]| {
            let paths = names.iter().map(|name| picture(name).display().to_string());
            Value::List(paths.collect())
        };
        for name in ["a.png", "b.png"] {
            std::fs::write(picture(name), b"").unwrap();
        }
        let paths = crate::paths::Paths::new(dir.path(), dir.path(), "host").unwrap();
        let mut state = State::load(Registry::builtin(), paths);
        let mut set = |key: &str, of: Option<&str>, value: Value| {
            state.set(key, of, value, None).unwrap();
        };
        set(COLLECTION, None, Value::Text("Work".to_owned()));
        set(PICTURES, Some("Work"), list(&["a.png", "b.png"]));
        set(LEFT_OUT, Some("Work"), list(&["a.png"]));
        set(CHANGE, Some("Work"), Value::Choice("never".to_owned()));
        let has_next = |state: &State| {
            let outlook = async_io::block_on(super::outlook(state, None));
            outlook.unwrap().has_next
        };
        let link = state.paths().wallpaper_link(None);
        // The one that shows was left out, so the only other one is ahead.
        point(&link, &picture("a.png")).unwrap();
        assert!(has_next(&state));
        point(&link, &picture("b.png")).unwrap();
        assert!(!has_next(&state));
    }

    #[test]
    fn systemd_says_when_a_timer_runs_next() {
        let list = br#"[{"next":1798456899943239,"left":1798456899943239,"last":0,"passed":0,
            "unit":"sway-things-wallpaper.timer","activates":"sway-things-wallpaper.service"}]"#;
        assert_eq!(
            next_run(list),
            SystemTime::UNIX_EPOCH.checked_add(Duration::from_micros(1_798_456_899_943_239))
        );
        for list in [
            &b"[]"[..],
            b"",
            b"0 timers listed.",
            br#"[{"next":0}]"#,
            br#"[{"next":null}]"#,
        ] {
            assert_eq!(next_run(list), None);
        }
    }
}
