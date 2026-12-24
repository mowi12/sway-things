// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The messages above the page: a risky change that waits, the state of the include line, changes
//! that wait for a reload of sway, and problems that aren't one setting's.

use gtk::prelude::*;
use sway_things_ui::Message;
use sway_things_ui::message::{Kind, Placement};

use super::Clamp;

/// The messages above the page, each folded away until it says something.
#[derive(Debug)]
pub struct Banners {
    /// Keeps or reverts the risky change that waits.
    pub safety: Message,
    /// Why everything is read-only, or that some of the user's lines win.
    pub status: Message,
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
            status: banner(Kind::Info),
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
        for banner in [&self.safety, &self.status, &self.reload, &self.problem] {
            stack.append(banner);
        }
        Clamp::for_page(&stack)
    }
}

/// What `banner` says, if it is shown.
pub fn text_of(banner: &Message) -> Option<String> {
    banner.open().then(|| banner.text())
}
