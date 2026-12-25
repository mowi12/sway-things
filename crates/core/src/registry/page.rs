// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The pages of the app and the sidebar groups they belong to.

use super::setting::Msg;
use crate::msg;

/// A group of pages in the sidebar.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Group {
    /// Input devices and sound
    Devices,
    /// Networks and the devices found and connected over them
    Connections,
    /// The displays and what each one shows
    Screens,
    /// How windows, apps and the bar look
    Appearance,
    /// How the desktop behaves
    Desktop,
    /// Power, time, language and maintenance
    System,
}

impl Group {
    /// Every group, in sidebar order.
    pub const ALL: [Self; 6] = [
        Self::Devices,
        Self::Connections,
        Self::Screens,
        Self::Appearance,
        Self::Desktop,
        Self::System,
    ];

    /// The heading of the group in the sidebar.
    pub const fn title(self) -> Msg {
        match self {
            Self::Devices => msg!("Devices"),
            Self::Connections => msg!("Connections"),
            Self::Screens => msg!("Screens"),
            Self::Appearance => msg!("Appearance"),
            Self::Desktop => msg!("Desktop"),
            Self::System => msg!("System"),
        }
    }

    /// The pages of the group, in sidebar order.
    pub fn pages(self) -> impl Iterator<Item = Page> {
        Page::ALL
            .into_iter()
            .filter(move |page| page.group() == self)
    }
}

/// A page of the app.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Page {
    /// Mouse & Touchpad
    MouseTouchpad,
    /// Keyboard
    Keyboard,
    /// Cursor & Tablet
    CursorTablet,
    /// Sound
    Sound,
    /// Network
    Network,
    /// Bluetooth
    Bluetooth,
    /// Printers & Scanners
    PrintersScanners,
    /// Displays
    Displays,
    /// Workspaces
    Workspaces,
    /// Wallpaper
    Wallpaper,
    /// Brightness & Night Light
    BrightnessNightLight,
    /// Windows, including the SwayFX effects
    Windows,
    /// Apps Look & Feel
    AppsLookFeel,
    /// Bar
    Bar,
    /// Window Behavior
    WindowBehavior,
    /// Keyboard Shortcuts
    KeyboardShortcuts,
    /// Notifications
    Notifications,
    /// Apps & Autostart
    AppsAutostart,
    /// Screenshots & Clipboard
    ScreenshotsClipboard,
    /// Power & Battery: the power mode, the batteries, the lid and the power button
    PowerBattery,
    /// Lock Screen: locking, turning the screens off and suspending after a while, and the lock
    /// screen's look
    LockScreen,
    /// Region & Time
    RegionTime,
    /// Accessibility
    Accessibility,
    /// Environment
    Environment,
    /// About & Maintenance, which holds the preferences of Sway Things itself
    About,
}

impl Page {
    /// Every page, in sidebar order: grouped as in [`Group::ALL`].
    pub const ALL: [Self; 25] = [
        Self::MouseTouchpad,
        Self::Keyboard,
        Self::CursorTablet,
        Self::Sound,
        Self::Network,
        Self::Bluetooth,
        Self::PrintersScanners,
        Self::Displays,
        Self::Workspaces,
        Self::Wallpaper,
        Self::BrightnessNightLight,
        Self::Windows,
        Self::AppsLookFeel,
        Self::Bar,
        Self::WindowBehavior,
        Self::KeyboardShortcuts,
        Self::Notifications,
        Self::AppsAutostart,
        Self::ScreenshotsClipboard,
        Self::PowerBattery,
        Self::LockScreen,
        Self::RegionTime,
        Self::Accessibility,
        Self::Environment,
        Self::About,
    ];

    /// The page with this [id](Page::id), or with an id it had before or goes by too
    /// (`printers` and `scanners` for Printers & Scanners).
    pub fn from_id(id: &str) -> Option<Self> {
        match id {
            "printers" | "scanners" => Some(Self::PrintersScanners),
            _ => Self::ALL.into_iter().find(|page| page.id() == id),
        }
    }

    /// The id of the page, as used in deep links (`sway-things open <id>`).
    pub const fn id(self) -> &'static str {
        match self {
            Self::MouseTouchpad => "mouse-touchpad",
            Self::Keyboard => "keyboard",
            Self::CursorTablet => "cursor-tablet",
            Self::Displays => "displays",
            Self::Sound => "sound",
            Self::Bluetooth => "bluetooth",
            Self::Network => "network",
            Self::PrintersScanners => "printers-scanners",
            Self::Windows => "windows",
            Self::Wallpaper => "wallpaper",
            Self::AppsLookFeel => "apps-look-feel",
            Self::Bar => "bar",
            Self::WindowBehavior => "window-behavior",
            Self::Workspaces => "workspaces",
            Self::KeyboardShortcuts => "keyboard-shortcuts",
            Self::Notifications => "notifications",
            Self::AppsAutostart => "apps-autostart",
            Self::ScreenshotsClipboard => "screenshots-clipboard",
            Self::PowerBattery => "power-battery",
            Self::LockScreen => "lock-screen",
            Self::BrightnessNightLight => "brightness-night-light",
            Self::RegionTime => "region-time",
            Self::Accessibility => "accessibility",
            Self::Environment => "environment",
            Self::About => "about",
        }
    }

    /// The sidebar group of the page.
    pub const fn group(self) -> Group {
        match self {
            Self::MouseTouchpad | Self::Keyboard | Self::CursorTablet | Self::Sound => {
                Group::Devices
            }
            Self::Network | Self::Bluetooth | Self::PrintersScanners => Group::Connections,
            Self::Displays | Self::Workspaces | Self::Wallpaper | Self::BrightnessNightLight => {
                Group::Screens
            }
            Self::Windows | Self::AppsLookFeel | Self::Bar => Group::Appearance,
            Self::WindowBehavior
            | Self::KeyboardShortcuts
            | Self::Notifications
            | Self::AppsAutostart
            | Self::ScreenshotsClipboard => Group::Desktop,
            Self::PowerBattery
            | Self::LockScreen
            | Self::RegionTime
            | Self::Accessibility
            | Self::Environment
            | Self::About => Group::System,
        }
    }

    /// The title of the page, in the sidebar and the page header.
    pub const fn title(self) -> Msg {
        match self {
            Self::MouseTouchpad => msg!("Mouse & Touchpad"),
            Self::Keyboard => msg!("Keyboard"),
            Self::CursorTablet => msg!("Cursor & Tablet"),
            Self::Displays => msg!("Displays"),
            Self::Sound => msg!("Sound"),
            Self::Bluetooth => msg!("Bluetooth"),
            Self::Network => msg!("Network"),
            Self::PrintersScanners => msg!("Printers & Scanners"),
            Self::Windows => msg!("Windows"),
            Self::Wallpaper => msg!("Wallpaper"),
            Self::AppsLookFeel => msg!("Apps Look & Feel"),
            Self::Bar => msg!("Bar"),
            Self::WindowBehavior => msg!("Window Behavior"),
            Self::Workspaces => msg!("Workspaces"),
            Self::KeyboardShortcuts => msg!("Keyboard Shortcuts"),
            Self::Notifications => msg!("Notifications"),
            Self::AppsAutostart => msg!("Apps & Autostart"),
            Self::ScreenshotsClipboard => msg!("Screenshots & Clipboard"),
            Self::PowerBattery => msg!("Power & Battery"),
            Self::LockScreen => msg!("Lock Screen"),
            Self::BrightnessNightLight => msg!("Brightness & Night Light"),
            Self::RegionTime => msg!("Region & Time"),
            Self::Accessibility => msg!("Accessibility"),
            Self::Environment => msg!("Environment"),
            Self::About => msg!("About & Maintenance"),
        }
    }

    /// The one-line description under the title in the page header.
    pub const fn description(self) -> Msg {
        match self {
            Self::MouseTouchpad => msg!("Pointer speed, scrolling and touchpad"),
            Self::Keyboard => msg!("Layouts, switching shortcut, key repeat and XKB options"),
            Self::CursorTablet => msg!("Cursor theme, size and visibility"),
            Self::Displays => msg!("Arrange outputs, resolution, scale and profiles"),
            Self::Sound => msg!("Devices, volume and per-application levels"),
            Self::Bluetooth => msg!("Turn Bluetooth on and off, find and connect devices"),
            Self::Network => msg!("Wi-Fi networks, wired and VPN connections"),
            Self::PrintersScanners => {
                msg!("Printers with their ink and queue, scanners and scanning documents")
            }
            Self::Windows => msg!("Borders, colors, gaps and title bars of tiled windows"),
            Self::Wallpaper => msg!("The picture or color behind your windows"),
            Self::AppsLookFeel => msg!("Theme, icons, fonts and dark mode for applications"),
            Self::Bar => msg!("Where the bar stands, what it shows and how it looks"),
            Self::WindowBehavior => msg!("How focus, floating and tiling behave"),
            Self::Workspaces => msg!("Which display each workspace is on, and how new ones start"),
            Self::KeyboardShortcuts => msg!("All bindings, gestures and media keys"),
            Self::Notifications => msg!("Notification daemon settings"),
            Self::AppsAutostart => {
                msg!("Default applications and everything that starts with sway")
            }
            Self::ScreenshotsClipboard => msg!("Capturing the screen and clipboard history"),
            Self::PowerBattery => msg!("Power mode, battery, the lid and the power button"),
            Self::LockScreen => {
                msg!(
                    "Locking, turning off and suspending after a while, and the lock screen's look"
                )
            }
            Self::BrightnessNightLight => msg!("Screen brightness and color temperature"),
            Self::RegionTime => msg!("Time zone, language and formats"),
            Self::Accessibility => {
                msg!("High contrast, animations, scrollbars and the text cursor")
            }
            Self::Environment => msg!("Environment variables and Wayland compatibility"),
            Self::About => msg!("Versions, config check, history and Sway Things preferences"),
        }
    }

    /// The settings of other pages the page points to, by key: each gets a row that opens it
    /// there. Accessibility points to the larger cursor, the larger text and the key repeat.
    pub const fn links(self) -> &'static [&'static str] {
        match self {
            Self::Accessibility => &[
                super::cursor::SIZE,
                super::look::TEXT_SCALE,
                super::input::REPEAT_DELAY,
            ],
            _ => &[],
        }
    }

    /// More words a search finds the page by: for pages without settings, what they are about.
    pub const fn keywords(self) -> &'static [Msg] {
        match self {
            Self::PrintersScanners => &[
                msg!("printer"),
                msg!("print"),
                msg!("toner"),
                msg!("ink"),
                msg!("paper"),
                msg!("print queue"),
                msg!("CUPS"),
                msg!("scanner"),
                msg!("scan"),
                msg!("scanning"),
                msg!("document"),
                msg!("SANE"),
            ],
            Self::PowerBattery => &[
                msg!("power mode"),
                msg!("power profile"),
                msg!("power saver"),
                msg!("performance"),
                msg!("battery"),
                msg!("charge limit"),
                msg!("battery health"),
                msg!("lid"),
                msg!("power button"),
                msg!("logind"),
            ],
            Self::RegionTime => &[
                msg!("time zone"),
                msg!("timezone"),
                msg!("clock"),
                msg!("date"),
                msg!("time"),
                msg!("NTP"),
                msg!("synchronize"),
            ],
            Self::About => &[
                msg!("checkup"),
                msg!("doctor"),
                msg!("validate"),
                msg!("reload"),
                msg!("conflicts"),
                msg!("include line"),
                msg!("version"),
            ],
            _ => &[],
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::{Group, Page};
    use crate::registry::{Registry, Setting};

    #[test]
    fn ids_are_unique_kebab_case_and_round_trip() {
        let mut seen = HashSet::new();
        for page in Page::ALL {
            let id = page.id();
            assert!(seen.insert(id), "duplicate id {id}");
            assert!(
                !id.is_empty()
                    && !id.starts_with('-')
                    && !id.ends_with('-')
                    && !id.contains("--")
                    && id.bytes().all(|b| b.is_ascii_lowercase() || b == b'-'),
                "{id} isn't kebab-case"
            );
            assert_eq!(Page::from_id(id), Some(page));
        }
        assert_eq!(Page::from_id("no-such-page"), None);
        // The ids the page had before, and the one it goes by too.
        assert_eq!(Page::from_id("printers"), Some(Page::PrintersScanners));
        assert_eq!(Page::from_id("scanners"), Some(Page::PrintersScanners));
    }

    #[test]
    fn pages_are_listed_group_by_group() {
        let listed: Vec<Page> = Group::ALL.into_iter().flat_map(Group::pages).collect();
        assert_eq!(listed, Page::ALL);
        for group in Group::ALL {
            assert!(group.pages().next().is_some(), "{group:?} is empty");
        }
    }

    #[test]
    fn texts_are_set() {
        for page in Page::ALL {
            assert!(!page.title().msgid().is_empty(), "{page:?}");
            assert!(!page.description().msgid().is_empty(), "{page:?}");
            assert!(!page.description().msgid().ends_with('.'), "{page:?}");
        }
    }

    #[test]
    fn settings_follow_the_page_order() {
        let position = |page| Page::ALL.iter().position(|p| *p == page);
        let positions: Vec<_> = Registry::builtin()
            .iter()
            .map(|setting| position(setting.page()))
            .collect();
        assert!(positions.is_sorted(), "settings aren't in page order");
    }

    #[test]
    fn links_open_settings_of_other_pages() {
        for page in Page::ALL {
            for key in page.links() {
                let setting = Registry::builtin().get(key);
                assert!(setting.is_some(), "{page:?} links to unknown {key}");
                assert_ne!(setting.map(Setting::page), Some(page), "{key}");
            }
        }
        assert_eq!(Page::Accessibility.links().len(), 3);
    }
}
