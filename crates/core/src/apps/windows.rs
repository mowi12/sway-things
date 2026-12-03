// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The apps with open windows, for picking one by its windows: each by the `app_id` of its
//! Wayland windows or the `class` of its Xwayland ones, as per-app rules name it.

use std::collections::BTreeMap;
use std::path::PathBuf;

use crate::ipc::types::Node;
use crate::ipc::{Client, IpcError};

/// An app with open windows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenApp {
    /// Its `app_id` (Wayland) or `class` (Xwayland).
    pub id: String,
    /// The title of one of its windows.
    pub title: Option<String>,
    /// How many windows it has open.
    pub windows: usize,
}

/// The apps with windows in `tree`, sorted by their identifier without regard to case. A window
/// with neither an `app_id` nor a `class` can't be named by a rule and is left out.
pub fn open_apps(tree: &Node) -> Vec<OpenApp> {
    let mut apps: BTreeMap<(String, String), OpenApp> = BTreeMap::new();
    let mut stack = vec![tree];
    while let Some(node) = stack.pop() {
        stack.extend(node.nodes.iter().chain(&node.floating_nodes));
        let class = node
            .window_properties
            .as_ref()
            .and_then(|properties| properties.class.clone());
        let Some(id) = node.app_id.clone().or(class).filter(|id| !id.is_empty()) else {
            continue;
        };
        let app = apps
            .entry((id.to_lowercase(), id.clone()))
            .or_insert_with(|| OpenApp {
                id,
                title: None,
                windows: 0,
            });
        app.windows += 1;
        if app.title.is_none() {
            app.title.clone_from(&node.name);
        }
    }
    apps.into_values().collect()
}

/// Reads the apps with open windows from the session on `socket` ([`open_apps`]).
///
/// # Errors
///
/// The errors of [`Client::connect_to`] and [`Client::tree`].
pub async fn read_open_apps(socket: impl Into<PathBuf>) -> Result<Vec<OpenApp>, IpcError> {
    let mut client = Client::connect_to(socket).await?;
    Ok(open_apps(&client.tree().await?))
}

#[cfg(test)]
mod tests {
    use super::{OpenApp, open_apps};
    use crate::ipc::types::Node;

    #[test]
    fn every_app_with_windows_is_listed_once_by_its_app_id_or_class() {
        let tree: Node = serde_json::from_value(serde_json::json!({
            "id": 1, "name": "root", "type": "root", "border": "none", "current_border_width": 0,
            "layout": "splith", "orientation": "horizontal", "percent": null,
            "rect": {"x": 0, "y": 0, "width": 0, "height": 0},
            "window_rect": {"x": 0, "y": 0, "width": 0, "height": 0},
            "deco_rect": {"x": 0, "y": 0, "width": 0, "height": 0},
            "geometry": {"x": 0, "y": 0, "width": 0, "height": 0},
            "urgent": false, "focused": false, "focus": [], "sticky": false,
            "floating_nodes": [],
            "nodes": [
                view(2, "~: foot", Some("foot"), None),
                view(3, "vim", Some("foot"), None),
                view(4, "Steam", None, Some("steam")),
                view(5, "nothing", None, None),
            ],
        }))
        .unwrap();
        assert_eq!(
            open_apps(&tree),
            [
                OpenApp {
                    id: "foot".to_owned(),
                    title: Some("vim".to_owned()),
                    windows: 2
                },
                OpenApp {
                    id: "steam".to_owned(),
                    title: Some("Steam".to_owned()),
                    windows: 1
                },
            ]
        );
    }

    fn view(id: i64, title: &str, app_id: Option<&str>, class: Option<&str>) -> serde_json::Value {
        serde_json::json!({
            "id": id, "name": title, "type": "con", "border": "none", "current_border_width": 0,
            "layout": "none", "orientation": "none", "percent": 1.0,
            "rect": {"x": 0, "y": 0, "width": 0, "height": 0},
            "window_rect": {"x": 0, "y": 0, "width": 0, "height": 0},
            "deco_rect": {"x": 0, "y": 0, "width": 0, "height": 0},
            "geometry": {"x": 0, "y": 0, "width": 0, "height": 0},
            "urgent": false, "focused": false, "focus": [], "sticky": false,
            "nodes": [], "floating_nodes": [],
            "app_id": app_id,
            "window_properties": class.map(|class| serde_json::json!({"class": class})),
        })
    }
}
