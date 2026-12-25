// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Picks a color from the real screens. It is the only thing in the gallery that looks at the
//! system, and only on a click: grim takes a picture of each screen, which stays in memory.

use std::time::Duration;

use gtk::prelude::*;
use gtk::{gdk, gio, glib};
use gtk4_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};
use sway_things_core::capture::shot::{self, Target};
use sway_things_ui::color_picker::FromScreen;
use sway_things_ui::loupe::{self, Names, Picture, Screen};

/// How long a popover takes to be gone from the screen.
const GONE: Duration = Duration::from_millis(180);

/// Shows the glass over all screens, and says what was picked.
pub fn pick(done: FromScreen) {
    glib::spawn_future_local(async move {
        glib::timeout_future(GONE).await;
        match screens().await {
            Ok(screens) => {
                let names = Names {
                    zoom: "Zoom",
                    hint: "Scroll to zoom",
                    cancel: "Cancel",
                };
                loupe::pick(screens, names, |color| done(Ok(color)));
            }
            Err(why) => done(Err(why)),
        }
    });
}

async fn screens() -> Result<Vec<Screen>, String> {
    let is_wayland = gdk::Display::default().is_some_and(|display| display.backend().is_wayland());
    if !is_wayland || !gtk4_layer_shell::is_supported() {
        return Err("Nothing can be shown over the whole screen here".to_owned());
    }
    let monitors = gdk::Display::default()
        .ok_or("There is no display")?
        .monitors();
    // All at once, so that they are of the same moment.
    let pictures: Vec<_> = (0..monitors.n_items())
        .filter_map(|index| monitors.item(index).and_downcast::<gdk::Monitor>())
        .filter_map(|monitor| {
            let name = monitor.connector()?.to_string();
            let picture = gio::spawn_blocking(move || {
                shot::grim(&Target::Output(name), "ppm")
                    .map_err(|error| error.to_string())
                    .and_then(|bytes| {
                        Picture::from_ppm(&bytes).ok_or_else(|| "The picture can’t be read".into())
                    })
            });
            Some((monitor, picture))
        })
        .collect();
    let mut screens = Vec::new();
    for (monitor, picture) in pictures {
        let picture = picture
            .await
            .map_err(|_| "The picture couldn’t be taken".to_owned())??;
        let window = gtk::Window::new();
        window.init_layer_shell();
        window.set_layer(Layer::Overlay);
        window.set_namespace(Some("sway-things-loupe"));
        window.set_keyboard_mode(KeyboardMode::Exclusive);
        window.set_monitor(Some(&monitor));
        // Over the bar too.
        window.set_exclusive_zone(-1);
        for edge in [Edge::Left, Edge::Right, Edge::Top, Edge::Bottom] {
            window.set_anchor(edge, true);
        }
        screens.push(Screen { window, picture });
    }
    Ok(screens)
}
