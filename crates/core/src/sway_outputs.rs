// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The outputs (displays) of the session: what is connected, how it is set up now, what comes and
//! goes, and which outputs only have stored settings.
//!
//! [`Outputs`] is the list, built from `GET_OUTPUTS`. [`OutputWatch`] keeps it current: it reads
//! the outputs again whenever sway sends an `output` event, and never polls. Outputs that aren't
//! connected but have values in the settings files stay listed, so their values can still be seen
//! and removed.
//!
//! Settings are stored for an output by its [identifier](Output::identifier): make, model and
//! serial as sway joins them (`Samsung Electric Company LF27T850 H4LR100370`), which stays the
//! same when a dock or another port gives the output another name (`DP-4`). An output without a
//! serial is stored by its name: two monitors of one model couldn't be told apart otherwise.
//! Every one of these strings is external: they are shown, and only reach a command through
//! [`OutputSelector::output`](crate::command::output::OutputSelector::output).
//!
//! ```no_run
//! use sway_things_core::sway_outputs::OutputWatch;
//!
//! # async fn example() -> Result<(), Box<dyn std::error::Error>> {
//! let socket = std::env::var_os("SWAYSOCK").ok_or("not in a sway session")?;
//! let mut watch = OutputWatch::connect(socket).await?;
//! for output in watch.outputs().iter() {
//!     println!("{} ({})", output.label(), output.name());
//! }
//! while let Some(change) = watch.changed().await {
//!     println!("{:?}", change?);
//! }
//! # Ok(())
//! # }
//! ```

use std::collections::{BTreeSet, VecDeque};

use crate::command::output::{Mode, Transform};
use crate::devices::Lockout;
use crate::ipc::types::{self, Event, EventType};
use crate::ipc::{Client, Events, IpcError};
use crate::registry::output::{ENABLED, MODE, POSITION, SCALE, TRANSFORM};
use crate::registry::{Scope, Value};
use crate::state::State;

impl crate::conflict::SessionOutputs for Outputs {
    fn identifier_of(&self, selector: &str) -> Option<&str> {
        self.find(selector).map(Output::identifier)
    }

    fn identifiers(&self) -> Vec<&str> {
        self.iter().map(Output::identifier).collect()
    }

    fn session_value(&self, identifier: &str, key: &str) -> Option<Value> {
        self.get(identifier)?.session_value(key)
    }
}

/// sway writes an output's identifier into a buffer of 128 bytes, so a longer one is cut off and
/// can't be matched reliably.
const MAX_IDENTIFIER: usize = 127;

/// A rectangle of the layout, in logical pixels: the size of the mode, turned by the transform and
/// divided by the scale.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct Rect {
    /// The left edge.
    pub x: i32,
    /// The top edge.
    pub y: i32,
    /// The width.
    pub width: i32,
    /// The height.
    pub height: i32,
}

impl Rect {
    /// The right edge: the first column right of the rectangle.
    pub fn right(self) -> i32 {
        self.x.saturating_add(self.width)
    }

    /// The bottom edge: the first row below the rectangle.
    pub fn bottom(self) -> i32 {
        self.y.saturating_add(self.height)
    }
}

/// An output.
#[derive(Debug, Clone, PartialEq)]
pub struct Output {
    name: String,
    identifier: String,
    make: String,
    model: String,
    serial: String,
    connected: bool,
    enabled: bool,
    focused: bool,
    modes: Vec<Mode>,
    mode: Option<Mode>,
    rect: Option<Rect>,
    scale: Option<f64>,
    transform: Option<Transform>,
}

impl Output {
    /// A connected output, from sway's description of it. Its identifier is filled in by
    /// [`Outputs::update`], which knows the others.
    fn connected(output: &types::Output) -> Self {
        let mode = |mode: &types::Mode| {
            let size = |pixels: i32| u32::try_from(pixels).ok();
            Mode::new(
                size(mode.width)?,
                size(mode.height)?,
                u32::try_from(mode.refresh).ok(),
            )
            .ok()
        };
        let mut modes: Vec<Mode> = Vec::with_capacity(output.modes.len());
        for found in output.modes.iter().filter_map(mode) {
            if !modes.contains(&found) {
                modes.push(found);
            }
        }
        let enabled = output.active;
        Self {
            name: output.name.clone(),
            identifier: String::new(),
            make: output.make.clone(),
            model: output.model.clone(),
            serial: output.serial.clone(),
            connected: true,
            enabled,
            focused: output.focused,
            modes,
            mode: output
                .current_mode
                .as_ref()
                .and_then(mode)
                .filter(|_| enabled),
            rect: enabled.then_some(Rect {
                x: output.rect.x,
                y: output.rect.y,
                width: output.rect.width,
                height: output.rect.height,
            }),
            // sway keeps the scale as a 32-bit float: 1.3 is reported as 1.2999999523. To six
            // places, it is the scale that was set again.
            scale: output
                .scale
                .filter(|scale| enabled && *scale > 0.0)
                .map(|scale| (scale * 1e6).round() / 1e6),
            transform: output
                .transform
                .as_deref()
                .and_then(Transform::from_name)
                .filter(|_| enabled),
        }
    }

    /// An output that isn't connected, of which only the identifier in the settings files is
    /// known.
    pub(crate) fn disconnected(identifier: &str) -> Self {
        Self {
            name: identifier.to_owned(),
            identifier: identifier.to_owned(),
            make: String::new(),
            model: String::new(),
            serial: String::new(),
            connected: false,
            enabled: false,
            focused: false,
            modes: Vec::new(),
            mode: None,
            rect: None,
            scale: None,
            transform: None,
        }
    }

    /// The make, model and serial as sway joins them to its identifier, if that fits sway's buffer.
    fn sway_identifier(&self) -> Option<String> {
        let identifier = format!("{} {} {}", self.make, self.model, self.serial);
        (identifier.len() <= MAX_IDENTIFIER).then_some(identifier)
    }

    /// The name sway gives the output, on DRM its connector (`DP-4`). It can change with the port
    /// or the dock. For an output that isn't connected, its identifier.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// What settings are stored for and commands select the output by: make, model and serial
    /// (`Dell Inc. DELL U2723QE ABC123`), or its name if it reports no serial, another connected
    /// output has the same identifier, or it is too long for sway.
    pub fn identifier(&self) -> &str {
        &self.identifier
    }

    /// The name to show: make and model, without the serial, or for an output that isn't
    /// connected, its identifier. sway reports a missing make or model as `Unknown`.
    pub fn label(&self) -> String {
        if !self.connected {
            return self.identifier.clone();
        }
        let known = |part: &str| !part.is_empty() && part != "Unknown";
        match (known(&self.make), known(&self.model)) {
            (true, true) => format!("{} {}", self.make, self.model),
            (true, false) => self.make.clone(),
            (false, true) => self.model.clone(),
            (false, false) => self.name.clone(),
        }
    }

    /// Whether the output is a laptop's or tablet's own panel, by its connector (eDP, LVDS, DSI,
    /// DPI).
    pub fn is_built_in(&self) -> bool {
        ["eDP-", "LVDS-", "DSI-", "DPI-"]
            .iter()
            .any(|prefix| self.name.starts_with(prefix))
    }

    /// The brand people know the make by: its first word (_Samsung_ for "Samsung Electric
    /// Company"), or for makes that EDID names after the company behind the brand, the brand
    /// (_LG_ for "Goldstar"). `None` if the output doesn't report its make.
    pub fn brand(&self) -> Option<String> {
        if self.make.is_empty() || self.make == "Unknown" {
            return None;
        }
        let first = self
            .make
            .split(|c: char| c.is_whitespace() || c == ',')
            .find(|word| !word.is_empty())
            .unwrap_or(&self.make)
            .trim_end_matches('.');
        let known = [
            ("Goldstar", "LG"),
            ("Ancor", "ASUS"),
            ("Hewlett", "HP"),
            ("Microstep", "MSI"),
            ("Lenovo", "Lenovo"),
            ("BenQ", "BenQ"),
        ];
        Some(
            known
                .iter()
                .find(|(company, _)| first.eq_ignore_ascii_case(company))
                .map_or_else(|| first.to_owned(), |(_, brand)| (*brand).to_owned()),
        )
    }

    /// The make, as sway reports it (`Unknown` if the output doesn't say).
    pub fn make(&self) -> &str {
        &self.make
    }

    /// The model, as sway reports it.
    pub fn model(&self) -> &str {
        &self.model
    }

    /// The serial number, as sway reports it.
    pub fn serial(&self) -> &str {
        &self.serial
    }

    /// Whether the output is connected. If not, it is listed for its stored settings.
    pub fn is_connected(&self) -> bool {
        self.connected
    }

    /// Whether the output is connected and switched on: it is part of the layout.
    pub fn is_enabled(&self) -> bool {
        self.connected && self.enabled
    }

    /// Whether the output has the focus.
    pub fn is_focused(&self) -> bool {
        self.focused
    }

    /// The modes the output offers, in sway's order, each once.
    pub fn modes(&self) -> &[Mode] {
        &self.modes
    }

    /// The mode in use, while the output is on.
    pub fn mode(&self) -> Option<Mode> {
        self.mode
    }

    /// Where the output is in the layout and how big, in logical pixels, while it is on.
    pub fn rect(&self) -> Option<Rect> {
        self.rect
    }

    /// The width and height of the output in pixels as turned, while it is on: a picture at its
    /// own size covers this many of them.
    pub fn pixels(&self) -> Option<(u32, u32)> {
        let mode = self.mode?;
        let sideways = self.transform.is_some_and(Transform::is_sideways);
        Some(if sideways {
            (mode.height(), mode.width())
        } else {
            (mode.width(), mode.height())
        })
    }

    /// The scale in use, while the output is on.
    pub fn scale(&self) -> Option<f64> {
        self.scale
    }

    /// The transform in use, while the output is on.
    pub fn transform(&self) -> Option<Transform> {
        self.transform
    }

    /// What the output runs with now for the Displays setting `key`, as the setting stores it:
    /// what sway decided where nothing sets it (the preferred mode, an automatic position or
    /// scale). `None` for another key, and for an output that is off or not connected, except
    /// whether it is on.
    pub fn session_value(&self, key: &str) -> Option<Value> {
        if key == ENABLED {
            return self.connected.then_some(Value::Bool(self.enabled));
        }
        if !self.is_enabled() {
            return None;
        }
        match key {
            MODE => self.mode.map(|mode| Value::Text(mode.to_string())),
            POSITION => self
                .rect
                .map(|rect| Value::Text(format!("{},{}", rect.x, rect.y))),
            SCALE => self.scale.map(Value::Decimal),
            TRANSFORM => self
                .transform
                .map(|transform| Value::Choice(transform.name().to_owned())),
            _ => None,
        }
    }
}

/// How the list changed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Change {
    /// An output was connected. The identifier is new in the list, or was listed as not
    /// connected.
    Added(String),
    /// An output was disconnected. It is gone from the list, or stays as not connected if it has
    /// stored settings.
    Removed(String),
    /// Something about a connected output changed: on or off, its mode, place, scale, transform
    /// or focus.
    Changed(String),
}

impl Change {
    /// The identifier of the output.
    pub fn identifier(&self) -> &str {
        match self {
            Self::Added(identifier) | Self::Removed(identifier) | Self::Changed(identifier) => {
                identifier
            }
        }
    }
}

/// The outputs: the connected ones in sway's order (on before off), then those that only have
/// stored settings, by identifier. Outputs that aren't desktops (VR headsets) are left out.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Outputs {
    connected: Vec<Output>,
    /// The identifiers of the outputs with stored settings.
    stored: BTreeSet<String>,
    disconnected: Vec<Output>,
}

impl Outputs {
    /// The outputs of a reply to `GET_OUTPUTS`, as sway sends it (JSON), for the tests of the
    /// front ends, which never see sway's types.
    ///
    /// # Panics
    ///
    /// If `json` isn't such a reply.
    #[cfg(any(test, feature = "test-support"))]
    pub fn from_reply(json: &str) -> Self {
        #[allow(clippy::expect_used, reason = "for tests only")]
        let found: Vec<types::Output> = serde_json::from_str(json).expect("a reply to GET_OUTPUTS");
        Self::new(&found)
    }

    /// The outputs of a reply to `GET_OUTPUTS`.
    pub(crate) fn new(outputs: &[types::Output]) -> Self {
        let mut list = Self::default();
        list.update(outputs);
        list
    }

    /// Replaces the connected outputs with those of a newer reply to `GET_OUTPUTS` and returns
    /// what changed: first the outputs that are gone, then the others in sway's order.
    pub(crate) fn update(&mut self, outputs: &[types::Output]) -> Vec<Change> {
        let mut connected: Vec<Output> = outputs
            .iter()
            .filter(|output| !output.non_desktop)
            .map(Output::connected)
            .collect();
        assign_identifiers(&mut connected);
        let mut changes: Vec<Change> = self
            .connected
            .iter()
            .filter(|old| !connected.iter().any(|new| new.identifier == old.identifier))
            .map(|old| Change::Removed(old.identifier.clone()))
            .collect();
        for new in &connected {
            match self
                .connected
                .iter()
                .find(|old| old.identifier == new.identifier)
            {
                None => changes.push(Change::Added(new.identifier.clone())),
                Some(old) if old != new => changes.push(Change::Changed(new.identifier.clone())),
                Some(_) => {}
            }
        }
        self.connected = connected;
        self.list_disconnected();
        changes
    }

    /// Lists the outputs that have values in `state` and aren't connected, and drops those whose
    /// values are gone. Call it after the state changed. Returns whether the list changed.
    pub fn set_stored(&mut self, state: &State) -> bool {
        let stored: BTreeSet<String> = state
            .entries()
            .into_iter()
            .filter(|entry| entry.setting.scope() == Scope::PerOutput)
            .filter_map(|entry| entry.device.map(ToOwned::to_owned))
            .collect();
        if stored == self.stored {
            return false;
        }
        self.stored = stored;
        let before = std::mem::take(&mut self.disconnected);
        self.list_disconnected();
        before != self.disconnected
    }

    fn list_disconnected(&mut self) {
        self.disconnected = self
            .stored
            .iter()
            .filter(|identifier| !self.is_connected(identifier))
            .map(|identifier| Output::disconnected(identifier))
            .collect();
    }

    fn is_connected(&self, identifier: &str) -> bool {
        self.connected
            .iter()
            .any(|output| output.identifier == identifier)
    }

    /// Every output: the connected ones in sway's order, then those that only have stored
    /// settings.
    pub fn iter(&self) -> impl Iterator<Item = &Output> {
        self.connected.iter().chain(&self.disconnected)
    }

    /// The output with this identifier.
    pub fn get(&self, identifier: &str) -> Option<&Output> {
        self.iter().find(|output| output.identifier == identifier)
    }

    /// The connected output with this name or identifier, as a line of the user's config or a
    /// command names it. sway compares both exactly.
    pub fn find(&self, name: &str) -> Option<&Output> {
        self.connected
            .iter()
            .find(|output| output.name == name || output.sway_identifier().as_deref() == Some(name))
    }

    /// The outputs that are on, in sway's order: the layout.
    pub fn enabled(&self) -> impl Iterator<Item = &Output> {
        self.connected.iter().filter(|output| output.enabled)
    }

    /// Whether switching off the output `identifier` would leave no output on.
    pub fn is_last_enabled(&self, identifier: &str) -> bool {
        let enabled: Vec<&Output> = self.enabled().collect();
        matches!(enabled.as_slice(), [only] if only.identifier == identifier)
    }

    /// What switching every output (`output` is `None`) or the output `output` (by its identifier
    /// or name) on or off would leave the user without: the last output that is on. `None` if
    /// one stays on, if the change switches on, or if none was on before (a session without
    /// outputs, which this change doesn't make worse).
    pub fn lockout(&self, output: Option<&str>, enabled: bool) -> Option<Lockout> {
        if enabled {
            return None;
        }
        let before = self.enabled().count();
        let after = self
            .enabled()
            .filter(|existing| {
                output.is_some_and(|name| {
                    existing.identifier != name
                        && existing.name != name
                        && existing.sway_identifier().as_deref() != Some(name)
                })
            })
            .count();
        (before > 0 && after == 0).then_some(Lockout::Display)
    }

    /// What switching every output (`output` is `None`) or one output on or off could leave the
    /// user without, when it isn't known which outputs are connected: switching off all of them
    /// leaves none, switching off one leaves the others.
    pub fn lockout_unknown(output: Option<&str>, enabled: bool) -> Option<Lockout> {
        (output.is_none() && !enabled).then_some(Lockout::Display)
    }
}

/// Gives each output of `connected` the identifier settings are stored by: make, model and serial
/// as sway joins them, or its name
///
/// - without a serial: two monitors of one model would share the identifier, and which one is
///   plugged in would decide what it stands for;
/// - while another connected output has the same identifier (a broken serial; once one of them
///   is gone, the other goes back to the identifier);
/// - if the identifier is longer than sway keeps.
fn assign_identifiers(connected: &mut [Output]) {
    let identifiers: Vec<Option<String>> = connected
        .iter()
        .map(|output| {
            let serial = output.serial.trim();
            let known = !serial.is_empty() && serial != "Unknown";
            output.sway_identifier().filter(|_| known)
        })
        .collect();
    for (index, output) in connected.iter_mut().enumerate() {
        let own = identifiers.get(index).cloned().flatten();
        let shared = own.as_ref().is_some_and(|own| {
            identifiers
                .iter()
                .enumerate()
                .any(|(other, identifier)| other != index && identifier.as_ref() == Some(own))
        });
        output.identifier = match own {
            Some(identifier) if !shared => identifier,
            _ => output.name.clone(),
        };
    }
}

/// The output list of a session, kept current with sway's `output` events.
#[derive(Debug)]
pub struct OutputWatch {
    outputs: Outputs,
    events: Events,
    /// A connection of its own, to read the outputs after each event.
    client: Client,
    /// Changes that weren't returned yet.
    pending: VecDeque<Change>,
}

impl OutputWatch {
    /// Subscribes to the `output` events of the session of `client` and reads its outputs, on a
    /// connection of its own ([`OutputWatch::connect`]).
    ///
    /// # Errors
    ///
    /// Those of [`OutputWatch::connect`].
    #[cfg(test)]
    pub(crate) async fn start(client: &Client) -> Result<Self, IpcError> {
        Self::connect(client.socket()).await
    }

    /// Connects to the session on `socket`, subscribes to its `output` events and reads its
    /// outputs.
    ///
    /// # Errors
    ///
    /// The errors of [`Client::connect_to`], [`Client::subscribe`] and [`Client::outputs`].
    pub async fn connect(socket: impl Into<std::path::PathBuf>) -> Result<Self, IpcError> {
        let mut client = Client::connect_to(socket).await?;
        // First the subscription, so an output that is plugged in meanwhile isn't missed.
        let events = client.subscribe(&[EventType::Output]).await?;
        let outputs = Outputs::new(&client.outputs().await?);
        Ok(Self {
            outputs,
            events,
            client,
            pending: VecDeque::new(),
        })
    }

    /// The outputs as of the last event.
    pub fn outputs(&self) -> &Outputs {
        &self.outputs
    }

    /// Lists the outputs that only have values in `state`; see [`Outputs::set_stored`].
    pub fn set_stored(&mut self, state: &State) -> bool {
        self.outputs.set_stored(state)
    }

    /// Waits until the list changes and returns how; several changes at once come one by one.
    /// `None` once sway closed the connection, which it does when it exits.
    ///
    /// sway sends an `output` event without details for every change of the layout, so the
    /// outputs are read again and only real changes are returned.
    ///
    /// # Errors
    ///
    /// [`IpcError::InvalidReply`] for an event or an output list that can't be read; the list may
    /// be out of date then, and the events after it still come. After [`IpcError::Io`] or
    /// [`IpcError::Protocol`] there are no more events.
    pub async fn changed(&mut self) -> Option<Result<Change, IpcError>> {
        loop {
            if let Some(change) = self.pending.pop_front() {
                return Some(Ok(change));
            }
            match self.events.next().await? {
                Ok(Event::Output(_)) => match self.client.outputs().await {
                    Ok(outputs) => self.pending.extend(self.outputs.update(&outputs)),
                    Err(error) => return Some(Err(error)),
                },
                Ok(_) => {}
                Err(error) => return Some(Err(error)),
            }
        }
    }
}

/// Who sets up the displays: what decides whether the generated sway config has `output` lines.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Displays {
    /// sway, from the `output` lines Sway Things generates.
    #[default]
    Sway,
    /// kanshi, from the profiles Sway Things remembers per combination of displays
    /// (`outputs::profiles`): kanshi applies them whenever displays come and go, so
    /// the sway config has no `output` lines that would contradict them at a reload. With
    /// `start`, the user's config doesn't start kanshi, so ours does.
    Kanshi {
        /// Whether the generated config starts kanshi.
        start: bool,
    },
}

impl Displays {
    /// This, or sway if the remembered displays aren't `readable` (`displays.toml` can't be
    /// read): kanshi would get nothing of what is set, so sway keeps setting the displays up
    /// from our lines. The app, the command line and `doctor` all decide by this.
    #[must_use]
    pub fn with_profiles(self, readable: bool) -> Self {
        if readable { self } else { Self::Sway }
    }

    /// Whether kanshi sets up the displays.
    pub fn is_kanshi(self) -> bool {
        matches!(self, Self::Kanshi { .. })
    }
}
