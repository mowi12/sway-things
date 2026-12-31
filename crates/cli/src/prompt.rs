// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Asking whether to keep a risky change, with the time left until it is reverted.

use std::future::Future;
use std::io::{self, BufRead, IsTerminal};
use std::thread;
use std::time::Duration;

use async_signal::{Signal, Signals};
use futures_lite::StreamExt as _;
use sway_things_core::apply::Countdown;
use sway_things_core::i18n::{tr, trf};
use sway_things_core::msg;

use crate::Stream;

/// Asks the user whether to keep a risky change.
pub trait Prompt {
    /// Whether there is someone to ask. Without, a risky change needs `--yes`.
    fn is_interactive(&self) -> bool;

    /// Prepares for [`Prompt::keep`], called before the change is sent: from here on, ending the
    /// command (`Ctrl+C`, a closed terminal) answers no instead of leaving the change in effect.
    fn prepare(&mut self) {}

    /// Asks whether to keep the change, until `countdown` elapses. `true` only if the user says
    /// yes in time.
    fn keep(&mut self, countdown: Countdown) -> impl Future<Output = bool>;
}

/// Asks in the terminal: `Keep? [y/N]` on stderr with the seconds left, the answer from stdin.
#[derive(Debug, Default)]
pub struct Terminal {
    /// What would end the command, once [`Prompt::prepare`] was called.
    ends: Option<Signals>,
}

/// Waits for a signal that would end the command. Never done without `ends`.
async fn ended(ends: &mut Option<Signals>) {
    let ended = match ends {
        Some(ends) => ends.next().await.is_some(),
        None => false,
    };
    if !ended {
        std::future::pending::<()>().await;
    }
}

impl Prompt for Terminal {
    fn is_interactive(&self) -> bool {
        io::stdin().is_terminal() && io::stderr().is_terminal()
    }

    fn prepare(&mut self) {
        // Without them the countdown still reverts, as long as the command runs.
        self.ends = Signals::new([Signal::Int, Signal::Hup, Signal::Term]).ok();
    }

    async fn keep(&mut self, countdown: Countdown) -> bool {
        // Reading stdin blocks, so a thread reads the answer while the countdown runs. If the
        // countdown wins, the thread stays blocked until the process ends.
        let (sender, answers) = async_channel::bounded(1);
        thread::spawn(move || {
            let mut line = String::new();
            let answer = match io::stdin().lock().read_line(&mut line) {
                Ok(0) | Err(_) => None,
                Ok(_) => Some(line),
            };
            sway_things_core::channel::tell_blocking(&sender, answer);
        });
        let mut terminal = io::stderr();
        // A question that can't be shown leaves the countdown, which reverts the change.
        let mut stderr = Stream::new(&mut terminal);
        loop {
            let left = countdown.remaining();
            if left.is_zero() {
                writeln!(stderr);
                return false;
            }
            let seconds = left.as_secs() + u64::from(left.subsec_nanos() > 0);
            let seconds = format!("{seconds:>2}");
            // TRANSLATORS: Asks whether to keep a change that can lock the user out, counting down
            // the seconds until it is reverted. The answers that mean yes are translated
            // separately; English "y" and "yes" always work too.
            let question = trf(msg!("Keep? [y/N] {seconds} s "), &[("seconds", &seconds)]);
            write!(stderr, "\r{question}");
            stderr.flush();
            // Wake up when the next whole second is reached, to show it.
            let fraction = Duration::from_nanos(left.subsec_nanos().into());
            let tick = if fraction.is_zero() {
                Duration::from_secs(1)
            } else {
                fraction
            };
            let waited = futures_lite::future::or(
                async { Some(answers.recv().await.unwrap_or(None)) },
                async {
                    async_io::Timer::after(tick).await;
                    None
                },
            );
            let stopped = async {
                ended(&mut self.ends).await;
                Some(None)
            };
            let answer = futures_lite::future::or(stopped, waited).await;
            match answer {
                Some(Some(line)) => return is_yes(&line),
                // End of input, or the command is to end: no.
                Some(None) => {
                    writeln!(stderr);
                    return false;
                }
                None => {}
            }
        }
    }
}

/// Whether `line` answers yes: in English, or in the user's language.
pub(crate) fn is_yes(line: &str) -> bool {
    // TRANSLATORS: The answers that mean yes to "Keep? [y/N]", separated by "|", in lowercase.
    let answers = tr(msg!("y|yes"));
    let answer = line.trim().to_lowercase();
    ["y", "yes"]
        .into_iter()
        .chain(answers.split('|').map(str::trim))
        .any(|yes| !yes.is_empty() && answer == yes.to_lowercase())
}

#[cfg(test)]
mod tests {
    use std::process::Command;

    use super::{Prompt as _, Terminal, ended, is_yes};

    #[test]
    fn a_signal_that_ends_the_command_answers_no() {
        let mut terminal = Terminal::default();
        terminal.prepare();
        // Before the question is asked: it isn't lost.
        for signal in ["INT", "HUP", "TERM"] {
            let sent = Command::new("kill")
                .args(["-s", signal, &std::process::id().to_string()])
                .status();
            assert!(sent.is_ok_and(|status| status.success()));
            async_io::block_on(ended(&mut terminal.ends));
        }
    }

    #[test]
    fn only_yes_keeps_the_change() {
        assert!(is_yes("y\n"));
        assert!(is_yes(" YES \n"));
        assert!(!is_yes("\n"));
        assert!(!is_yes("n\n"));
        assert!(!is_yes("yep\n"));
    }
}
