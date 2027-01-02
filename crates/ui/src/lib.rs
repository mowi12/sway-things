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
//! - [`tabs`](tabs()): tabs whose line glides. [`Pages`] are what is below them.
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
//! - [`announce`](announce()): what a screen reader says at once.
//! - [`tip`] and [`ask`]: tooltips, keys, and questions in their own window.
//! - [`TurnButton`]: a button to do something again or to take it back, whose arrow turns.
//! - [`Reorder`]: rows that are dragged to another place. [`Room`]: the place for one that comes from
//!   another list.
//! - [`Disc`]: a short number on a disc, such as that of a display.
//! - [`Row`]: the row of a setting with its control. [`RowLayout`] is how its parts stand, and
//!   [`Group`] a row that unfolds those that belong together.
//! - [`PictureRow`]: a thing in a list that is known by how it looks, its picture over the whole width.
//! - [`PageHeader`], [`Empty`] and [`NotePlace`]: the title of a page, what it shows without content,
//!   and the note with _Undo_ over its bottom.
//! - [`badge`](badge()): a word or two about the thing it is next to. [`icon_tile`](icon_tile()):
//!   the icon in front of it.
//! - [`linked`](linked()): a text with links in it.
//! - [`Ink`]: how much ink is left, in its color.
//! - [`Checklist`]: some of several, in an order of one's own.
//! - [`SmallDesktop`]: a small desktop on which the notification panel slides in and out.
//! - [`KeyPicture`]: a keyboard with what is on its keys.
//! - [`Busy`]: the ring of such a wait alone, beside a text.
//! - [`tokens`] and [`style`]: the colors and sizes of the look, and its stylesheet.

#![warn(missing_docs)]

mod announce;
mod appear;
pub mod ask;
pub mod badge;
pub mod blocks;
mod busy;
mod check;
mod checklist;
pub mod choices;
pub mod code;
pub mod color_code;
mod color_field;
pub mod color_picker;
pub mod copy_button;
pub mod date;
mod detent;
mod disc;
mod drain;
mod empty;
pub mod field;
mod folding;
mod follow;
pub mod font_picker;
pub mod glyph;
mod group;
mod hsv;
pub mod icon_tile;
mod ink;
pub mod key_picture;
pub mod linked;
pub mod loupe;
pub mod message;
pub mod meter;
pub mod motion;
pub mod name;
mod note;
pub mod number;
mod outline;
mod page_header;
pub mod pages;
pub mod password;
mod picture_row;
mod pinned;
pub mod places;
mod radio;
pub mod reorder;
mod reveal;
mod ring;
mod room;
mod row;
mod row_layout;
pub mod scene;
pub mod search;
mod segments;
pub mod shelf;
pub mod shortcut;
pub mod sidebar;
pub mod sign;
mod slider;
pub mod small_desktop;
mod still;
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
pub mod turn;
mod unfold;
pub mod wait;
mod wait_button;
mod wheel;

pub use announce::announce;
pub use appear::{appear, fades_in, open_inward};
pub use badge::badge;
pub use busy::Busy;
pub use check::Check;
pub use checklist::Checklist;
pub use choices::choices;
pub use code::Code;
pub use color_picker::ColorPicker;
pub use date::DatePicker;
pub use disc::Disc;
pub use drain::Drain;
pub use empty::Empty;
pub use field::Field;
pub use folding::Folding;
pub use font_picker::FontPicker;
pub use glyph::Glyph;
pub use group::Group;
pub use icon_tile::icon_tile;
pub use ink::Ink;
pub use key_picture::KeyPicture;
pub use linked::linked;
pub use message::Message;
pub use meter::Meter;
pub use note::NotePlace;
pub use page_header::PageHeader;
pub use pages::Pages;
pub use password::Password;
pub use picture_row::PictureRow;
pub use pinned::Pinned;
pub use places::Places;
pub use radio::Radio;
pub use reorder::Reorder;
pub use reveal::reveal;
pub use room::Room;
pub use row::Row;
pub use row_layout::{RowLayout, TEXT_WIDTH};
pub use scene::Scene;
pub use search::Search;
pub use segments::Segments;
pub use shelf::Shelf;
pub use shortcut::Shortcut;
pub use sidebar::Sidebar;
pub use slider::Slider;
pub use small_desktop::SmallDesktop;
pub use swap::Swap;
pub use swatch::Swatch;
pub use switch::Switch;
pub use tabs::{tabs, tabs_and_pages};
pub use toggle::Toggle;
pub use turn::TurnButton;
pub use unfold::Unfold;
pub use wait_button::WaitButton;
