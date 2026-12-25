// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The Wallpaper page.
//!
//! - A notice for each line of the user's config that starts a wallpaper tool or script
//!   ([`wallpaper::starters`]), which may draw over the background set here.
//! - The preview: every display that shows a wallpaper as a tile with it, placed and labeled as
//!   on the Displays canvas.
//!   _Same wallpaper on all displays_ edits the values for every output; switched off, a click on
//!   a tile picks the display whose values are edited.
//! - What the edited display shows (a picture, a collection or a color) and where it comes from,
//!   _Next Picture_ for a collection, _Use Default_, the fit and the background color.
//! - Three tabs to pick from, each with its button beside the tabs: the pictures of the wallpaper
//!   folder (`app.wallpaper_folder`, else `~/Pictures`) with its subfolders as chips, after the
//!   _Default_ tile, and the folder's menu; the settings and pictures of the open collection above
//!   the collections; and colors.
//!
//! The default of a display is what it shows once Sway Things stores no wallpaper for it
//! ([`Fallback`]): for one display, what all of them show if Sway Things stores that; else the
//! `bg` line of the user's config; else sway's, no wallpaper. _Use Default_ and the _Default_
//! tile remove the stored values of the edited display (or of all of them), so it comes back.
//!
//! A picked picture is stored with `~/` for the home folder, so settings shared through dotfiles
//! work for every user name. File and collection names are external strings: they are only shown
//! as plain text, and reach sway through the `output` command builder.
//!
//! This module holds what the parts share: the state of the page ([`Ui`]) and the small widget
//! helpers. The parts are `preview`, `stage` (the area its tiles stand in), `pictures`,
//! `collections`, `colors`, `notices`, and `images`, which reads the pictures off the main thread.

use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;

use gtk::prelude::*;
use sway_things_core::command::Color;
use sway_things_core::registry::wallpaper::{COLOR, FILL, IMAGE};
use sway_things_core::registry::{Registry, Value};
use sway_things_core::sway_outputs::Output;
use sway_things_core::wallpaper::{CHANGE, COLLECTION, Collection, INTERVAL, ORDER, PICTURES};
use sway_things_ui::{Scene, Segments, Switch, Unfold, tile};

use crate::i18n::{Msg, msg, tr, trf};
use crate::model::Model;
use crate::model::measure::part;
use crate::style;
use crate::widgets::pickers::ColorPick;
use crate::widgets::setting_row::tilde;
use sway_things_core::participant::Done;

mod collections;
mod colors;
mod images;
mod notices;
mod photos;
mod pictures;
mod preview;
mod shown;
mod stage;

use self::preview::own_outputs;
use crate::widgets::message;

/// The fits, by their choice ids, with their short names.
const FITS: [(&str, Msg); 5] = [
    ("fill", msg!("Fill")),
    ("fit", msg!("Fit")),
    ("stretch", msg!("Stretch")),
    ("center", msg!("Center")),
    ("tile", msg!("Tile")),
];

/// The colors offered on the Colors tab.
const COLORS: [Color; 12] = [
    Color::rgb(0x1d, 0x1d, 0x1d),
    Color::rgb(0x00, 0x00, 0x00),
    Color::rgb(0x28, 0x55, 0x77),
    Color::rgb(0x1b, 0x3a, 0x52),
    Color::rgb(0x1f, 0x33, 0x28),
    Color::rgb(0x3b, 0x6e, 0x4f),
    Color::rgb(0x5b, 0x2a, 0x86),
    Color::rgb(0x8a, 0x3b, 0x2a),
    Color::rgb(0x56, 0x61, 0x6c),
    Color::rgb(0xc3, 0xcf, 0xe2),
    Color::rgb(0xe8, 0xd6, 0xa8),
    Color::rgb(0xf5, 0xf5, 0xf4),
];

/// At most this many pictures of a folder are shown.
const MAX_PICTURES: usize = 240;

/// The size thumbnails are read at, in pixels.
const THUMBNAIL: (i32, i32) = (320, 200);

/// The least size of a picture in the grids, in pixels. In a wider place it grows in its shape.
const TILE: (i32, i32) = (180, 112);

/// The least size of a color on the Colors tab, in pixels.
const SWATCH: (i32, i32) = (64, 40);

/// At most this many tiles stand in a row of a grid; as many as fit, up to it.
const PER_ROW: u32 = 12;

/// The pictures of a folder, each with the name of its subfolder.
type Listing = Vec<(Option<String>, PathBuf)>;

/// What the _Default_ tile shows: a picture, the color behind it, and where both come from.
type Default = (Option<PathBuf>, Color, String);

/// A collection with the pictures in it.
type Filled = (Collection, Vec<PathBuf>);

/// The Wallpaper page's body.
pub fn page(model: &Model) -> gtk::Box {
    let ui = Ui::new(model);
    let body = ui.body.clone();
    ui.refresh();
    let weak = Rc::downgrade(&ui);
    model.connect_changed(move |_| {
        if let Some(ui) = weak.upgrade() {
            ui.refresh();
        }
    });
    // The timers of the collections follow a change through the model; what went wrong shows
    // here.
    let weak = Rc::downgrade(&ui);
    model.connect_followed(move |_, done| {
        if let (Some(ui), Done::Wallpaper(Err(error))) = (weak.upgrade(), done) {
            ui.error.set_text(&error.text().translated());
            ui.error.set_visible(true);
        }
    });
    let weak = Rc::downgrade(&ui);
    model.connect_failed(move |_, key, _, message| {
        let ours = [
            IMAGE, FILL, COLOR, COLLECTION, PICTURES, CHANGE, INTERVAL, ORDER,
        ];
        if let (Some(ui), true) = (weak.upgrade(), ours.contains(&key)) {
            ui.error.set_text(message);
            ui.error.set_visible(true);
        }
    });
    // The widgets live as long as the page; the shared parts as long as the widgets.
    body.connect_destroy(move |_| drop(Rc::clone(&ui)));
    body
}

/// Each display that shows a picture as its wallpaper, by its short name, with the picture: for
/// the colors from the wallpaper on the Windows page.
pub(crate) fn pictures_shown(model: &Model) -> Vec<(String, PathBuf)> {
    shown::outputs(model)
        .iter()
        .filter_map(|output| {
            let picture = shown::picture_of(model, Some(output.identifier()))?;
            Some((crate::widgets::displays::short_label(output), picture))
        })
        .collect()
}

/// At most `most` colors of `picture`, read off the main loop.
pub(crate) async fn palette_of(picture: PathBuf, most: usize) -> Vec<Color> {
    images::palette_of(picture, most).await
}

/// What an output shows.
#[derive(Debug, Clone, PartialEq)]
enum Look {
    /// A picture, as stored.
    Picture(String),
    /// A collection, by name, with its current picture.
    Collection(String, Option<PathBuf>),
    /// The background color alone.
    Color,
}

/// What an output shows once Sway Things stores no wallpaper for it.
#[derive(Debug, Clone, PartialEq)]
enum Fallback {
    /// What every output shows, as Sway Things stores it: for an output of its own.
    AllDisplays,
    /// What the `bg` line of the user's config sets: the picture (`None` for the color alone,
    /// or a path the page can't follow, like one with a variable), the fit and the color, with
    /// the file and number of the line.
    Config {
        image: Option<String>,
        fill: Option<String>,
        color: Color,
        file: PathBuf,
        line: usize,
    },
    /// No `bg` line: sway starts no swaybg, and the screen stays black.
    Sway,
}

/// What an output shows, as the page names it with an icon.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Picture,
    Collection,
    Color,
}

impl Kind {
    /// The icon of the kind, before the name of what an output shows and on its tile.
    fn icon(self) -> &'static str {
        match self {
            Self::Picture => "image-x-generic-symbolic",
            Self::Collection => "view-grid-symbolic",
            Self::Color => "color-select-symbolic",
        }
    }
}

/// The parts of the page and what it shows.
struct Ui {
    model: Model,
    body: gtk::Box,
    error: gtk::Label,
    notices: gtk::Box,
    same: Switch,
    preview: stage::Stage,
    /// What the edited output shows: its kind as an icon, its name, the kind with where it is,
    /// and for a collection its pictures and when they change.
    kind: gtk::Image,
    title: gtk::Label,
    detail: gtk::Label,
    more: gtk::Label,
    /// Where what the edited output shows comes from, while it is the default.
    origin: gtk::Label,
    /// Why the edited output's picture can't be shown, if it can't.
    warning: gtk::Label,
    next: gtk::Button,
    use_default: gtk::Button,
    fits: Segments,
    color: ColorPick,
    folder_button: gtk::MenuButton,
    chips: gtk::FlowBox,
    pictures: gtk::FlowBox,
    pictures_empty: gtk::Label,
    /// The Collections tab: the collections, or the open one.
    views: Scene,
    /// All collections.
    overview: gtk::Box,
    collections: gtk::FlowBox,
    collections_empty: gtk::Label,
    editor: Editor,
    /// The Sway Things wallpaper photos.
    photos: photos::Photos,
    colors: gtk::FlowBox,
    /// Whether the outputs are edited one by one; `None` until the user switches.
    separate: Cell<Option<bool>>,
    /// The output whose values are edited while they are edited one by one.
    selected: RefCell<Option<String>>,
    /// The collection that is open on the Collections tab; `None` while it shows all of them.
    open: RefCell<Option<String>>,
    /// The folder whose pictures are listed, and its pictures with their subfolders.
    listed: RefCell<Option<(PathBuf, Listing)>>,
    /// The subfolder the pictures are filtered by.
    chip: RefCell<Option<String>>,
    /// What the _Default_ tile shows, and where it comes from.
    shown_default: RefCell<Option<Default>>,
    /// The pictures of the grid, in order.
    shown_pictures: RefCell<Vec<PathBuf>>,
    /// The collections of the grid with their pictures, in order.
    shown_collections: RefCell<Vec<Filled>>,
    /// The picture of the edited output whose readability is checked.
    checked: RefCell<Option<PathBuf>>,
    /// Set while the widgets are brought to the model, so their signals change nothing.
    syncing: Cell<bool>,
}

/// The settings and pictures of the open collection.
struct Editor {
    page: gtk::Box,
    back: gtk::Button,
    name: gtk::Label,
    changes: Segments,
    /// The row of the interval, while the pictures change after one.
    every: Unfold,
    interval: gtk::SpinButton,
    unit: gtk::DropDown,
    orders: Segments,
    count: gtk::Label,
    members: gtk::FlowBox,
    /// The collection `members` show, and its entries in order.
    shown: RefCell<(String, Vec<String>)>,
}

impl Ui {
    fn new(model: &Model) -> Rc<Self> {
        let body = gtk::Box::new(gtk::Orientation::Vertical, 18);
        body.add_css_class("st-wallpaper");
        let error = gtk::Label::new(None);
        crate::widgets::text::wrap(&error);
        error.set_visible(false);
        let notices = gtk::Box::new(gtk::Orientation::Vertical, 6);

        let same = Switch::new();
        let preview = stage::Stage::default();
        let kind = gtk::Image::from_icon_name(Kind::Picture.icon());
        kind.set_valign(gtk::Align::Start);
        kind.set_accessible_role(gtk::AccessibleRole::Presentation);
        kind.add_css_class("st-wallpaper-kind");
        let title = label("st-wallpaper-title");
        title.add_css_class("heading");
        let detail = label(style::DIM);
        let more = label(style::DIM);
        let origin = label(style::DIM);
        let warning = label("st-wallpaper-warning");
        warning.set_visible(false);
        let next = gtk::Button::with_label(tr(msg!("Next Picture")));
        next.set_valign(gtk::Align::Center);
        let use_default = gtk::Button::with_label(tr(msg!("Use Default")));
        use_default.set_valign(gtk::Align::Center);
        let fits = segments(tr(msg!("Fit")), &FITS.each_ref().map(|(_, name)| tr(*name)));
        let color = ColorPick::new(tr(msg!("Background color")), false);
        color
            .button
            .set_tooltip_text(Some(tr(msg!("Background color"))));

        let folder_button = gtk::MenuButton::new();
        let chips = gtk::FlowBox::new();
        chips.set_selection_mode(gtk::SelectionMode::None);
        chips.set_column_spacing(6);
        chips.set_row_spacing(6);
        chips.set_max_children_per_line(12);
        chips.add_css_class("st-wallpaper-chips");
        let pictures = grid(tr(msg!("Pictures")), PER_ROW);
        let pictures_empty = label(style::DIM);
        let collections = grid(tr(msg!("Collections")), PER_ROW);
        let collections_empty = label(style::DIM);
        collections_empty.set_text(tr(msg!(
            "No collections yet. A collection is a set of pictures and folders whose pictures \
             take turns."
        )));
        let colors = grid(tr(msg!("Colors")), 12);

        let ui = Rc::new(Self {
            model: model.clone(),
            body,
            error,
            notices,
            same,
            preview,
            kind,
            title,
            detail,
            more,
            origin,
            warning,
            next,
            use_default,
            fits,
            color,
            folder_button,
            chips,
            pictures,
            pictures_empty,
            views: Scene::default(),
            overview: gtk::Box::new(gtk::Orientation::Vertical, 14),
            collections,
            collections_empty,
            editor: Editor::new(),
            photos: photos::Photos::new(),
            colors,
            separate: Cell::new(None),
            selected: RefCell::new(None),
            open: RefCell::new(None),
            listed: RefCell::new(None),
            chip: RefCell::new(None),
            shown_default: RefCell::new(None),
            shown_pictures: RefCell::new(Vec::new()),
            shown_collections: RefCell::new(Vec::new()),
            checked: RefCell::new(None),
            syncing: Cell::new(false),
        });
        ui.build();
        ui
    }

    /// Puts the parts together and connects their signals.
    fn build(self: &Rc<Self>) {
        self.body
            .append(&message::wrap(message::Kind::Error, &self.error));
        self.body.append(&self.notices);
        self.body.append(&self.current_card());
        self.editor_page();
        self.photos_panel();
        self.body.append(&self.tabs());
    }

    /// The tabs: pictures, collections and colors, each with its button beside the tabs.
    fn tabs(self: &Rc<Self>) -> gtk::Box {
        let pages = [
            (
                self.pictures_tab().upcast::<gtk::Widget>(),
                tr(msg!("Pictures")),
                self.picture_actions().upcast::<gtk::Widget>(),
            ),
            (
                self.collections_tab().upcast(),
                tr(msg!("Collections")),
                self.collection_actions().upcast(),
            ),
            (
                self.colors_tab().upcast(),
                tr(msg!("Colors")),
                self.color_actions().upcast(),
            ),
        ];
        for (page, _, actions) in &pages {
            page.add_css_class("st-wallpaper-tab");
            actions.add_css_class("st-wallpaper-actions");
        }
        let pages: Vec<(&str, &gtk::Widget, &gtk::Widget)> = pages
            .iter()
            .map(|(page, title, actions)| (*title, page, actions))
            .collect();
        crate::widgets::tabs::with_actions(&pages)
    }

    /// The output whose values are edited; `None` for every output.
    fn target(&self) -> Option<String> {
        if self.is_separate() {
            self.selected.borrow().clone()
        } else {
            None
        }
    }

    /// Whether the outputs are edited one by one: as the user switched, else whether an output
    /// has a wallpaper of its own.
    fn is_separate(&self) -> bool {
        self.separate.get().unwrap_or_else(|| {
            self.model
                .state()
                .is_some_and(|state| !own_outputs(&state).is_empty())
        })
    }

    /// Stores `value` for `key` of the edited output.
    fn set(&self, key: &'static str, value: Value) {
        self.error.set_visible(false);
        let target = self.target();
        self.model.set(key, target.as_deref(), value);
    }

    /// Stores `value` for `key` of the open collection.
    fn set_open(&self, key: &'static str, value: Value) {
        if self.syncing.get() {
            return;
        }
        let open = self.open.borrow().clone();
        if let Some(name) = open {
            self.error.set_visible(false);
            self.model.set(key, Some(&name), value);
        }
    }

    /// The wallpaper settings Sway Things stores for exactly `output` (`None`: every output).
    fn own_keys(&self, output: Option<&str>) -> Vec<&'static str> {
        shown::own_keys(&self.model, output)
    }

    /// What `output` (`None`: every output) shows once Sway Things stores no wallpaper for it.
    fn fallback(&self, output: Option<&str>) -> Fallback {
        shown::fallback(&self.model, output)
    }

    /// The picture and color `output` shows once Sway Things stores no wallpaper for it.
    fn fallback_look(&self, output: Option<&str>) -> (Option<PathBuf>, Color) {
        shown::fallback_look(&self.model, output)
    }

    /// Where the default of `output` comes from, for a line below its name.
    fn fallback_origin(&self, output: Option<&str>) -> String {
        match self.fallback(output) {
            Fallback::AllDisplays => tr(msg!("Default · the wallpaper of all displays")).to_owned(),
            Fallback::Config { file, line, .. } => trf(
                // TRANSLATORS: Where the wallpaper comes from: a line of the user's sway config,
                // {place} like ~/.config/sway/config:12.
                msg!("Default · from your config, {place}"),
                &[("place", &format!("{}:{line}", tilde(&file)))],
            ),
            Fallback::Sway => tr(msg!(
                "Default · sway draws no wallpaper, so the display stays black"
            ))
            .to_owned(),
        }
    }

    /// Before the fit or the color of the edited output changes while it shows the picture of
    /// the user's `bg` line: stores that line's picture, fit and color, so the line Sway Things
    /// generates draws the same picture with the change instead of replacing it with a color.
    /// _Use Default_ goes back to the user's line.
    fn take_over(&self) {
        let target = self.target();
        if !self.own_keys(target.as_deref()).is_empty() {
            return;
        }
        let Fallback::Config {
            image: Some(image),
            fill,
            color,
            ..
        } = self.fallback(target.as_deref())
        else {
            return;
        };
        // The picture first, so what shows meanwhile is the user's.
        self.model.set(IMAGE, target.as_deref(), Value::Text(image));
        if let Some(fill) = fill {
            self.model.set(FILL, target.as_deref(), Value::Choice(fill));
        }
        self.model
            .set(COLOR, target.as_deref(), Value::Color(color));
    }

    /// Removes what Sway Things stores for the wallpaper of the edited output, so its default
    /// shows again, and sends the default to the session: for an output that falls back to all
    /// of them, their wallpaper; else the `bg` line of the user's config (one line sets the
    /// picture, fit, color and collection together), or without one sway's default.
    fn use_default(&self) {
        self.error.set_visible(false);
        let target = self.target();
        let own = self.own_keys(target.as_deref());
        if own.is_empty() {
            return;
        }
        if self.fallback(target.as_deref()) == Fallback::AllDisplays {
            for key in own {
                self.model.reset(key, target.as_deref());
            }
            return;
        }
        let report = Registry::builtin()
            .get(IMAGE)
            .and_then(|image| self.model.report(image, target.as_deref()));
        match report {
            Some(report) => self.model.let_config_win(report),
            None => {
                for key in own {
                    self.model.reset(key, target.as_deref());
                }
            }
        }
    }

    /// The picture `output` shows now, if any: its own, or the current one of its collection.
    fn picture_of(&self, output: Option<&str>) -> Option<PathBuf> {
        shown::picture_of(&self.model, output)
    }

    /// What `output` shows (`None`: every output).
    fn look(&self, output: Option<&str>) -> Look {
        shown::look(&self.model, output)
    }

    /// The value of `key` in effect for `output`.
    fn value(&self, key: &str, output: Option<&str>) -> Option<Value> {
        shown::value(&self.model, key, output)
    }

    /// The color in effect for `output`.
    fn color_value(&self, output: Option<&str>) -> Color {
        shown::color_value(&self.model, output)
    }

    /// Brings every part to the model.
    fn refresh(self: &Rc<Self>) {
        self.syncing.set(true);
        part("wallpaper notice", || self.refresh_notice());
        let separate = self.is_separate();
        self.same.set_state(!separate);
        let outputs = part("wallpaper outputs", || self.outputs());
        if separate {
            let selected = self.selected.borrow().clone();
            if !selected
                .is_some_and(|picked| outputs.iter().any(|output| output.identifier() == picked))
            {
                self.selected
                    .replace(outputs.first().map(|output| output.identifier().to_owned()));
            }
        }
        let target = self.target();
        let target = target.as_deref();
        part("wallpaper preview", || {
            self.refresh_preview(&outputs, separate);
        });
        part("wallpaper current", || self.refresh_current(target));
        part("wallpaper folder", || self.refresh_folder());
        part("wallpaper default", || self.refresh_default(target));
        part("wallpaper selection", || self.select_picture(target));
        part("wallpaper collections", || self.refresh_collections(target));
        part("wallpaper colors", || self.refresh_colors(target));
        self.syncing.set(false);
    }

    /// The outputs to show: the connected ones that show a wallpaper (on, and not showing another
    /// display's picture), else the connected ones, else those with stored values.
    fn outputs(&self) -> Vec<Output> {
        shown::outputs(&self.model)
    }
}

/// A label that wraps, aligned to the start, with `class`.
fn label(class: &str) -> gtk::Label {
    let label = crate::widgets::text::wrapped("");
    label.add_css_class(class);
    label
}

/// A title with a dim line below it; the line is left out when empty.
fn text_block(title: &str, subtitle: &str) -> gtk::Box {
    let block = gtk::Box::new(gtk::Orientation::Vertical, 2);
    block.set_hexpand(true);
    block.set_valign(gtk::Align::Center);
    let heading = label("heading");
    heading.set_text(title);
    block.append(&heading);
    if !subtitle.is_empty() {
        let line = label(style::DIM);
        line.set_text(subtitle);
        block.append(&line);
    }
    block
}

/// A line of an open collection: a title, a dim line below it and its control, which goes below
/// both in a narrow window.
fn line(title: &str, subtitle: &str, control: &impl IsA<gtk::Widget>) -> gtk::Box {
    let line = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    line.set_layout_manager(Some(crate::widgets::RowLayout::default()));
    line.append(&text_block(title, subtitle));
    line.append(control);
    line
}

/// A part of an open collection around `content`, with a line below it.
fn row(content: &impl IsA<gtk::Widget>) -> gtk::Box {
    let row = gtk::Box::new(gtk::Orientation::Vertical, 0);
    row.add_css_class("st-wallpaper-row");
    row.append(content);
    row
}

/// One of `options`, named `name` for screen readers.
fn segments(name: &str, options: &[&str]) -> Segments {
    let segments = Segments::new(options);
    segments.set_valign(gtk::Align::Center);
    segments.update_property(&[gtk::accessible::Property::Label(name)]);
    segments
}

/// The index of a list for the option `picked` of [`Segments`].
fn index_of(picked: u32) -> usize {
    usize::try_from(picked).unwrap_or(usize::MAX)
}

/// A grid of tiles, named `name` for screen readers.
fn grid(name: &str, per_line: u32) -> gtk::FlowBox {
    let grid = gtk::FlowBox::new();
    grid.set_homogeneous(true);
    grid.set_max_children_per_line(per_line);
    grid.set_row_spacing(12);
    grid.set_column_spacing(12);
    grid.set_min_children_per_line(2);
    grid.set_valign(gtk::Align::Start);
    grid.add_css_class("st-wallpaper-grid");
    grid.update_property(&[gtk::accessible::Property::Label(name)]);
    grid
}

/// `picture` as a tile of a grid, in the shape of a screen. `name` is for screen readers.
fn shaped(picture: &gtk::Overlay, name: &str) -> gtk::FlowBoxChild {
    let child = tile::tile(picture, name);
    tile::keep_shape(&child, TILE);
    child
}

/// The position of `child` in its grid.
fn index(child: &gtk::FlowBoxChild) -> Option<usize> {
    usize::try_from(child.index()).ok()
}
