// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Adding a VPN on the Network page: the choice of its type, and the file to import.

use std::path::{Path, PathBuf};

use gtk::gio;
use gtk::prelude::*;

use crate::i18n::{msg, tr, trf};
use crate::style;
use crate::widgets::dialog::Dialog;

/// The kinds of VPN the page can add.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// A WireGuard connection, typed in.
    WireGuard,
    /// An OpenConnect VPN, typed in.
    OpenConnect,
    /// An OpenVPN connection, typed in.
    OpenVpn,
    /// A VPN from a file: WireGuard's, or one a plugin imports.
    Import,
}

impl Kind {
    /// Its title and the line below it in the list.
    fn text(self) -> (&'static str, &'static str) {
        match self {
            Self::WireGuard => (
                tr(msg!("WireGuard")),
                tr(msg!("Fill in the keys and addresses")),
            ),
            Self::OpenConnect => (
                tr(msg!("OpenConnect")),
                tr(msg!("Cisco AnyConnect, GlobalProtect, Fortinet and others")),
            ),
            Self::OpenVpn => (
                tr(msg!("OpenVPN")),
                tr(msg!("Fill in the server and the certificates")),
            ),
            Self::Import => (
                tr(msg!("Import from File…")),
                tr(msg!("A file from whoever runs the server")),
            ),
        }
    }
}

/// Asks which of the `kinds` of VPN to add; `done` gets it, or `None`.
pub fn choose_kind(
    parent: Option<&gtk::Window>,
    kinds: Vec<Kind>,
    done: impl FnOnce(Option<Kind>) + 'static,
) -> Dialog<Kind> {
    let (dialog, content) = Dialog::new(parent, tr(msg!("Add VPN")), done);
    let list = gtk::ListBox::new();
    list.add_css_class("boxed-list");
    list.set_selection_mode(gtk::SelectionMode::None);
    for kind in &kinds {
        let (title, subtitle) = kind.text();
        let title = gtk::Label::new(Some(title));
        title.set_xalign(0.0);
        let subtitle = gtk::Label::new(Some(subtitle));
        subtitle.set_xalign(0.0);
        subtitle.add_css_class(style::DIM);
        let text = gtk::Box::new(gtk::Orientation::Vertical, 2);
        text.set_hexpand(true);
        text.append(&title);
        text.append(&subtitle);
        let arrow = gtk::Image::from_icon_name("go-next-symbolic");
        arrow.set_accessible_role(gtk::AccessibleRole::Presentation);
        let line = gtk::Box::new(gtk::Orientation::Horizontal, 12);
        line.set_margin_top(10);
        line.set_margin_bottom(10);
        line.set_margin_start(12);
        line.set_margin_end(12);
        line.append(&text);
        line.append(&arrow);
        let row = gtk::ListBoxRow::new();
        row.set_child(Some(&line));
        row.update_property(&[gtk::accessible::Property::Label(&title.text())]);
        list.append(&row);
    }
    let answer = dialog.clone();
    list.connect_row_activated(move |_, row| {
        let kind = usize::try_from(row.index())
            .ok()
            .and_then(|index| kinds.get(index))
            .copied();
        answer.finish(kind);
    });
    content.append(&list);
    dialog.buttons(&content, tr(msg!("Close")), None);
    dialog.window().present();
    if let Some(first) = list.row_at_index(0) {
        first.grab_focus();
    }
    dialog
}

/// Asks for a VPN file; `done` gets its path.
pub fn choose_file(parent: Option<&gtk::Window>, done: impl FnOnce(PathBuf) + 'static) {
    let filter = gtk::FileFilter::new();
    filter.set_name(Some(tr(msg!("VPN files"))));
    for suffix in ["conf", "ovpn", "pcf"] {
        filter.add_suffix(suffix);
    }
    let all = gtk::FileFilter::new();
    all.set_name(Some(tr(msg!("All files"))));
    all.add_pattern("*");
    let filters = gio::ListStore::new::<gtk::FileFilter>();
    filters.append(&filter);
    filters.append(&all);
    let chooser = gtk::FileDialog::builder()
        .title(tr(msg!("Import VPN File")))
        .modal(true)
        .filters(&filters)
        .accept_label(tr(msg!("Import")))
        .build();
    chooser.open(parent, gio::Cancellable::NONE, move |result| {
        if let Some(path) = result.ok().and_then(|file| file.path()) {
            done(path);
        }
    });
}

/// What the file at `path` holds, read off the main loop: its name and text, or the message why
/// it can't be read.
pub async fn read_file(path: PathBuf) -> Result<(String, String), String> {
    let file_name = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    let text = gio::spawn_blocking(move || read_text(&path))
        .await
        .unwrap_or_else(|_| Err(tr(msg!("The file couldn't be read")).to_owned()))?;
    Ok((file_name, text))
}

/// The largest VPN file read: real ones are a few kilobytes.
const MAX_FILE: u64 = 1024 * 1024;

/// The text of the file at `path`, if it is a regular file of at most [`MAX_FILE`] bytes.
///
/// # Blocking
///
/// Reads the file.
fn read_text(path: &Path) -> Result<String, String> {
    use std::io::Read;
    let error = |error: std::io::Error| {
        trf(
            msg!("The file couldn't be read: {error}"),
            &[("error", &error)],
        )
    };
    // Before opening: opening a FIFO waits for a writer.
    let metadata = std::fs::metadata(path).map_err(error)?;
    if !metadata.is_file() || metadata.len() > MAX_FILE {
        return Err(tr(msg!("This isn't a VPN file")).to_owned());
    }
    let file = std::fs::File::open(path).map_err(error)?;
    let mut bytes = Vec::new();
    file.take(MAX_FILE).read_to_end(&mut bytes).map_err(error)?;
    String::from_utf8(bytes).map_err(|_| tr(msg!("This isn't a VPN file")).to_owned())
}
