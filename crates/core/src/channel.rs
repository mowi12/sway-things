// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Handing a value to whoever receives on a channel, where nobody may listen any more: a page
//! that closed, a dialog that was answered, a watch that was stopped. Then the value isn't
//! needed, so nothing here returns an error.

use std::sync::mpsc;

/// Hands `value` on, if anyone still receives. Waits while a bounded channel is full.
pub async fn tell<T>(sender: &async_channel::Sender<T>, value: T) {
    #[allow(
        clippy::let_underscore_must_use,
        reason = "a channel is closed only when nobody receives any more, and then the value isn't needed"
    )]
    let _ = sender.send(value).await;
}

/// [`tell`] from a thread of its own (one that reads stdin, say): it waits while a bounded
/// channel is full, so it is no call for the main context or an executor.
pub fn tell_blocking<T>(sender: &async_channel::Sender<T>, value: T) {
    #[allow(
        clippy::let_underscore_must_use,
        reason = "a channel is closed only when nobody receives any more, and then the value isn't needed"
    )]
    let _ = sender.send_blocking(value);
}

/// [`tell`] to a thread: the channel of the standard library never waits.
pub fn tell_thread<T>(sender: &mpsc::Sender<T>, value: T) {
    #[allow(
        clippy::let_underscore_must_use,
        reason = "a channel is closed only when the thread that receives has ended, and then the value isn't needed"
    )]
    let _ = sender.send(value);
}

/// Hands `value` on without waiting, if anyone still receives and there is room. A full bounded
/// channel already holds what the receiver will act on: a tick that is pending, the one answer
/// to a question. So `value` goes only where it is the first of its kind.
pub fn offer<T>(sender: &async_channel::Sender<T>, value: T) {
    #[allow(
        clippy::let_underscore_must_use,
        reason = "a full channel already holds what its receiver acts on, and a closed one has no receiver"
    )]
    let _ = sender.try_send(value);
}

#[cfg(test)]
mod tests {
    use async_io::block_on;

    #[test]
    fn a_value_reaches_a_receiver_and_is_dropped_without_one() {
        let (sender, receiver) = async_channel::bounded(1);
        super::offer(&sender, 1);
        // Full: the first one stays.
        super::offer(&sender, 2);
        assert_eq!(receiver.try_recv(), Ok(1));
        block_on(super::tell(&sender, 3));
        assert_eq!(receiver.try_recv(), Ok(3));
        drop(receiver);
        block_on(super::tell(&sender, 4));
        super::tell_blocking(&sender, 5);
        super::offer(&sender, 6);

        let (to_thread, on_thread) = std::sync::mpsc::channel();
        super::tell_thread(&to_thread, 7);
        assert_eq!(on_thread.try_recv(), Ok(7));
        drop(on_thread);
        super::tell_thread(&to_thread, 8);
    }
}
