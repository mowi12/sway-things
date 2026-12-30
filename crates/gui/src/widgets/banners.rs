// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The messages above the page: a risky change or a new bar that waits, the state of the include line, another
//! version that runs the hooks, changes that wait for a reload of sway, and problems that aren't
//! one setting's.

use gtk::prelude::*;
use sway_things_ui::Message;
use sway_things_ui::message::{Kind, Placement};

use super::Clamp;

/// The messages above the page, each folded away until it says something.
#[derive(Debug)]
pub struct Banners {
    /// Keeps or reverts the risky change that waits.
    pub safety: Message,
    /// Keeps the new bar that waits, or goes back to the one before.
    pub bar: Message,
    /// Why everything is read-only, or that some of the user's lines win.
    pub status: Message,
    /// Another version of `sway-things` runs the hooks of sway.
    pub hooks: Message,
    /// Changes wait for a reload of sway.
    pub reload: Message,
    /// Something failed that isn't one setting's.
    pub problem: Message,
}

impl Default for Banners {
    fn default() -> Self {
        let banner = |kind| Message::new(kind, Placement::Banner, "");
        Self {
            safety: banner(Kind::Warning),
            bar: banner(Kind::Warning),
            status: banner(Kind::Info),
            hooks: banner(Kind::Warning),
            reload: banner(Kind::Info),
            problem: banner(Kind::Error),
        }
    }
}

impl Banners {
    /// The banners below each other, as wide as a page.
    pub fn stack(&self) -> Clamp {
        let stack = gtk::Box::new(gtk::Orientation::Vertical, 0);
        stack.add_css_class("st-banners");
        for banner in [
            &self.safety,
            &self.bar,
            &self.status,
            &self.hooks,
            &self.reload,
            &self.problem,
        ] {
            stack.append(banner);
        }
        Clamp::for_page(&stack)
    }
}

/// What `banner` says, if it is shown.
pub fn text_of(banner: &Message) -> Option<String> {
    banner.open().then(|| banner.text())
}
