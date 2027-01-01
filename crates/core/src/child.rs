// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The child processes Sway Things starts. [`output_within`] runs a program for its answer and
//! never waits longer than a limit. The rest ends a child that isn't needed any more: it took too
//! long, what it was for failed, or a stand-in of a test is done. A child that has ended already
//! can't be killed, and how it ended isn't asked for, so none of these returns an error.

use std::io;
use std::process::Output;
use std::time::Duration;

/// How long a program gets that only says something about itself, such as its version.
pub const SHORT: Duration = Duration::from_secs(5);

/// Runs `command` without input and returns what it printed and how it ended. After `limit` it
/// is ended, also if only a process it left behind still holds its output open.
///
/// # Errors
///
/// The error of starting it, and [`io::ErrorKind::TimedOut`] after `limit`.
pub async fn output_within(
    command: &mut async_process::Command,
    limit: Duration,
) -> io::Result<Output> {
    let output = command
        .stdin(async_process::Stdio::null())
        .kill_on_drop(true)
        .output();
    futures_lite::future::or(output, async {
        async_io::Timer::after(limit).await;
        Err(io::Error::new(io::ErrorKind::TimedOut, "no answer"))
    })
    .await
}

/// [`output_within`] for a caller that may block.
///
/// # Errors
///
/// Those of [`output_within`].
///
/// # Blocking
///
/// Waits for the program, at most `limit`.
pub fn output_within_blocking(
    command: std::process::Command,
    limit: Duration,
) -> io::Result<Output> {
    let mut command = async_process::Command::from(command);
    async_io::block_on(output_within(&mut command, limit))
}

/// Ends `child` and waits for it, so it doesn't stay behind as a zombie.
///
/// # Blocking
///
/// Waits for the child to end.
pub fn end(child: &mut std::process::Child) {
    #[allow(
        clippy::let_underscore_must_use,
        reason = "a child that ended already can't be killed, and the wait after it reaps it either way"
    )]
    let _ = child.kill();
    #[allow(
        clippy::let_underscore_must_use,
        reason = "how a child that is being ended ended isn't asked for"
    )]
    let _ = child.wait();
}

/// Ends `child` without waiting for it, where there is nothing to wait in (a `Drop`):
/// async-process reaps it.
pub fn kill(child: &mut async_process::Child) {
    #[allow(
        clippy::let_underscore_must_use,
        reason = "a child that ended already can't be killed, and async-process reaps it either way"
    )]
    let _ = child.kill();
}

/// Ends `child` and waits for it without blocking the executor.
pub async fn end_unblocked(child: &mut async_process::Child) {
    kill(child);
    #[allow(
        clippy::let_underscore_must_use,
        reason = "how a child that is being ended ended isn't asked for"
    )]
    let _ = child.status().await;
}

/// Waits for `child`, a program started to run on its own (an app the page opens), so it doesn't
/// stay behind as a zombie once it ends. How it ended isn't asked for.
pub async fn reap(mut child: async_process::Child) {
    #[allow(
        clippy::let_underscore_must_use,
        reason = "how a program that runs on its own ended isn't asked for; the wait only reaps it"
    )]
    let _ = child.status().await;
}

/// Makes text of what a program writes, read in pieces: a character split between two of them stays
/// whole.
#[derive(Debug, Default)]
pub(crate) struct Pieces {
    /// The start of a character whose end hasn't come yet.
    rest: Vec<u8>,
}

impl Pieces {
    /// The text in `bytes`, the next piece. What isn't UTF-8 becomes `\u{fffd}`.
    pub(crate) fn text(&mut self, bytes: &[u8]) -> String {
        self.rest.extend_from_slice(bytes);
        let whole = match std::str::from_utf8(&self.rest) {
            Err(error) if error.error_len().is_none() => error.valid_up_to(),
            // Something wrong before the end: only a character begun at the very end waits.
            Err(_) => {
                let start = (1..=3.min(self.rest.len()))
                    .map(|back| self.rest.len() - back)
                    .find(|at| self.rest.get(*at).is_some_and(|byte| *byte >= 0xC0));
                let begun = start.filter(|at| {
                    std::str::from_utf8(self.rest.get(*at..).unwrap_or_default())
                        .is_err_and(|error| error.error_len().is_none())
                });
                begun.unwrap_or(self.rest.len())
            }
            Ok(_) => self.rest.len(),
        };
        let rest = self.rest.split_off(whole);
        let text = String::from_utf8_lossy(&self.rest).into_owned();
        self.rest = rest;
        text
    }
}

#[cfg(test)]
mod tests {
    use std::process::{Command, Stdio};
    use std::time::{Duration, Instant};

    #[test]
    fn a_character_split_between_two_pieces_stays_whole() {
        for text in ["Größe: 5 €", "🔒 a", "plain"] {
            for at in 0..=text.len() {
                let (first, second) = text.as_bytes().split_at(at);
                let mut pieces = super::Pieces::default();
                let read = pieces.text(first) + &pieces.text(second);
                assert_eq!(read, text, "{at}");
            }
        }
        let mut pieces = super::Pieces::default();
        assert_eq!(pieces.text(b"a\xffb\xc3"), "a\u{fffd}b");
        assert_eq!(pieces.text(b"\xa4"), "ä");
    }

    #[test]
    fn a_program_gets_no_longer_than_its_limit() {
        use crate::fake_program::{Behavior, fake_program};
        let dir = tempfile::tempdir().unwrap();
        let run = |name: &str, behavior| {
            let program = fake_program(dir.path(), name, behavior);
            super::output_within_blocking(Command::new(program), Duration::from_millis(500))
        };
        let answered = run("answers", Behavior::Succeeds("one\n")).unwrap();
        assert_eq!(answered.stdout, b"one\n");
        let failed = run("fails", Behavior::Fails("not today")).unwrap();
        assert!(!failed.status.success());
        assert_eq!(failed.stderr, b"not today\n");
        for (name, behavior) in [
            ("hangs", Behavior::Hangs),
            ("leaves", Behavior::LeavesChildBehind),
        ] {
            let started = Instant::now();
            let error = run(name, behavior).unwrap_err();
            assert_eq!(error.kind(), std::io::ErrorKind::TimedOut, "{name}");
            assert!(started.elapsed() < Duration::from_secs(3), "{name}");
        }
    }

    #[test]
    fn an_ended_child_is_gone_and_ending_it_again_does_nothing() {
        let mut child = Command::new("sleep")
            .arg("30")
            .stdin(Stdio::null())
            .spawn()
            .unwrap();
        super::end(&mut child);
        assert!(child.try_wait().unwrap().is_some());
        super::end(&mut child);
    }
}
