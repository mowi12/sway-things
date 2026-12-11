// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! A message: everything the app tells the user in words, from a banner above the page to a
//! framed notice on it, a line below a control or a note under a row. Every message has a kind,
//! which picks its sign and the sign's color; the text stays in the normal color, so it is
//! readable in every theme. The sign sits on the first line of the text, the buttons at the end,
//! centered on the message.
//!
//! A message holds text or blocks: [`blocks`] stacks text, commands to copy and [`lines`];
//! [`steps`] lists what to do, each [`step`] marked by its number or a sign.

use gtk::glib;
use gtk::prelude::*;

use crate::i18n::{msg, tr};

/// What a message is about, which picks its sign and the sign's color.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// A neutral note: dimmed text without a sign.
    Plain,
    /// Worth knowing; nothing is wrong.
    Info,
    /// A suggestion that can be put away.
    Tip,
    /// Something may not work as the user expects.
    Warning,
    /// Something failed.
    Error,
    /// Something worked or is as it should be.
    Success,
}

/// Every kind.
const KINDS: [Kind; 6] = [
    Kind::Plain,
    Kind::Info,
    Kind::Tip,
    Kind::Warning,
    Kind::Error,
    Kind::Success,
];

impl Kind {
    /// The name of the sign of the kind, if it has one.
    fn icon_name(self) -> Option<&'static str> {
        match self {
            Self::Plain => None,
            Self::Info => Some("help-about-symbolic"),
            Self::Tip => Some("dialog-information-symbolic"),
            Self::Warning => Some("dialog-warning-symbolic"),
            Self::Error => Some("dialog-error-symbolic"),
            Self::Success => Some("object-select-symbolic"),
        }
    }

    /// The style class of the kind.
    fn class(self) -> &'static str {
        match self {
            Self::Plain => "st-plain",
            Self::Info => "st-info",
            Self::Tip => "st-tip",
            Self::Warning => "st-warning",
            Self::Error => "st-error",
            Self::Success => "st-success",
        }
    }
}

/// Where a message stands, which picks its frame and spacing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Placement {
    /// In a row, a dialog or below a control, without a frame.
    Inline,
    /// On a page, framed like a section list.
    Framed,
    /// Above the page, across the window.
    Banner,
}

impl Placement {
    /// The style class of the placement.
    fn class(self) -> &'static str {
        match self {
            Self::Inline => "st-inline",
            Self::Framed => "st-notice",
            Self::Banner => "st-banner",
        }
    }

    /// The space between the sign, the content and the buttons.
    fn spacing(self) -> i32 {
        match self {
            Self::Inline => 8,
            Self::Framed | Self::Banner => 12,
        }
    }
}

/// The size of a sign, in pixels.
const ICON_SIZE: i32 = 16;

/// An inline message of `kind` with `text`.
pub fn new(kind: Kind, text: impl Into<crate::i18n::Rich>) -> gtk::Box {
    wrap(kind, &crate::widgets::text::wrapped(text))
}

/// `label` as the text of an inline message of `kind`. The message shows only while `label`
/// does, so code that sets the label's text and visibility keeps working.
pub fn wrap(kind: Kind, label: &gtk::Label) -> gtk::Box {
    crate::widgets::text::wrap(label);
    label.set_hexpand(true);
    label.set_valign(gtk::Align::Start);
    let line = gtk::Box::new(gtk::Orientation::Horizontal, Placement::Inline.spacing());
    line.add_css_class("st-message");
    line.add_css_class(Placement::Inline.class());
    let sign = sign(kind);
    sign.set_valign(gtk::Align::Start);
    line.append(&sign);
    line.append(label);
    align_to_first_line(&sign, label);
    line.set_margin_top(label.margin_top());
    line.set_margin_bottom(label.margin_bottom());
    label.set_margin_top(0);
    label.set_margin_bottom(0);
    label
        .bind_property("visible", &line, "visible")
        .sync_create()
        .build();
    set_kind(&line, kind);
    line
}

/// An inline message of `kind` with `text` and `buttons` at its end, centered on it.
pub fn line(kind: Kind, text: impl Into<crate::i18n::Rich>, buttons: &[&gtk::Button]) -> gtk::Box {
    let message = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    assemble(
        &message,
        Placement::Inline,
        kind,
        crate::widgets::text::wrapped(text).upcast_ref(),
    );
    for button in buttons {
        add_button(&message, *button);
    }
    message
}

/// A framed message of `kind` on a page that shows `content` (text or [`blocks`]) and `buttons`.
pub fn framed(kind: Kind, content: &impl IsA<gtk::Widget>, buttons: &[&gtk::Button]) -> gtk::Box {
    let message = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    fill(&message, kind, content, buttons);
    message
}

/// Makes `message` a framed message of `kind` that shows `content` and `buttons`.
pub fn fill(
    message: &gtk::Box,
    kind: Kind,
    content: &impl IsA<gtk::Widget>,
    buttons: &[&gtk::Button],
) {
    assemble(message, Placement::Framed, kind, content.upcast_ref());
    for button in buttons {
        add_button(message, *button);
    }
}

/// A framed message of `kind` on a page: `text`, then `command` to copy.
pub fn command(kind: Kind, text: impl Into<crate::i18n::Rich>, command: &str) -> gtk::Box {
    let content = blocks(&[
        crate::widgets::text::wrapped(text).upcast_ref(),
        crate::widgets::CopyBlock::command(command)
            .widget()
            .upcast_ref(),
    ]);
    framed(kind, &content, &[])
}

/// A banner of `kind` above the page with `text` and `buttons`.
pub fn banner(kind: Kind, text: &gtk::Label, buttons: &[&gtk::Button]) -> gtk::Box {
    crate::widgets::text::wrap(text);
    let message = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    assemble(&message, Placement::Banner, kind, text.upcast_ref());
    for button in buttons {
        add_button(&message, *button);
    }
    message
}

/// Puts the sign of `kind` and `content` into `message`, a message at `placement`.
fn assemble(message: &gtk::Box, placement: Placement, kind: Kind, content: &gtk::Widget) {
    message.set_orientation(gtk::Orientation::Horizontal);
    message.set_spacing(placement.spacing());
    message.add_css_class("st-message");
    message.add_css_class(placement.class());
    // The sign and the content center together on the buttons; the sign keeps to the first line.
    let lead = gtk::Box::new(gtk::Orientation::Horizontal, placement.spacing());
    lead.set_hexpand(true);
    lead.set_valign(gtk::Align::Center);
    let sign = sign(kind);
    sign.set_valign(gtk::Align::Start);
    lead.append(&sign);
    content.set_hexpand(true);
    content.set_valign(gtk::Align::Start);
    lead.append(content);
    if let Some(label) = first_label(content) {
        align_to_first_line(&sign, &label);
    }
    message.append(&lead);
    set_kind(message, kind);
}

/// Adds `button` at the end of `message`.
pub fn add_button(message: &gtk::Box, button: &impl IsA<gtk::Widget>) {
    button.set_valign(gtk::Align::Center);
    message.append(button);
}

/// Gives `message` a close button at its end, for a tip that can be put away. A click hides the
/// message and calls `closed`.
pub fn closable(message: &gtk::Box, closed: impl Fn() + 'static) {
    let close = gtk::Button::from_icon_name("window-close-symbolic");
    close.add_css_class("flat");
    close.set_tooltip_text(Some(tr(msg!("Dismiss"))));
    close.update_property(&[gtk::accessible::Property::Label(tr(msg!(
        "Dismiss the tip"
    )))]);
    let shown = message.downgrade();
    close.connect_clicked(move |_| {
        closed();
        if let Some(message) = shown.upgrade() {
            message.set_visible(false);
        }
    });
    add_button(message, &close);
}

/// Gives `message`, made here, the kind `kind`: its sign, and for an inline one whether its text
/// is dimmed.
pub fn set_kind(message: &gtk::Box, kind: Kind) {
    for other in KINDS {
        message.remove_css_class(other.class());
    }
    message.add_css_class(kind.class());
    let lead = message.first_child();
    let sign = lead
        .clone()
        .and_downcast::<gtk::Image>()
        .or_else(|| lead.and_then(|lead| lead.first_child()).and_downcast());
    if let Some(sign) = sign {
        set_sign(&sign, kind);
    }
    if message.has_css_class(Placement::Inline.class()) {
        if let Some(label) = text_of(message) {
            if kind == Kind::Plain {
                label.add_css_class(crate::style::DIM);
            } else {
                label.remove_css_class(crate::style::DIM);
            }
        }
    }
}

/// The text of `message`, made here: the label of [`wrap`], else the first label of its content.
fn text_of(message: &gtk::Box) -> Option<gtk::Label> {
    let first = message.first_child()?;
    if first.is::<gtk::Image>() {
        return message.last_child().and_downcast();
    }
    first.last_child().as_ref().and_then(first_label)
}

/// Shows the inline message whose text is `label`, made by [`wrap`], as one of `kind`.
pub fn show_as(label: &gtk::Label, kind: Kind) {
    if let Some(line) = label.parent().and_downcast::<gtk::Box>() {
        set_kind(&line, kind);
    }
}

/// A status icon of `kind` in its color, centered on its line. It is decoration; a caller
/// whose icon says something no text says gives it a tooltip and an accessible label.
pub fn icon(kind: Kind) -> gtk::Image {
    let icon = sign(kind);
    icon.set_valign(gtk::Align::Center);
    icon
}

/// Gives `icon`, made by [`icon`], the look of `kind`.
pub fn set_icon(icon: &gtk::Image, kind: Kind) {
    set_sign(icon, kind);
}

/// The sign of `kind`: hidden for a plain message.
fn sign(kind: Kind) -> gtk::Image {
    let sign = gtk::Image::new();
    sign.set_pixel_size(ICON_SIZE);
    sign.set_accessible_role(gtk::AccessibleRole::Presentation);
    set_sign(&sign, kind);
    sign
}

/// Gives `sign` the icon and color of `kind`.
fn set_sign(sign: &gtk::Image, kind: Kind) {
    sign.add_css_class("st-sign");
    for other in KINDS {
        sign.remove_css_class(other.class());
    }
    sign.add_css_class(kind.class());
    sign.set_icon_name(kind.icon_name());
    sign.set_visible(kind.icon_name().is_some());
}

/// A box for the notes under a row of a section list, in a row of its own: messages, plain or of
/// a kind, one below the other in the row's text column. The row shows only while the box does.
pub fn notes() -> gtk::Box {
    let notes = gtk::Box::new(gtk::Orientation::Vertical, 6);
    notes.add_css_class("st-notes");
    let sync = |notes: &gtk::Box| {
        if let Some(parent) = notes.parent() {
            parent.set_visible(notes.is_visible());
        }
    };
    notes.connect_parent_notify(sync);
    notes.connect_visible_notify(sync);
    notes
}

/// The parts of a message's content stacked: text, commands to copy, [`lines`], [`steps`].
pub fn blocks(parts: &[&gtk::Widget]) -> gtk::Box {
    let blocks = gtk::Box::new(gtk::Orientation::Vertical, 8);
    for part in parts {
        blocks.append(*part);
    }
    blocks
}

/// Lines that belong to the text above them, such as what a program does: indented, close.
pub fn lines(parts: &[&gtk::Widget]) -> gtk::Box {
    let lines = gtk::Box::new(gtk::Orientation::Vertical, 4);
    lines.add_css_class("st-lines");
    for part in parts {
        lines.append(*part);
    }
    lines
}

/// What marks a step: its number, or a sign for whether it is done.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Marker {
    /// The step's place in the order, from 1.
    Number(usize),
    /// Done ([`Kind::Success`]) or not ([`Kind::Warning`], [`Kind::Error`]).
    Sign(Kind),
    /// Not known yet.
    Unknown,
}

/// A step of [`steps`]: `marker`, then `content` (a text, commands to copy, lines), and
/// `button`, if any, at its end.
pub fn step(marker: Marker, content: &[&gtk::Widget], button: Option<&gtk::Widget>) -> gtk::Box {
    let step = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    step.add_css_class("st-step");
    let body = gtk::Box::new(gtk::Orientation::Vertical, 6);
    body.set_hexpand(true);
    for part in content {
        body.append(*part);
    }
    let mark: gtk::Widget = match marker {
        Marker::Number(number) => {
            let label = gtk::Label::new(Some(&format!("{number}.")));
            label.add_css_class("st-step-number");
            label.set_xalign(0.0);
            label.upcast()
        }
        Marker::Sign(kind) => sign(kind).upcast(),
        Marker::Unknown => {
            let sign = sign(Kind::Plain);
            sign.set_icon_name(Some("dialog-question-symbolic"));
            sign.set_visible(true);
            sign.upcast()
        }
    };
    mark.set_valign(gtk::Align::Start);
    if let (Some(sign), Some(label)) = (
        mark.downcast_ref::<gtk::Image>(),
        first_label(body.upcast_ref()),
    ) {
        align_to_first_line(sign, &label);
    }
    step.append(&mark);
    step.append(&body);
    if let Some(button) = button {
        button.set_valign(gtk::Align::Center);
        step.append(button);
    }
    step
}

/// `steps`, made by [`step`], one below the other.
pub fn steps(steps: &[gtk::Box]) -> gtk::Box {
    let list = gtk::Box::new(gtk::Orientation::Vertical, 8);
    list.add_css_class("st-steps");
    for step in steps {
        list.append(step);
    }
    list
}

/// The first label in `widget`, itself included, depth first.
fn first_label(widget: &gtk::Widget) -> Option<gtk::Label> {
    if let Some(label) = widget.downcast_ref::<gtk::Label>() {
        return Some(label.clone());
    }
    let mut child = widget.first_child();
    while let Some(widget) = child {
        if let Some(label) = first_label(&widget) {
            return Some(label);
        }
        child = widget.next_sibling();
    }
    None
}

/// Keeps `sign` on the middle of the first line of `label`, whose font may change.
fn align_to_first_line(sign: &gtk::Image, label: &gtk::Label) {
    label.connect_map(glib::clone!(
        #[weak]
        sign,
        move |label| {
            let metrics = label.pango_context().metrics(None, None);
            let units = metrics.height().max(metrics.ascent() + metrics.descent());
            let line = (units + gtk::pango::SCALE / 2) / gtk::pango::SCALE;
            sign.set_margin_top(((line - ICON_SIZE) / 2).max(0));
        }
    ));
}
