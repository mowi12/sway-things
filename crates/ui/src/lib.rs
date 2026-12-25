// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! `sway-things-ui`: the components, the look and the motion of the Sway Things app.
//!
//! A component takes plain values and reports what the user did. It knows no setting, no page, no
//! D-Bus and no sway: of the core it uses only the color math ([`sway_things_core::theme`] with its
//! [`Color`](sway_things_core::command::Color)). So the gallery (`just gallery`) can show every
//! component in every state without touching the system.
//!
//! - [`motion`]: the only place for durations, and the spring everything that moves uses.
//! - [`wait`]: what a control shows between a click and the answer of the system.
//! - [`Switch`] and [`WaitButton`]: the controls that show such a wait.
//! - [`Message`]: errors, warnings and notes. [`Unfold`] and [`Drain`] are the parts that move in it.
//! - [`Check`], [`Radio`], [`Segments`] and [`Meter`]: choices, and how far a task is.
//! - [`Toggle`]: a button that stays pressed.
//! - [`Password`]: a password whose dots can be counted.
//! - [`tabs`](tabs()) and [`Glide`]: tabs and the list of a sidebar, whose highlight glides.
//!   [`Pages`] are what is below the tabs.
//! - [`Slider`], [`copy_button`] and [`appear`](appear()): a handle with the value on it, a tick once
//!   something was copied, and menus and dialogs that fade in.
//! - [`Glyph`]: icons that change their shape with their state.
//! - [`Field`]: the outline that closes around everything to type in.
//! - [`choices`](choices()) and [`Swap`]: a drop-down, and a text that gives way to another one.
//! - [`number`]: a number field whose buttons are easy to tell from it.
//! - [`ColorPicker`], [`FontPicker`] and [`DatePicker`]: what is picked from a lot. [`date::time`] is
//!   the time of the day, and [`Swatch`] a sample of a color.
//! - [`loupe`]: a magnifying glass over the screens, to pick a color from them.
//! - [`Search`], [`Shortcut`], [`name`] and [`tile`]: a search, the keys of a shortcut, a name or an
//!   emoji to change, and pictures to pick one from.
//! - [`reveal`](reveal()): scrolls to a row that was searched, and lets it stand out.
//! - [`Code`]: the text of a file or a command, with its parts in color.
//! - [`Scene`]: one page after the other, each of which fades in. [`Pinned`] keeps the head of a page
//!   in view while the rest scrolls.
//! - [`Sidebar`]: the pages of the app beside the one that is shown, as icons in a narrow window.
//! - [`tip`] and [`ask`]: tooltips, keys, filters, empty places, and questions in their own window.
//! - [`Busy`]: the ring of such a wait alone, beside a text.
//! - [`tokens`] and [`style`]: the colors and sizes of the look, and its stylesheet.

#![warn(missing_docs)]

mod appear;
pub mod ask;
mod busy;
mod check;
pub mod choices;
pub mod code;
pub mod color_code;
mod color_field;
pub mod color_picker;
pub mod copy_button;
pub mod date;
mod detent;
mod drain;
pub mod field;
mod folding;
mod follow;
pub mod font_picker;
mod glide;
pub mod glyph;
mod hsv;
pub mod loupe;
pub mod message;
pub mod meter;
pub mod motion;
pub mod name;
pub mod number;
mod outline;
pub mod pages;
pub mod password;
mod pinned;
mod radio;
mod reveal;
mod ring;
mod scene;
pub mod search;
mod segments;
pub mod shortcut;
pub mod sidebar;
mod slider;
pub mod style;
pub mod swap;
mod swatch;
mod switch;
mod tabs;
mod taken;
pub mod tile;
pub mod tip;
mod toggle;
pub mod tokens;
mod track;
mod unfold;
pub mod wait;
mod wait_button;

pub use appear::{appear, fades_in, open_inward};
pub use busy::Busy;
pub use check::Check;
pub use choices::choices;
pub use code::Code;
pub use color_picker::ColorPicker;
pub use date::DatePicker;
pub use drain::Drain;
pub use field::Field;
pub use folding::Folding;
pub use font_picker::FontPicker;
pub use glide::Glide;
pub use glyph::Glyph;
pub use message::Message;
pub use meter::Meter;
pub use pages::Pages;
pub use password::Password;
pub use pinned::Pinned;
pub use radio::Radio;
pub use reveal::reveal;
pub use scene::Scene;
pub use search::Search;
pub use segments::Segments;
pub use shortcut::Shortcut;
pub use sidebar::Sidebar;
pub use slider::Slider;
pub use swap::Swap;
pub use swatch::Swatch;
pub use switch::Switch;
pub use tabs::{tabs, tabs_and_pages};
pub use toggle::Toggle;
pub use unfold::Unfold;
pub use wait_button::WaitButton;
