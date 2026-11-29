// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Ending a child process Sway Things started, once it isn't needed any more: it took too long,
//! what it was for failed, or a stand-in of a test is done. A child that has ended already can't
//! be killed, and how it ended isn't asked for, so nothing here returns an error.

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

#[cfg(test)]
mod tests {
    use std::process::{Command, Stdio};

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
