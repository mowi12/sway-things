// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! What the live pages (Bluetooth, Network, Sound, Printers, Notifications) share, and what a new
//! one starts from:
//!
//! - [`on_screen`] and [`follow_screen`]: whether the user can see the page, for what only runs
//!   while they do;
//! - [`follow_changes`]: following the change stream of the service, reading a new snapshot at
//!   most every so often;
//! - [`Reader`]: one read at a time, and once more if asked meanwhile;
//! - [`Works`]: what runs on which row, and whether it was canceled.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::future::Future;
use std::rc::Rc;
use std::time::Duration;

use futures_lite::future::poll_once;
use futures_lite::{Stream, StreamExt};
use gtk::glib;
use gtk::prelude::*;

use crate::i18n::{msg, tr};
use crate::widgets::dialog::is_confirmed;
use sway_things_ui::ask::Weight;

/// Calls `refresh` after each change of `changes`, at most every `throttle`: the changes that
/// come while it waits are taken together, so a burst (a scan, a volume dragged elsewhere) reads
/// one snapshot. Ends when the stream ends or `refresh` returns false (the page is gone).
pub async fn follow_changes<S, F, R>(mut changes: S, throttle: Duration, mut refresh: F)
where
    S: Stream + Unpin,
    F: FnMut() -> R,
    R: Future<Output = bool>,
{
    while changes.next().await.is_some() {
        glib::timeout_future(throttle).await;
        while let Some(Some(_)) = poll_once(changes.next()).await {}
        if !refresh().await {
            return;
        }
    }
}

/// Whether the user can see `widget`: it is mapped, in a window that isn't suspended. A window on
/// a hidden workspace stays mapped.
pub fn on_screen(widget: &impl IsA<gtk::Widget>) -> bool {
    widget.is_mapped()
        && widget
            .root()
            .and_downcast::<gtk::Window>()
            .is_none_or(|window| !window.is_suspended())
}

/// Calls `changed` each time [`on_screen`] may have changed for `widget`.
pub fn follow_screen(widget: &impl IsA<gtk::Widget>, changed: impl Fn() + 'static) {
    let changed = Rc::new(changed);
    // The window it is in while mapped, and our handler of its `suspended`.
    let window: Rc<RefCell<Option<(gtk::Window, glib::SignalHandlerId)>>> = Rc::default();
    let forget = |window: &RefCell<Option<(gtk::Window, glib::SignalHandlerId)>>| {
        if let Some((window, handler)) = window.take() {
            window.disconnect(handler);
        }
    };
    widget.connect_map(glib::clone!(
        #[strong]
        changed,
        #[strong]
        window,
        move |widget| {
            forget(&window);
            if let Some(root) = widget.root().and_downcast::<gtk::Window>() {
                let changed = Rc::clone(&changed);
                let handler = root.connect_suspended_notify(move |_| changed());
                window.replace(Some((root, handler)));
            }
            changed();
        }
    ));
    // After the class's own handler: before it, the widget still counts as mapped.
    widget.connect_local("unmap", true, move |_| {
        forget(&window);
        changed();
        None
    });
}

/// Lets one read of a service run at a time. Asked during one, it reads once more when that ends,
/// so what is shown at the end is never older than the last ask.
#[derive(Debug, Default)]
pub struct Reader {
    /// How often a read was asked for, and up to which ask one has answered.
    asked: Cell<u64>,
    answered: Cell<u64>,
    reading: Cell<bool>,
    /// Those who wait for the read that runs. Dropping a sender wakes one.
    waiting: RefCell<Vec<async_channel::Sender<()>>>,
}

impl Reader {
    /// Whether a read runs.
    pub fn is_reading(&self) -> bool {
        self.reading.get()
    }

    /// Runs `read`, which reads and shows, unless one runs: then waits until one that began after
    /// this ask has ended. `read` returns false once the page is gone, and so does this.
    pub async fn read<F, R>(&self, read: F) -> bool
    where
        F: Fn() -> R,
        R: Future<Output = bool>,
    {
        let mine = self.asked.get() + 1;
        self.asked.set(mine);
        while self.answered.get() < mine {
            if self.reading.get() {
                let (sender, woken) = async_channel::bounded::<()>(1);
                self.waiting.borrow_mut().push(sender);
                woken.recv().await.ok();
                continue;
            }
            let _reading = Reading::start(self);
            let upto = self.asked.get();
            if !read().await {
                return false;
            }
            self.answered.set(upto);
        }
        true
    }
}

/// A read that runs, over when dropped: also when its task is aborted.
struct Reading<'a>(&'a Reader);

impl<'a> Reading<'a> {
    fn start(reader: &'a Reader) -> Self {
        reader.reading.set(true);
        Self(reader)
    }
}

impl Drop for Reading<'_> {
    fn drop(&mut self) {
        self.0.reading.set(false);
        self.0.waiting.take();
    }
}

/// What runs on which row of a page, and whether the user canceled it. The mark of a cancel ends
/// with the work, so it can't meet the next try.
#[derive(Debug)]
pub struct Works<W>(RefCell<HashMap<String, Running<W>>>);

#[derive(Debug, Clone)]
struct Running<W> {
    work: W,
    canceled: bool,
}

impl<W> Default for Works<W> {
    fn default() -> Self {
        Self(RefCell::default())
    }
}

impl<W: Clone> Works<W> {
    /// `work` runs on the row `key` from now on, in place of what ran there.
    pub fn begin(&self, key: &str, work: W) {
        let running = Running {
            work,
            canceled: false,
        };
        self.0.borrow_mut().insert(key.to_owned(), running);
    }

    /// Nothing runs on the row `key` anymore.
    pub fn end(&self, key: &str) {
        self.0.borrow_mut().remove(key);
    }

    /// What runs on the row `key`.
    pub fn on(&self, key: &str) -> Option<W> {
        self.0.borrow().get(key).map(|running| running.work.clone())
    }

    /// The rows something runs on, with what it is.
    pub fn all(&self) -> Vec<(String, W)> {
        let running = self.0.borrow();
        let works = running
            .iter()
            .map(|(key, running)| (key.clone(), running.work.clone()));
        works.collect()
    }

    /// Marks what runs on the row `key` as canceled. False if nothing runs there, or it is
    /// canceled already.
    pub fn cancel(&self, key: &str) -> bool {
        let mut running = self.0.borrow_mut();
        running
            .get_mut(key)
            .is_some_and(|running| !std::mem::replace(&mut running.canceled, true))
    }

    /// Whether what runs on the row `key` was canceled.
    pub fn is_canceled(&self, key: &str) -> bool {
        self.0
            .borrow()
            .get(key)
            .is_some_and(|running| running.canceled)
    }
}

/// Asks whether to forget something a page lists (a paired device, a saved network): `message`
/// names it, `detail` says what forgetting does. Plain text: the dialog doesn't read markup.
/// True if the user chose _Forget_; _Cancel_ is the default.
pub async fn confirm_forget(message: &str, detail: &str, window: Option<&gtk::Window>) -> bool {
    is_confirmed(
        window,
        (message, detail),
        tr(msg!("Forget")),
        Weight::Removes,
    )
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use futures_lite::future::{block_on, yield_now, zip};

    #[test]
    fn a_read_asked_for_during_one_begins_after_it() {
        let reader = Reader::default();
        let (now, began, most) = (Cell::new(0), Cell::new(0), Cell::new(0));
        let read = || async {
            now.set(now.get() + 1);
            most.set(now.get().max(most.get()));
            began.set(began.get() + 1);
            for _ in 0..3 {
                yield_now().await;
            }
            now.set(now.get() - 1);
            true
        };
        let later = async {
            yield_now().await;
            // Asked while the first runs: over only once a second has run.
            assert_eq!(began.get(), 1);
            assert!(reader.read(read).await);
            assert_eq!(began.get(), 2);
        };
        let latest = async {
            yield_now().await;
            assert!(reader.read(read).await);
        };
        block_on(zip(reader.read(read), zip(later, latest)));
        // The two that waited share one.
        assert_eq!((began.get(), most.get()), (2, 1));
    }

    #[test]
    fn a_read_that_is_aborted_hands_over() {
        let reader = Reader::default();
        block_on(async {
            {
                let mut first = Box::pin(reader.read(std::future::pending::<bool>));
                assert!(poll_once(&mut first).await.is_none());
            }
            assert!(reader.read(|| async { true }).await);
            assert!(!reader.read(|| async { false }).await);
        });
    }

    #[test]
    fn a_cancel_ends_with_its_work() {
        let works = Works::default();
        assert!(!works.cancel("home"));
        works.begin("home", 1);
        assert!(works.cancel("home") && !works.cancel("home"));
        assert!(works.is_canceled("home"));
        // Clicked after the result, before the row shows it: gone with the work.
        works.end("home");
        works.begin("home", 2);
        assert!(!works.is_canceled("home"));
        assert_eq!(works.on("home"), Some(2));
        assert_eq!(works.all(), [("home".to_owned(), 2)]);
    }
}
