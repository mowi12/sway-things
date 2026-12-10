// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The gallery of the message family: every kind in every placement and every block, on a page of
//! its own that only this test builds. Its contrast is checked like a page's, so a sign or a text
//! that some page shows only in a rare state is checked too.

use super::*;
use sway_things_gui::widgets::PageView;
use sway_things_gui::widgets::message::{self, Kind, Marker};
use sway_things_gui::widgets::text::wrapped;

const KINDS: [(Kind, &str); 6] = [
    (Kind::Plain, "Plain"),
    (Kind::Info, "Info"),
    (Kind::Tip, "Tip"),
    (Kind::Warning, "Warning"),
    (Kind::Error, "Error"),
    (Kind::Success, "Success"),
];

/// A heading for a part of the gallery.
fn heading(text: &str) -> gtk::Label {
    let label = wrapped(text);
    label.add_css_class("heading");
    label
}

/// A text that runs over more than one line, so the sign's place on the first line shows.
fn long(name: &str) -> String {
    format!(
        "{name}: a message long enough to wrap onto a second line, so the sign stays beside the \
         first line and the button is centered on the whole text."
    )
}

/// Every kind in every placement, then the blocks: a command to copy, lines, numbered steps,
/// steps with signs, notes, a line with a button and a tip that can be put away.
fn gallery() -> gtk::Box {
    let column = gtk::Box::new(gtk::Orientation::Vertical, 12);
    column.append(&heading("Inline"));
    for (kind, name) in KINDS {
        column.append(&message::new(kind, &long(name)));
    }
    column.append(&heading("Framed"));
    for (kind, name) in KINDS {
        let text = wrapped(&long(name));
        column.append(&message::framed(
            kind,
            &message::blocks(&[text.upcast_ref()]),
            &[&gtk::Button::with_label("Action")],
        ));
    }
    column.append(&heading("Banner"));
    for (kind, name) in KINDS {
        let text = wrapped(&long(name));
        column.append(&message::banner(
            kind,
            &text,
            &[&gtk::Button::with_label("Action")],
        ));
    }
    column.append(&heading("Blocks"));
    column.append(&message::command(
        Kind::Info,
        "Install the missing tool:",
        "sudo zypper install ddcutil",
    ));
    let intro = wrapped("A program starts with sway and does this:");
    let what = message::lines(&[
        wrapped("Locks the screen after 5 minutes").upcast_ref(),
        wrapped("Turns the displays off after 10 minutes").upcast_ref(),
    ]);
    let numbered: Vec<gtk::Box> = (1..=3)
        .map(|number| {
            let text = wrapped(&format!("Step {number} of three."));
            let button = gtk::Button::with_label("Open in Editor");
            message::step(
                Marker::Number(number),
                &[text.upcast_ref()],
                (number == 1).then_some(button.upcast_ref()),
            )
        })
        .collect();
    column.append(&message::framed(
        Kind::Warning,
        &message::blocks(&[
            intro.upcast_ref(),
            what.upcast_ref(),
            message::steps(&numbered).upcast_ref(),
        ]),
        &[],
    ));
    let signed: Vec<gtk::Box> = [
        (Marker::Sign(Kind::Success), "Installed"),
        (Marker::Sign(Kind::Warning), "Not configured"),
        (Marker::Unknown, "Not known yet"),
    ]
    .into_iter()
    .map(|(marker, text)| message::step(marker, &[wrapped(text).upcast_ref()], None))
    .collect();
    column.append(&message::steps(&signed));
    let notes = message::notes();
    notes.append(&message::new(Kind::Plain, "A note below a row, dimmed."));
    notes.append(&message::new(Kind::Warning, "A warning below a row."));
    column.append(&notes);
    column.append(&message::line(
        Kind::Info,
        "A line with a button at its end.",
        &[&gtk::Button::with_label("Reload Sway")],
    ));
    let tip = message::framed(Kind::Tip, &wrapped("A tip that can be put away."), &[]);
    message::closable(&tip, || {});
    column.append(&tip);
    column
}

/// The gallery on a page, light or dark as `scheme` says, checked a window height at a time.
pub(crate) fn check_gallery_screen(screenshots: Option<&Path>, scheme: &str) -> Outcome {
    let page = PageView::new("Messages", "Every kind, placement and block.", &gallery());
    let window = gtk::Window::new();
    window.set_default_size(720, 900);
    window.set_child(Some(&page));
    window.present();
    let outcome = check_scrolled(&window, screenshots, scheme);
    window.destroy();
    outcome
}

fn check_scrolled(window: &gtk::Window, screenshots: Option<&Path>, scheme: &str) -> Outcome {
    settle(window)?;
    let scroller = find::<gtk::ScrolledWindow>(window.upcast_ref())
        .ok_or_else(|| "  the gallery has no scrolled window".to_owned())?;
    let adjustment = scroller.vadjustment();
    let mut problems = String::new();
    let mut screen = 0;
    loop {
        wait_for_paint(window)?;
        let name = format!("gallery--{scheme}-{screen}.png");
        problems.push_str(&check_screen(
            window,
            screenshots.map(|dir| dir.join(&name)),
        )?);
        let bottom = adjustment.upper() - adjustment.page_size();
        if adjustment.value() >= bottom {
            break;
        }
        adjustment.set_value((adjustment.value() + adjustment.page_size() * 0.8).min(bottom));
        settle(window)?;
        screen += 1;
    }
    if problems.is_empty() {
        Ok(())
    } else {
        Err(problems)
    }
}
