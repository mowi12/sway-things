// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The one place a page is built: one exhaustive `match` over the pages, so a new page can't be
//! forgotten. The live pages (Sound, Bluetooth, Network, Region & Time, Power & Battery, Printers &
//! Scanners) are built around a handle from the core at the endpoints of [`Services`]; Lock
//! Screen and Wallpaper around a widget of their own over the model; every other page from the
//! registry ([`PageView::for_settings`]), with its own parts.

use gtk::prelude::*;
use sway_things_core::registry::{self, Page, Registry, Value};

use super::{
    BluetoothPage, LockScreenPage, NetworkPage, PageView, Placeholder, PowerBatteryPage,
    PrintersPage, RegionTimePage, Services, SoundPage,
};
use crate::i18n::{msg, tr};
use crate::model::Model;

/// The view of `page`, for the settings of `model` (`None` while they load) and the services at
/// `services`.
pub fn build_page(page: Page, model: Option<&Model>, services: &Services) -> PageView {
    let endpoints = services.endpoints();
    match page {
        // Live state from the sound server, not settings; only the preference for volume above
        // 100 % comes from the model.
        Page::Sound => {
            let body = SoundPage::new(&endpoints.sound);
            if let Some(model) = model {
                let weak = body.downgrade();
                follow(model, registry::app::SOUND_ABOVE_100, is_on, move |above| {
                    if let Some(body) = weak.upgrade() {
                        body.set_above_100(above);
                    }
                });
            }
            live_view(page, &body, body.advanced_button())
        }
        // Live state from BlueZ, not settings; only the preference for searching comes from the
        // model.
        Page::Bluetooth => {
            let body = BluetoothPage::new(&endpoints.bluetooth);
            if let Some(model) = model {
                let weak = body.downgrade();
                follow(
                    model,
                    registry::app::BLUETOOTH_SEARCH,
                    is_manual,
                    move |manual| {
                        if let Some(body) = weak.upgrade() {
                            body.set_manual_search(manual);
                        }
                    },
                );
            }
            live_view(page, &body, body.advanced_button())
        }
        // Live state from NetworkManager, likewise.
        Page::Network => {
            let body = NetworkPage::new(&endpoints.network);
            if let Some(model) = model {
                let weak = body.downgrade();
                follow(
                    model,
                    registry::app::WIFI_SEARCH,
                    is_manual,
                    move |manual| {
                        if let Some(body) = weak.upgrade() {
                            body.set_manual_search(manual);
                        }
                    },
                );
            }
            live_view(page, &body, body.advanced_button())
        }
        // Live state from timedated; only the automatic time zone comes from the model.
        Page::RegionTime => region_time_page(page, model, &endpoints.region),
        // Live state from power-profiles-daemon, UPower and logind; the model only says what the
        // notes of the lid mention.
        Page::PowerBattery => {
            let model = model.filter(|model| model.error().is_none());
            let body = PowerBatteryPage::new(&endpoints.power, model);
            live_view(page, &body, None)
        }
        // The rows of the idle handling and the lock screen's look, with their own sections.
        Page::LockScreen => match model {
            Some(model) if model.error().is_none() => {
                let body = LockScreenPage::new(model);
                let view = live_view(page, &body, None);
                view.set_rows(body.rows());
                view.add_page_reset(model, page);
                view
            }
            _ => settings_page(page, model, services),
        },
        // Live state from CUPS and SANE: nothing of it comes from the model.
        Page::PrintersScanners => {
            let body = PrintersPage::with_scanners(&endpoints.print, &endpoints.scan);
            live_view(page, &body, Some(body.advanced_button()))
        }
        Page::Wallpaper => match model {
            Some(model) if model.error().is_none() => {
                let body = super::wallpaper_page(model);
                let view = PageView::new(tr(page.title()), tr(page.description()), &body);
                view.add_page_reset(model, page);
                view
            }
            _ => settings_page(page, model, services),
        },
        Page::MouseTouchpad
        | Page::Keyboard
        | Page::CursorTablet
        | Page::Displays
        | Page::Windows
        | Page::AppsLookFeel
        | Page::Bar
        | Page::WindowBehavior
        | Page::Workspaces
        | Page::KeyboardShortcuts
        | Page::Notifications
        | Page::AppsAutostart
        | Page::ScreenshotsClipboard
        | Page::BrightnessNightLight
        | Page::Accessibility
        | Page::Environment
        | Page::About => settings_page(page, model, services),
    }
}

/// Region & Time: live state from timedated at `bus`, with the row of the automatic time zone
/// from `model`.
fn region_time_page(
    page: Page,
    model: Option<&Model>,
    bus: &sway_things_core::region::Bus,
) -> PageView {
    let body = RegionTimePage::new(bus, model);
    let view = live_view(page, &body, None);
    if let Some(model) = model.filter(|model| model.error().is_none()) {
        let weak = body.downgrade();
        follow(
            model,
            registry::region::AUTOMATIC_TIMEZONE,
            is_on,
            move |on| {
                if let Some(body) = weak.upgrade() {
                    body.set_automatic_timezone(on);
                }
            },
        );
        view.set_rows(body.rows());
        view.add_page_reset(model, page);
    }
    view
}

/// A page built from the registry, with its parts; a placeholder while the settings load or if
/// they can't be.
fn settings_page(page: Page, model: Option<&Model>, services: &Services) -> PageView {
    let Some(model) = model else {
        return PageView::unbuilt(page);
    };
    if let Some(error) = model.error() {
        let placeholder = Placeholder::failed(tr(msg!("Settings can't be loaded")), &error);
        return PageView::new(tr(page.title()), tr(page.description()), &placeholder);
    }
    PageView::for_settings(model, page, services).unwrap_or_else(|| PageView::unbuilt(page))
}

/// Whether a switch is on.
fn is_on(value: &Value) -> bool {
    *value == Value::Bool(true)
}

/// Whether a search preference asks for searches only on request.
fn is_manual(value: &Value) -> bool {
    matches!(value, Value::Choice(choice) if choice == "manual")
}

/// Calls `apply` with whether the value of the preference `key` in effect passes `test`, now
/// and whenever the settings change; `false` while it has none.
fn follow(model: &Model, key: &str, test: fn(&Value) -> bool, apply: impl Fn(bool) + 'static) {
    let Some(setting) = Registry::builtin().get(key) else {
        return;
    };
    let update = move |model: &Model| {
        apply(
            model
                .view(setting, None)
                .is_some_and(|view| test(&view.value)),
        );
    };
    update(model);
    model.connect_changed(update);
}

/// The view of a live page: `body` under the page's title, with its `advanced` button, which
/// starts the specialist tool, at the end of the header.
fn live_view(page: Page, body: &impl IsA<gtk::Widget>, advanced: Option<gtk::Button>) -> PageView {
    let view = PageView::new(tr(page.title()), tr(page.description()), body);
    if let (Some(header), Some(advanced)) = (view.header(), advanced) {
        header.set_end(&advanced);
    }
    view
}
