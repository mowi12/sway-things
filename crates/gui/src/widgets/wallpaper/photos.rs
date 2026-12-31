// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The Sway Things wallpaper photos on the Collections tab. Until the collection "Sway Things"
//! exists, the rows end with one that offers it; opened, the download panel takes
//! the place of an open collection: how many photos there are and how large, where they are
//! saved, _Download_ and the progress, and _Remove Downloaded Photos…_ for photos on disk. Once
//! they are downloaded, the collection opens like any other, and offers _Download
//! New Photos_ beside _Delete Collection…_ when a later release brings more. Nothing is
//! downloaded without a click.

use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::rc::Rc;

use gtk::prelude::*;
use gtk::{gio, glib};
use sway_things_core::home::tilde;
use sway_things_core::registry::Value;
use sway_things_core::wallpaper::photos::{self, COLLECTION_NAME, Failure, Index, Photo};
use sway_things_core::wallpaper::{Collection, PICTURES};

use super::open::back_button;
use super::{Ui, label, row};
use crate::i18n::{msg, msg_plural, ntrf, tr, trf};
use crate::style;
use crate::widgets::dialog::{is_confirmed, window_of};
use sway_things_ui::Meter;
use sway_things_ui::ask::Weight;

/// The parts of the page for the photos.
pub(super) struct Photos {
    /// The download panel, in place of the open collection while the photos are opened and
    /// their collection doesn't exist, or while they download.
    pub(super) panel: gtk::Box,
    pub(super) back: gtk::Button,
    /// Opens the panel, in the row that offers the photos.
    open: gtk::Button,
    detail: gtk::Label,
    activity: gtk::Box,
    progress: Meter,
    status: gtk::Label,
    download: gtk::Button,
    remove: gtk::Button,
    /// _Download New Photos_ in the editor of the collection.
    pub(super) update: gtk::Button,
    /// The built-in index and the folder of the photos; `None` without either.
    source: Option<(Index, PathBuf)>,
    /// What is on disk, once it was looked at.
    on_disk: Cell<Option<OnDisk>>,
    /// Whether photos are downloaded now.
    busy: Cell<bool>,
    /// The photos that failed the last time, and why.
    failures: RefCell<Vec<(String, Failure)>>,
}

/// What is on disk of the photos.
#[derive(Debug, Clone, Copy)]
struct OnDisk {
    /// How many photos of the index are missing, and their size in bytes.
    missing: usize,
    bytes: u64,
    /// How many photos are there.
    downloaded: usize,
    /// Whether curl is installed.
    curl: bool,
}

impl Photos {
    pub(super) fn new() -> Self {
        let panel = gtk::Box::new(gtk::Orientation::Vertical, 0);
        let detail = label(style::DIM);
        let activity = gtk::Box::new(gtk::Orientation::Vertical, 8);
        let progress = Meter::new();
        let status = label(style::DIM);
        let download = gtk::Button::with_label(tr(msg!("Download")));
        download.add_css_class("suggested-action");
        download.set_valign(gtk::Align::Center);
        let remove = gtk::Button::with_label(tr(msg!("Remove Downloaded Photos…")));
        remove.set_valign(gtk::Align::Center);
        let update = gtk::Button::new();
        update.set_valign(gtk::Align::Center);
        update.set_visible(false);
        let open = gtk::Button::with_label(tr(msg!("Download…")));
        open.set_valign(gtk::Align::Center);
        open.update_property(&[gtk::accessible::Property::Label(&trf(
            msg!("Download {name}"),
            &[("name", &COLLECTION_NAME)],
        ))]);
        let source = Index::builtin().ok().zip(photos::folder());
        Self {
            panel,
            back: back_button(tr(msg!("All Collections"))),
            open,
            detail,
            activity,
            progress,
            status,
            download,
            remove,
            update,
            source,
            on_disk: Cell::new(None),
            busy: Cell::new(false),
            failures: RefCell::new(Vec::new()),
        }
    }

    /// The row that offers the photos, while their collection doesn't exist: the name, the count
    /// and size, and `open`, which opens the panel.
    pub(super) fn offer(&self) -> Option<gtk::Box> {
        let (index, _) = self.source.as_ref()?;
        let count = index.photos.len();
        let details = ntrf(
            msg_plural!(
                "{count} photo · {megabytes} MB",
                "{count} photos · {megabytes} MB"
            ),
            count,
            &[
                ("count", &count),
                ("megabytes", &photos::megabytes(index.bytes())),
            ],
        );
        let title = super::one_line("st-heading");
        title.set_text(COLLECTION_NAME);
        let about = super::one_line(style::DIM);
        about.set_text(&details);
        let texts = gtk::Box::new(gtk::Orientation::Vertical, 2);
        texts.set_hexpand(true);
        texts.append(&title);
        texts.append(&about);
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        row.append(&texts);
        row.append(&self.open);
        Some(row)
    }

    /// The photo of the index that `path` is, once downloaded.
    pub(super) fn photo_at(&self, path: &Path) -> Option<&Photo> {
        let (index, folder) = self.source.as_ref()?;
        index.photo_at(folder, path)
    }

    /// "Photo by Jane Doe", for a downloaded photo at `path`.
    pub(super) fn author(&self, path: &Path) -> Option<String> {
        let photo = self.photo_at(path)?;
        Some(trf(
            // TRANSLATORS: Who took a wallpaper photo.
            msg!("Photo by {photographer}"),
            &[("photographer", &photo.photographer)],
        ))
    }

    /// "Lake · photo by Jane Doe", for a downloaded photo at `path`.
    pub(super) fn credit(&self, path: &Path) -> Option<String> {
        let photo = self.photo_at(path)?;
        Some(trf(
            // TRANSLATORS: The credit of a wallpaper photo: its title and who took it.
            msg!("{title} · photo by {photographer}"),
            &[
                ("title", &photo.title),
                ("photographer", &photo.photographer),
            ],
        ))
    }

    /// The folder the photos are downloaded to.
    pub(super) fn folder(&self) -> Option<&Path> {
        self.source.as_ref().map(|(_, folder)| folder.as_path())
    }

    /// Whether `entry` of the collection `name` is the folder of the photos in their
    /// collection, which stays there.
    pub(super) fn is_fixed(&self, name: &str, entry: &str) -> bool {
        self.folder()
            .is_some_and(|folder| photos::is_fixed(name, entry, folder, Some(&glib::home_dir())))
    }

    /// Forgets the failures of the last download.
    pub(super) fn clear_failures(&self) {
        self.failures.borrow_mut().clear();
    }
}

impl Ui {
    /// Builds the download panel; its buttons need the page.
    pub(super) fn photos_panel(self: &Rc<Self>) {
        let photos = &self.photos;
        let head = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        let text = gtk::Box::new(gtk::Orientation::Vertical, 2);
        text.set_hexpand(true);
        text.set_valign(gtk::Align::Center);
        let title = label("st-wallpaper-title");
        title.add_css_class("heading");
        title.set_text(COLLECTION_NAME);
        text.append(&title);
        text.append(&photos.detail);
        head.append(&photos.back);
        head.append(&text);
        head.append(&photos.remove);
        head.append(&self.guards.around(&[photos.download.upcast_ref()]));
        photos.panel.append(&row(&head));

        if let Some((_, folder)) = &photos.source {
            let place = gtk::Box::new(gtk::Orientation::Vertical, 2);
            let heading = label("heading");
            heading.set_text(tr(msg!("Saved in")));
            let path = label(style::DIM);
            path.set_text(&tilde(folder));
            path.set_selectable(true);
            place.append(&heading);
            place.append(&path);
            photos.panel.append(&row(&place));
        }

        photos.activity.append(&photos.progress);
        photos.activity.append(&photos.status);
        let activity = row(&photos.activity);
        photos.panel.append(&activity);
        // The row shows while there is something in it.
        photos
            .activity
            .bind_property("visible", &activity, "visible")
            .sync_create()
            .build();

        let weak = Rc::downgrade(self);
        photos.open.connect_clicked(move |_| {
            if let Some(ui) = weak.upgrade() {
                ui.open_collection(COLLECTION_NAME);
            }
        });
        let weak = Rc::downgrade(self);
        photos.download.connect_clicked(move |_| {
            if let Some(ui) = weak.upgrade() {
                ui.start_download();
            }
        });
        let weak = Rc::downgrade(self);
        photos.update.connect_clicked(move |_| {
            if let Some(ui) = weak.upgrade() {
                ui.start_download();
            }
        });
        let weak = Rc::downgrade(self);
        photos.remove.connect_clicked(move |_| {
            if let Some(ui) = weak.upgrade() {
                ui.ask_remove();
            }
        });
        self.check_photos();
    }

    /// Whether the download panel shows in place of the editor: the photos are open and their
    /// collection doesn't exist, or they download, or the last download failed for some.
    pub(super) fn shows_photos_panel(&self, has_collection: bool) -> bool {
        let photos = &self.photos;
        self.open.borrow().as_deref() == Some(COLLECTION_NAME)
            && (!has_collection || photos.busy.get() || !photos.failures.borrow().is_empty())
    }

    /// Brings the panel, and _Download New Photos_ in the editor, to what is on disk.
    pub(super) fn show_photos(&self, has_collection: bool) {
        let photos = &self.photos;
        let open = self.open.borrow().as_deref() == Some(COLLECTION_NAME);
        let Some(on_disk) = photos.on_disk.get() else {
            photos.update.set_visible(false);
            photos.download.set_visible(false);
            photos.remove.set_visible(false);
            return;
        };
        let busy = photos.busy.get();
        let megabytes = photos::megabytes(on_disk.bytes);
        let detail = if on_disk.missing == 0 {
            ntrf(
                msg_plural!(
                    "{count} photo, downloaded",
                    "All {count} photos are downloaded"
                ),
                on_disk.downloaded,
                &[("count", &on_disk.downloaded)],
            )
        } else if on_disk.downloaded == 0 {
            ntrf(
                msg_plural!(
                    "{count} photo · {megabytes} MB from github.com · by the people behind Sway \
                     Things and friends",
                    "{count} photos · {megabytes} MB from github.com · by the people behind Sway \
                     Things and friends"
                ),
                on_disk.missing,
                &[("count", &on_disk.missing), ("megabytes", &megabytes)],
            )
        } else {
            ntrf(
                msg_plural!(
                    "{count} new photo · {megabytes} MB from github.com",
                    "{count} new photos · {megabytes} MB from github.com"
                ),
                on_disk.missing,
                &[("count", &on_disk.missing), ("megabytes", &megabytes)],
            )
        };
        photos.detail.set_text(&detail);
        // Without missing photos, the button only adds the collection again.
        photos.download.set_label(if on_disk.missing == 0 {
            tr(msg!("Add Collection"))
        } else {
            tr(msg!("Download"))
        });
        photos
            .download
            .set_visible(!has_collection || on_disk.missing > 0);
        photos
            .download
            .set_sensitive(!busy && (on_disk.curl || on_disk.missing == 0));
        let no_curl = (!on_disk.curl && on_disk.missing > 0).then(|| tr(msg!("Requires curl")));
        photos.download.set_tooltip_text(no_curl);
        photos.remove.set_visible(on_disk.downloaded > 0);
        photos.remove.set_sensitive(!busy);

        photos.update.set_label(&ntrf(
            msg_plural!("Download {count} New Photo", "Download {count} New Photos"),
            on_disk.missing,
            &[("count", &on_disk.missing)],
        ));
        photos
            .update
            .set_visible(open && has_collection && on_disk.missing > 0);
        photos.update.set_sensitive(on_disk.curl && !busy);
        photos.update.set_tooltip_text(no_curl);

        let failures = photos.failures.borrow();
        let failed = !failures.is_empty();
        if failed {
            let lines: Vec<String> = failures
                .iter()
                .map(|(title, failure)| {
                    if title.is_empty() {
                        failure.text().translated()
                    } else {
                        // TRANSLATORS: A photo that couldn't be downloaded and why.
                        trf(
                            msg!("{title}: {reason}"),
                            &[("title", title), ("reason", &failure.text().translated())],
                        )
                    }
                })
                .collect();
            let retry = tr(msg!(
                "The other photos are kept. “Download” tries the missing ones again."
            ));
            photos
                .status
                .set_text(&format!("{}\n{retry}", lines.join("\n")));
        }
        photos.status.set_visible(busy || failed);
        photos.progress.set_visible(busy);
        photos.activity.set_visible(busy || failed);
    }

    /// Looks off the main context at which photos are on disk, then shows it.
    pub(super) fn check_photos(self: &Rc<Self>) {
        let Some((index, folder)) = self.photos.source.clone() else {
            return;
        };
        let weak = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            let on_disk = gio::spawn_blocking(move || {
                let missing = photos::missing(&index, &folder);
                OnDisk {
                    missing: missing.len(),
                    bytes: photos::bytes_of(&missing),
                    downloaded: index.photos.len() - missing.len(),
                    curl: photos::CURL.find().is_some(),
                }
            })
            .await;
            if let (Some(ui), Ok(on_disk)) = (weak.upgrade(), on_disk) {
                ui.photos.on_disk.set(Some(on_disk));
                ui.refresh();
            }
        });
    }

    /// Downloads the missing photos one after the other, with the progress in the panel, then
    /// adds their collection if there isn't one by its name and opens it.
    fn start_download(self: &Rc<Self>) {
        let Some((index, folder)) = self.photos.source.clone() else {
            return;
        };
        if self.photos.busy.replace(true) {
            return;
        }
        self.photos.clear_failures();
        self.open.replace(Some(COLLECTION_NAME.to_owned()));
        self.refresh();
        let weak = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            let missing = {
                let (index, folder) = (index.clone(), folder.clone());
                gio::spawn_blocking(move || {
                    photos::missing(&index, &folder)
                        .into_iter()
                        .cloned()
                        .collect::<Vec<_>>()
                })
                .await
                .unwrap_or_default()
            };
            let Some(ui) = weak.upgrade() else { return };
            let failures = ui.download(&index, &folder, missing).await;
            ui.photos.failures.replace(failures);
            ui.photos.busy.set(false);
            ui.add_photo_collection(&folder);
            ui.check_photos();
        });
    }

    /// Downloads `missing` of `index` into `folder`; returns the photos that failed and why.
    async fn download(
        &self,
        index: &Index,
        folder: &Path,
        missing: Vec<Photo>,
    ) -> Vec<(String, Failure)> {
        let mut failures = Vec::new();
        if missing.is_empty() {
            return failures;
        }
        let Some(curl) = photos::CURL.find() else {
            failures.push((String::new(), Failure::NoCurl));
            return failures;
        };
        let progress = &self.photos.progress;
        let count = missing.len();
        for (number, photo) in missing.into_iter().enumerate() {
            let text = trf(
                // TRANSLATORS: The photo that is downloaded now, such as "3 of 11".
                msg!("{number} of {count}"),
                &[("number", &(number + 1)), ("count", &count)],
            );
            progress.set(fraction(number, count), &text);
            self.photos.status.set_text(&photo.title);
            let result = {
                let (index, folder, curl, photo) = (
                    index.clone(),
                    folder.to_path_buf(),
                    curl.clone(),
                    photo.clone(),
                );
                gio::spawn_blocking(move || photos::download(&index, &photo, &folder, &curl)).await
            };
            match result {
                Ok(Ok(())) => {}
                Ok(Err(failure)) => failures.push((photo.title.clone(), failure)),
                Err(_) => failures.push((photo.title.clone(), Failure::Network(String::new()))),
            }
        }
        failures
    }

    /// Adds the collection of the photos, with their folder as its member, unless there is a
    /// collection by its name.
    fn add_photo_collection(&self, folder: &Path) {
        let Some(state) = self.model.state() else {
            return;
        };
        if !Collection::names(&state)
            .iter()
            .any(|name| name == COLLECTION_NAME)
        {
            self.model.set(
                PICTURES,
                Some(COLLECTION_NAME),
                Value::List(vec![tilde(folder)]),
            );
        }
    }

    /// Asks whether to remove the downloaded photos, then removes them.
    fn ask_remove(self: &Rc<Self>) {
        let Some((index, folder)) = self.photos.source.clone() else {
            return;
        };
        let window = window_of(&self.body);
        let weak = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            let detail = trf(
                msg!("“Download” brings them back to {folder}."),
                &[("folder", &tilde(&folder))],
            );
            let is_yes = is_confirmed(
                window.as_ref(),
                (tr(msg!("Remove the downloaded photos?")), &detail),
                tr(msg!("Remove")),
                Weight::Removes,
            )
            .await;
            if !is_yes {
                return;
            }
            let removed = gio::spawn_blocking(move || photos::remove(&index, &folder)).await;
            let Some(ui) = weak.upgrade() else { return };
            let failures = match removed {
                Ok(Err(error)) => vec![(String::new(), Failure::Disk(error.to_string()))],
                Ok(Ok(_)) | Err(_) => Vec::new(),
            };
            ui.photos.failures.replace(failures);
            ui.check_photos();
        });
    }
}

/// `done` of `all` as a fraction for a progress bar.
fn fraction(done: usize, all: usize) -> f64 {
    let as_float = |n: usize| f64::from(u32::try_from(n).unwrap_or(u32::MAX));
    if all == 0 {
        1.0
    } else {
        as_float(done) / as_float(all)
    }
}
