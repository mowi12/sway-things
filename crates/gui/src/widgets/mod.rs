// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The building blocks of the app.

mod accessibility;
pub(crate) mod app_opacity;
pub(crate) mod app_picker;
mod apps;
pub(crate) mod badge;
mod bar;
mod bluetooth;
mod brightness;
mod capture;
mod clamp;
pub(crate) mod code_view;
mod collapse;
pub(crate) mod copy_block;
mod cursor;
mod device_selector;
pub(crate) mod dialog;
mod displays;
mod environment;
mod fields;
mod generated;
mod group_row;
pub(crate) mod icon_file;
mod keyboard;
mod layout_list;
mod links;
mod list;
mod live;
mod look;
pub(crate) mod menu;
pub mod message;
mod network;
mod night_light;
mod notifications;
mod page_header;
mod page_view;
mod pages;
mod panes;
mod pickers;
mod place;
pub(crate) mod placeholder;
mod power;
mod printers;
mod problem;
mod region;
mod row_layout;
mod rows;
mod scroll_line;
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
mod toast;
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
pub use bluetooth::{BluetoothPage, Bus as BluetoothBus};
pub use brightness::panel_for as brightness_panel;
pub use clamp::Clamp;
pub use copy_block::{CopyBlock, Kind as CopyKind};
pub use device_selector::DeviceSelector;
pub use displays::{Arrangement, Canvas, OutputPicker};
pub use environment::VariableList;
pub use generated::{GeneratedWindow, confirm_overwrite};
pub use group_row::GroupRow;
pub use layout_list::LayoutList;
pub use network::{Bus as NetworkBus, NetworkPage};
pub use page_header::PageHeader;
pub use page_view::{MAXIMUM_WIDTH, PageView};
pub use pages::build_page;
pub use panes::Panes;
pub use place::Place;
pub use placeholder::Placeholder;
pub use power::{LockScreenPage, PowerBatteryPage};
pub use printers::{PrintersPage, ScanDialog, ScanService, Service as PrintService};
pub use region::RegionTimePage;
pub use row_layout::{RowLayout, TEXT_WIDTH};
pub use scroll_line::{FULL_OFFSET, ScrollLine, scroller_in};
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
pub use test_area::TestArea;
pub use wallpaper::page as wallpaper_page;
pub use welcome::Welcome;
pub use workspace_gaps::WorkspaceGaps;
pub use workspace_names::WorkspaceNames;
pub use workspaces::WorkspaceMap;
pub use xkb_options::OptionBrowser;
