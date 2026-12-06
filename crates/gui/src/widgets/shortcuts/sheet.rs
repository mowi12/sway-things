// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The cheat sheet of the keyboard shortcuts: every binding in effect, in the groups of the
//! page, with its keys as the page names them and what it does. It is printed through GTK's
//! print dialog, or written as a PDF to the file the user picks in a Save dialog: both draw the
//! same pages ([`Sheet::print`], [`Sheet::export`]).
//!
//! The pages are portrait, in the page size of the print setup (the locale's by default), with
//! the groups flowing over two columns; a heading stays with its first line.

use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;

use gtk::glib;
use gtk::pango;
use gtk::prelude::*;
use sway_things_core::bindings::Listing;
use sway_things_core::sway_config::bindings::Keymap;

use super::{groups, labels, title_of};
use crate::i18n::{msg, tr};

/// The columns of a page.
const COLUMNS: usize = 2;
/// The space between the columns, in points.
const GUTTER: f64 = 24.0;
/// The share of a column the keys take.
const KEYS_SHARE: f64 = 0.4;
/// The space between the keys and what they do, in points.
const KEYS_GAP: f64 = 8.0;
/// The space below a line, in points.
const LINE_GAP: f64 = 3.0;
/// The space above a heading and below it, in points.
const HEADING_ABOVE: f64 = 10.0;
const HEADING_BELOW: f64 = 4.0;
/// The space below the title of the first page, in points.
const TITLE_BELOW: f64 = 12.0;

/// The cheat sheet: its groups, in the order of the page.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Sheet {
    /// The groups with a binding in effect.
    pub groups: Vec<Group>,
}

/// A group of the sheet: a category of the default mode, or a mode.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Group {
    /// Its title, as the page shows it.
    pub title: String,
    /// Its lines.
    pub lines: Vec<Line>,
}

/// A binding on the sheet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Line {
    /// The keys, as the page names them, joined by " + ".
    pub keys: String,
    /// What it does: in words for a common command, else the command.
    pub action: String,
}

impl Sheet {
    /// The sheet of the bindings of `listing` that are in effect, in the groups of the page; a
    /// binding that is replaced, removed or not read by sway isn't on it, and neither is a
    /// group left empty. `keymap` names the keys of `--to-code` bindings.
    pub fn of(listing: &Listing, keymap: Option<&dyn Keymap>) -> Self {
        let in_effect: Vec<_> = listing
            .rows()
            .iter()
            .enumerate()
            .filter(|(_, row)| row.in_effect)
            .collect();
        let groups = groups(listing, &in_effect)
            .into_iter()
            .map(|(title, _, rows)| Group {
                title,
                lines: rows
                    .iter()
                    .map(|(_, row)| Line {
                        keys: labels(row, listing, keymap).join(" + "),
                        action: title_of(row).0,
                    })
                    .collect(),
            })
            .collect();
        Self { groups }
    }

    /// Whether nothing is on it.
    pub fn is_empty(&self) -> bool {
        self.groups.is_empty()
    }

    /// The blocks of the sheet in order: each heading, then its lines.
    fn blocks(&self) -> Vec<Block<'_>> {
        self.groups
            .iter()
            .flat_map(|group| {
                std::iter::once(Block::Heading(&group.title))
                    .chain(group.lines.iter().map(Block::Line))
            })
            .collect()
    }

    /// Opens GTK's print dialog for the sheet, over `window`.
    pub fn print(self, window: &gtk::Window) {
        let operation = self.operation();
        operation.set_allow_async(true);
        if let Err(error) = operation.run(gtk::PrintOperationAction::PrintDialog, Some(window)) {
            report(window, error.message());
        }
    }

    /// Asks where to save the sheet as a PDF, then writes it there.
    pub fn export(self, window: &gtk::Window) {
        let name = format!("{}.pdf", tr(msg!("Keyboard Shortcuts")));
        let folder = glib::user_special_dir(glib::UserDirectory::Documents)
            .filter(|dir| dir.is_dir())
            .unwrap_or_else(glib::home_dir);
        let filter = gtk::FileFilter::new();
        filter.set_name(Some(tr(msg!("PDF documents"))));
        filter.add_mime_type("application/pdf");
        let filters = gtk::gio::ListStore::new::<gtk::FileFilter>();
        filters.append(&filter);
        let chooser = gtk::FileDialog::builder()
            .title(tr(msg!("Export the Shortcuts")))
            .modal(true)
            .initial_name(name)
            .initial_folder(&gtk::gio::File::for_path(folder))
            .filters(&filters)
            .accept_label(tr(msg!("Export")))
            .build();
        let parent = window.clone();
        chooser.save(Some(window), gtk::gio::Cancellable::NONE, move |result| {
            if let Some(path) = result.ok().and_then(|file| file.path()) {
                self.export_to(&parent, &path);
            }
        });
    }

    /// Writes the sheet as a PDF to `path`, the file the user picked (the Save dialog asked
    /// before it replaces one): into a new file next to it, which is then renamed into its
    /// place, so a failure never leaves half a file there.
    pub fn export_to(self, window: &gtk::Window, path: &Path) {
        let result = staged(path).and_then(|staged| {
            let operation = self.operation();
            operation.set_export_filename(&staged);
            let written = operation
                .run(gtk::PrintOperationAction::Export, Some(window))
                .map_err(|error| error.message().to_owned())
                .and_then(|_| std::fs::rename(&staged, path).map_err(|error| error.to_string()));
            if written.is_err() {
                #[allow(
                    clippy::let_underscore_must_use,
                    reason = "best effort: the staged file is ours, and the error said is the \
                              one of writing"
                )]
                let _ = std::fs::remove_file(&staged);
            }
            written
        });
        if let Err(error) = result {
            report(window, &error);
        }
    }

    /// The print operation that draws the sheet: laid out when it begins, in points.
    fn operation(self) -> gtk::PrintOperation {
        let operation = gtk::PrintOperation::new();
        operation.set_job_name(tr(msg!("Keyboard Shortcuts")));
        operation.set_unit(gtk::Unit::Points);
        operation.set_embed_page_setup(true);
        let sheet = Rc::new(self);
        let pages: Rc<RefCell<Vec<Page>>> = Rc::default();
        operation.connect_begin_print(glib::clone!(
            #[strong]
            sheet,
            #[strong]
            pages,
            move |operation, context| {
                let laid_out = sheet.lay_out(context);
                operation.set_n_pages(i32::try_from(laid_out.len().max(1)).unwrap_or(1));
                pages.replace(laid_out);
            }
        ));
        operation.connect_draw_page(move |_, context, number| {
            let pages = pages.borrow();
            let page = usize::try_from(number)
                .ok()
                .and_then(|number| pages.get(number));
            sheet.draw(context, number == 0, page);
        });
        operation
    }

    /// The pages of the sheet on the paper of `context`.
    fn lay_out(&self, context: &gtk::PrintContext) -> Vec<Page> {
        let fonts = Fonts::new();
        let column = column_width(context.width());
        let heights: Vec<Height> = self
            .blocks()
            .iter()
            .map(|block| Height {
                points: block.height(context, &fonts, column),
                heading: matches!(block, Block::Heading(_)),
            })
            .collect();
        let title = text_layout(context, tr(msg!("Keyboard Shortcuts")), &fonts.title, None);
        let first = context.height() - layout_height(&title) - TITLE_BELOW;
        balanced(&heights, first, context.height(), COLUMNS)
    }

    /// Draws `page` on `context`, the first page with the title above.
    fn draw(&self, context: &gtk::PrintContext, first: bool, page: Option<&Page>) {
        let cairo = context.cairo_context();
        let fonts = Fonts::new();
        let column = column_width(context.width());
        let blocks = self.blocks();
        let mut top = 0.0;
        if first {
            let title = text_layout(context, tr(msg!("Keyboard Shortcuts")), &fonts.title, None);
            cairo.move_to(0.0, 0.0);
            pangocairo::functions::show_layout(&cairo, &title);
            top = layout_height(&title) + TITLE_BELOW;
        }
        let Some(page) = page else {
            return;
        };
        for (index, indexes) in page.iter().enumerate() {
            #[allow(
                clippy::cast_precision_loss,
                reason = "a page has two columns: the index is exact as a float"
            )]
            let x = index as f64 * (column + GUTTER);
            let mut y = top;
            for (position, &at) in indexes.iter().enumerate() {
                let Some(block) = blocks.get(at) else {
                    continue;
                };
                y += block.draw(context, &cairo, &fonts, column, x, y, position == 0);
            }
        }
    }
}

/// A page as laid out: its columns, each with the indexes of its blocks.
type Page = Vec<Vec<usize>>;

/// A heading or a line of the sheet.
#[derive(Debug, Clone, Copy)]
enum Block<'a> {
    Heading(&'a str),
    Line(&'a Line),
}

impl Block<'_> {
    /// The height of the block in a column `column` points wide, with the space around it.
    fn height(&self, context: &gtk::PrintContext, fonts: &Fonts, column: f64) -> f64 {
        match self {
            Self::Heading(title) => {
                let layout = text_layout(context, title, &fonts.heading, Some(column));
                HEADING_ABOVE + layout_height(&layout) + HEADING_BELOW
            }
            Self::Line(line) => {
                let (keys, action) = line_layouts(context, line, fonts, column);
                layout_height(&keys).max(layout_height(&action)) + LINE_GAP
            }
        }
    }

    /// Draws the block at `x`, `y` and gives its height. A heading at the top of a column has no
    /// space above.
    #[allow(
        clippy::too_many_arguments,
        reason = "where to draw: the context, the fonts and the place on the page"
    )]
    fn draw(
        &self,
        context: &gtk::PrintContext,
        cairo: &gtk::cairo::Context,
        fonts: &Fonts,
        column: f64,
        x: f64,
        y: f64,
        top: bool,
    ) -> f64 {
        match self {
            Self::Heading(title) => {
                let layout = text_layout(context, title, &fonts.heading, Some(column));
                let above = if top { 0.0 } else { HEADING_ABOVE };
                cairo.move_to(x, y + above);
                pangocairo::functions::show_layout(cairo, &layout);
                above + layout_height(&layout) + HEADING_BELOW
            }
            Self::Line(line) => {
                let (keys, action) = line_layouts(context, line, fonts, column);
                cairo.move_to(x, y);
                pangocairo::functions::show_layout(cairo, &keys);
                cairo.move_to(x + column * KEYS_SHARE + KEYS_GAP, y);
                pangocairo::functions::show_layout(cairo, &action);
                layout_height(&keys).max(layout_height(&action)) + LINE_GAP
            }
        }
    }
}

/// The fonts of the sheet.
struct Fonts {
    title: pango::FontDescription,
    heading: pango::FontDescription,
    keys: pango::FontDescription,
    action: pango::FontDescription,
}

impl Fonts {
    fn new() -> Self {
        Self {
            title: pango::FontDescription::from_string("Sans Bold 16"),
            heading: pango::FontDescription::from_string("Sans Bold 11"),
            keys: pango::FontDescription::from_string("Sans Bold 9"),
            action: pango::FontDescription::from_string("Sans 9"),
        }
    }
}

/// The width of a column on a page `width` points wide.
fn column_width(width: f64) -> f64 {
    #[allow(
        clippy::cast_precision_loss,
        reason = "a page has two columns: the count is exact as a float"
    )]
    let columns = COLUMNS as f64;
    (width - GUTTER * (columns - 1.0)) / columns
}

/// The layouts of the keys and the action of `line`, side by side in a column `column` points
/// wide.
fn line_layouts(
    context: &gtk::PrintContext,
    line: &Line,
    fonts: &Fonts,
    column: f64,
) -> (pango::Layout, pango::Layout) {
    let keys_width = column * KEYS_SHARE;
    let keys = text_layout(context, &line.keys, &fonts.keys, Some(keys_width));
    let action = text_layout(
        context,
        &line.action,
        &fonts.action,
        Some(column - keys_width - KEYS_GAP),
    );
    (keys, action)
}

/// A layout of `text` as plain text (no markup: commands and mode names are the user's) in
/// `font`, wrapped at `width` points.
fn text_layout(
    context: &gtk::PrintContext,
    text: &str,
    font: &pango::FontDescription,
    width: Option<f64>,
) -> pango::Layout {
    let layout = context.create_pango_layout();
    layout.set_font_description(Some(font));
    if let Some(width) = width {
        #[allow(
            clippy::cast_possible_truncation,
            reason = "a column is a few hundred points wide: it fits"
        )]
        layout.set_width((width * f64::from(pango::SCALE)) as i32);
        layout.set_wrap(pango::WrapMode::WordChar);
    }
    layout.set_text(text);
    layout
}

/// The height of `layout`, in points.
fn layout_height(layout: &pango::Layout) -> f64 {
    f64::from(layout.size().1) / f64::from(pango::SCALE)
}

/// Says what went wrong when the sheet couldn't be printed or written: `error`.
fn report(window: &gtk::Window, error: &str) {
    let dialog = gtk::AlertDialog::builder()
        .message(tr(msg!("The shortcuts couldn't be printed")))
        .detail(error)
        .modal(true)
        .build();
    dialog.show(Some(window));
}

/// A new, empty file next to `path` to write it in first: hidden, named after it, created only
/// where nothing is, so no file of the user's is ever written to.
fn staged(path: &Path) -> Result<std::path::PathBuf, String> {
    let name = path
        .file_name()
        .ok_or_else(|| tr(msg!("That isn't a file name.")).to_owned())?
        .to_string_lossy();
    let process = std::process::id();
    let mut last = String::new();
    for attempt in 0..100 {
        let staged = path.with_file_name(format!(".{name}.{process}.{attempt}.part"));
        match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&staged)
        {
            Ok(_) => return Ok(staged),
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {
                last = error.to_string();
            }
            Err(error) => return Err(error.to_string()),
        }
    }
    Err(last)
}

/// The height of a block of the sheet, and whether it is a heading.
#[derive(Debug, Clone, Copy)]
struct Height {
    points: f64,
    heading: bool,
}

/// The blocks of `heights` on pages of `columns` columns, `height` points high (`first` on the
/// first page, below the title): each page's columns with the indexes of their blocks. A
/// column is full when the next block doesn't fit; a heading that would end a column starts the
/// next one, with its first line. A block taller than a column gets one of its own.
fn paginate(heights: &[Height], first: f64, height: f64, columns: usize) -> Vec<Page> {
    let mut pages: Vec<Page> = Vec::new();
    let mut page: Page = Vec::new();
    let mut column: Vec<usize> = Vec::new();
    let mut used = 0.0;
    let mut room = first;
    for (index, block) in heights.iter().enumerate() {
        let mut needed = block.points;
        if block.heading {
            needed += heights
                .get(index + 1)
                .filter(|next| !next.heading)
                .map_or(0.0, |next| next.points);
        }
        if used + needed > room && !column.is_empty() {
            page.push(std::mem::take(&mut column));
            used = 0.0;
            if page.len() == columns {
                pages.push(std::mem::take(&mut page));
                room = height;
            }
        }
        column.push(index);
        used += block.points;
    }
    if !column.is_empty() {
        page.push(column);
    }
    if !page.is_empty() {
        pages.push(page);
    }
    pages
}

/// [`paginate`], but a sheet that fits on the first page has its columns about as long as each
/// other: the shortest columns it still fits in, to a point.
fn balanced(heights: &[Height], first: f64, height: f64, columns: usize) -> Vec<Page> {
    let pages = paginate(heights, first, height, columns);
    if pages.len() != 1 {
        return pages;
    }
    let (mut low, mut high) = (0.0, first);
    while high - low > 1.0 {
        let middle = f64::midpoint(low, high);
        if paginate(heights, middle, height, columns).len() == 1 {
            high = middle;
        } else {
            low = middle;
        }
    }
    paginate(heights, high, height, columns)
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use sway_things_core::bindings::Listing;
    use sway_things_core::generate::Locations;
    use sway_things_core::include::IncludeStatus;
    use sway_things_core::paths::Paths;
    use sway_things_core::registry::Registry;
    use sway_things_core::state::State;
    use sway_things_core::sway_config::MemoryFiles;

    use super::{Group, Height, Line, Sheet, balanced, paginate};

    fn listing(config: &str) -> Listing {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::new(
            &dir.path().join("config"),
            &dir.path().join("state"),
            "host",
        )
        .unwrap();
        let state = State::load(Registry::builtin(), paths);
        let locations = Locations::new(
            Path::new("/home/me/.config/sway/sway-things"),
            Path::new("/home/me/.local/state/sway-things"),
        );
        let files = MemoryFiles::new()
            .var("HOME", "/home/me")
            .file("/home/me/.config/sway/config", config);
        let status = IncludeStatus::detect(
            Some(Path::new("/home/me/.config/sway/config")),
            &files,
            &locations,
        );
        Listing::new(
            &status,
            &state,
            &locations.path(sway_things_core::registry::ConfigFile::Bindings),
            None,
        )
    }

    fn line(keys: &str, action: &str) -> Line {
        Line {
            keys: keys.to_owned(),
            action: action.to_owned(),
        }
    }

    #[test]
    fn the_sheet_has_the_bindings_in_effect_in_the_groups_of_the_page() {
        let bound = listing(
            "set $mod Mod4\n\
             bindsym $mod+Shift+q kill\n\
             bindsym $mod+Return exec foot\n\
             bindsym $mod+Shift+q reload\n\
             bindsym --to-code $mod+3 workspace number 3\n\
             mode \"resize\" {\n\
                 bindsym Escape mode default\n\
             }\n",
        );
        let sheet = Sheet::of(&bound, None);
        let titles: Vec<&str> = sheet
            .groups
            .iter()
            .map(|group| group.title.as_str())
            .collect();
        assert_eq!(
            titles,
            [
                "Workspaces",
                "Apps",
                "System and Other",
                "Mode \u{201c}resize\u{201d}"
            ]
        );
        // The first `$mod+Shift+q` is replaced by the second one: only that is on the sheet, and
        // its group of windows is left out.
        assert_eq!(
            sheet.groups[2],
            Group {
                title: "System and Other".to_owned(),
                lines: vec![line("Super + Shift + Q", "Reload the sway config")],
            }
        );
        assert_eq!(
            sheet.groups[0].lines,
            [line("Super + 3", "Go to workspace 3")]
        );
        assert_eq!(sheet.groups[1].lines, [line("Super + Enter", "Run foot")]);
        assert_eq!(sheet.groups[3].lines, [line("Esc", "Leave the mode")]);
        assert_eq!(Sheet::of(&listing(""), None), Sheet::default());
    }

    fn heights(blocks: &[(f64, bool)]) -> Vec<Height> {
        blocks
            .iter()
            .map(|&(points, heading)| Height { points, heading })
            .collect()
    }

    #[test]
    fn the_groups_flow_over_the_columns_and_a_heading_stays_with_its_first_line() {
        // A heading and four lines of 10 points, in columns 30 points high.
        let blocks = heights(&[
            (10.0, true),
            (10.0, false),
            (10.0, false),
            (10.0, false),
            (10.0, true),
            (10.0, false),
        ]);
        assert_eq!(
            paginate(&blocks, 30.0, 30.0, 2),
            [vec![vec![0, 1, 2], vec![3, 4, 5]]]
        );
        // The heading would end the column: it starts the next one, with its line.
        assert_eq!(
            paginate(&blocks, 40.0, 40.0, 2),
            [vec![vec![0, 1, 2, 3], vec![4, 5]]]
        );
        // Less room below the title on the first page; the third column starts a page.
        assert_eq!(
            paginate(&blocks, 20.0, 30.0, 2),
            [vec![vec![0, 1], vec![2, 3]], vec![vec![4, 5]]]
        );
        // A block taller than a column still goes in, alone.
        assert_eq!(
            paginate(&heights(&[(50.0, false), (10.0, false)]), 30.0, 30.0, 2),
            [vec![vec![0], vec![1]]]
        );
        assert_eq!(paginate(&[], 30.0, 30.0, 2), Vec::<super::Page>::new());
    }

    #[test]
    fn a_sheet_of_one_page_has_columns_of_about_the_same_length() {
        let blocks = heights(&[
            (10.0, true),
            (10.0, false),
            (10.0, false),
            (10.0, false),
            (10.0, true),
            (10.0, false),
        ]);
        assert_eq!(
            balanced(&blocks, 100.0, 100.0, 2),
            [vec![vec![0, 1, 2], vec![3, 4, 5]]]
        );
        // More than a page: as it flows.
        assert_eq!(
            balanced(&blocks, 20.0, 30.0, 2),
            paginate(&blocks, 20.0, 30.0, 2)
        );
    }
}
