// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The building blocks of the app.

mod accessibility;
pub(crate) mod app_opacity;
pub(crate) mod app_picker;
mod apps;
mod automatic_style;
pub(crate) mod banners;
mod bar;
pub(crate) mod beneath;
mod bluetooth;
mod brightness;
mod capture;
mod clamp;
pub(crate) mod copy_block;
mod cursor;
mod device_selector;
pub(crate) mod dialog;
mod displays;
mod dragged;
mod environment;
mod fields;
mod generated;
mod group_row;
pub(crate) mod icon_file;
mod install;
mod keyboard;
mod layout_list;
mod layout_picture;
mod links;
mod list;
mod live;
mod look;
pub(crate) mod menu;
pub mod message;
mod missing;
mod network;
mod night_light;
mod note;
mod notification_panel;
mod notifications;
mod page_view;
mod pages;
pub(crate) mod pickers;
mod place;
pub(crate) mod placeholder;
mod power;
mod printers;
mod problem;
mod region;
mod rows;
mod search_button;
mod services;
mod setting_row;
mod shortcuts;
mod sidebar;
mod sound;
mod system_switch;
pub(crate) mod tabs;
mod test_area;
pub mod text;
mod values;
pub(crate) mod verbatim;
mod wallpaper;
mod welcome;
mod window_presets;
pub(crate) mod workspace_gaps;
mod workspace_keys;
mod workspace_names;
mod workspaces;
mod xkb_options;

pub use app_opacity::AppOpacity;
pub use app_picker::AppPicker;
pub use apps::AutostartList;
pub use bar::ask_to_keep as ask_to_keep_bar;
pub use bluetooth::{BluetoothPage, Bus as BluetoothBus};
pub use brightness::panel_for as brightness_panel;
pub use clamp::{Clamp, MAXIMUM_WIDTH};
pub use copy_block::{CopyBlock, Kind as CopyKind};
pub use device_selector::DeviceSelector;
pub(crate) use displays::short_label as displays_short_label;
pub use displays::{Arrangement, Canvas, OutputPicker};
pub use dragged::Dragged;
pub use environment::VariableList;
pub use generated::{GeneratedWindow, confirm_overwrite};
pub use group_row::GroupRow;
pub use install::SHOW_HELPER;
pub use layout_list::LayoutList;
pub use layout_picture::LayoutPicture;
pub use network::{Bus as NetworkBus, NetworkPage};
pub use page_view::PageView;
pub use pages::build_page;
pub use place::Place;
pub use power::{LockScreenPage, PowerBatteryPage};
pub use printers::{
    DetailsDialog as PrinterDetails, PrintersPage, ScanDialog, ScanService, Service as PrintService,
};
pub use region::RegionTimePage;
pub use services::{
    Endpoints, OPEN_LINK, RELOAD_SWAY, SHOW_BINDING, SHOW_GENERATED, SHOW_INSTRUCTIONS, Services,
    confirm_reload, gtk_version, open_link, show_binding, show_generated, show_instructions,
};
pub use setting_row::SettingRow;
pub use shortcuts::{
    ActionRow as ShortcutActionRow, Answer as ShortcutAnswer, Captured, Editor as ShortcutEditor,
    GdkKeymap, GestureDialog, GestureList, ModeDialog, Sheet as ShortcutSheet, ShortcutList,
    capture,
};
pub use sidebar::Sidebar;
pub use sound::{Server as SoundServer, SoundPage};
pub use sway_things_ui::{RowLayout, TEXT_WIDTH};
pub use test_area::TestArea;
pub use wallpaper::page as wallpaper_page;
pub use welcome::Welcome;
pub use workspace_gaps::WorkspaceGaps;
pub use workspace_names::WorkspaceNames;
pub use workspaces::WorkspaceMap;
pub use xkb_options::OptionBrowser;
