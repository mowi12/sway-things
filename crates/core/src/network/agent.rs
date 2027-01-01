// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The secret agent: the D-Bus object (`org.freedesktop.NetworkManager.SecretAgent`)
//! NetworkManager asks for a Wi-Fi password it doesn't have or that turned out wrong, and for the
//! secrets of a VPN. A Wi-Fi question becomes a [`SecretPrompt`] on a channel, which the page
//! shows as a dialog and answers. For a VPN it runs the plugin's auth dialog (see [`vpn`]); in
//! external UI mode the fields it describes become a [`VpnPrompt`].
//!
//! The page registers it only while it is open. It answers only for WPA and WPA3 Personal
//! passwords and those of an 802.1X network (the account's or the private key's), only when
//! NetworkManager allows a question, and for VPNs whose plugin has an auth dialog: everything
//! else (WireGuard) it leaves to other agents, such as nm-applet's. It keeps no secrets: those
//! it gets are kept as their flags tell NetworkManager (a remembered sign-in too, see
//! [`remember`]), or asked for again. It only answers calls from NetworkManager itself: another
//! program on the system bus can't make it show dialogs or run programs.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError, RwLock};

use async_channel::{Receiver, Sender};
use zbus::Connection;
use zbus::OwnedVariant;
use zbus::message::Header;

use super::nm::{SERVICE, value_bytes};
use super::openconnect::{self, SignInFailure, SignInStep};
use super::remember::{self, Keep};
use super::vpn::{self, Failure, Outcome, Plugin, Request, VpnField};
use super::{Error, clean, ssid_text};
use crate::i18n::Text;

/// Where NetworkManager looks for an agent on its connection: a fixed path.
pub(super) const PATH: &str = "/org/freedesktop/NetworkManager/SecretAgent";
/// The name the agent registers with.
pub(super) const IDENTIFIER: &str = "io.github.mowi12.SwayThings";

/// The setting with a Wi-Fi network's password.
const WIRELESS_SECURITY: &str = "802-11-wireless-security";
/// The setting with an 802.1X network's secrets.
const EAP: &str = "802-1x";
/// The setting with a VPN's secrets.
const VPN: &str = "vpn";
/// `NM_SECRET_AGENT_CAPABILITY_VPN_HINTS`: the agent passes NetworkManager's hints on to the VPN
/// plugins' auth dialogs.
pub(super) const VPN_HINTS: u32 = 0x1;
/// `NM_SECRET_AGENT_GET_SECRETS_FLAG_ALLOW_INTERACTION`: the agent may ask the user.
const ALLOW_INTERACTION: u32 = 0x1;
/// `NM_SECRET_AGENT_GET_SECRETS_FLAG_REQUEST_NEW`: the password NetworkManager has failed.
const REQUEST_NEW: u32 = 0x2;

/// The settings of a connection, as NetworkManager sends them.
pub(super) type Settings = HashMap<String, HashMap<String, OwnedVariant>>;

/// What a [`SecretPrompt`] asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Secret {
    /// The password of a WPA or WPA2 Personal network.
    Personal,
    /// The password of a WPA3 Personal (SAE) network, which may be of any length.
    Wpa3Personal,
    /// The password of the user's account on an 802.1X network (PEAP, TTLS).
    Account,
    /// The password of the private key of the user's certificate on an 802.1X network (TLS).
    KeyPassword,
}

impl Secret {
    /// The setting and the key NetworkManager wants the answer under.
    fn key(self) -> (&'static str, &'static str) {
        match self {
            Self::Personal | Self::Wpa3Personal => (WIRELESS_SECURITY, "psk"),
            Self::Account => (EAP, "password"),
            Self::KeyPassword => (EAP, "private-key-password"),
        }
    }
}

/// A question from NetworkManager: the password of a Wi-Fi network.
#[derive(Debug)]
pub struct SecretPrompt {
    /// The path of the saved connection it is for.
    pub connection: String,
    /// The network's name (its SSID as text, else the connection's name). Untrusted: show it as
    /// plain text only.
    pub network: String,
    /// The SSID, to tell apart networks with the same name.
    pub ssid: Vec<u8>,
    /// Whether the password NetworkManager had was wrong (or there was none to try).
    pub retry: bool,
    /// What it asks for.
    pub secret: Secret,
    /// Where the answer goes.
    reply: Sender<String>,
}

impl SecretPrompt {
    /// Answers with `password`. Dropping the prompt cancels the question, and NetworkManager
    /// gives up connecting.
    pub fn answer(self, password: String) {
        // NetworkManager may have stopped waiting; then nobody does.
        crate::channel::offer(&self.reply, password);
    }
}

/// A question from NetworkManager in a VPN plugin's words: the fields its auth dialog asks the
/// agent to show (external UI mode).
#[derive(Debug)]
pub struct VpnPrompt {
    /// The path of the saved connection it is for.
    pub connection: String,
    /// The connection's name. Untrusted: show it as plain text only.
    pub name: String,
    /// What the plugin tells the user, plain text; may be empty.
    pub description: String,
    /// Whether the secrets NetworkManager had failed.
    pub retry: bool,
    /// The fields to fill in, in the plugin's order.
    pub fields: Vec<VpnField>,
    /// The keys of the secrets NetworkManager keeps for the VPN.
    remembered: Vec<String>,
    /// Where the answer goes.
    reply: Sender<Vec<String>>,
}

impl VpnPrompt {
    /// Whether the answer of each of the [`fields`](Self::fields), in their order, may be
    /// remembered: not a later secret such as a one-time code.
    pub fn may_keep(&self) -> Vec<bool> {
        let mut may_keep = remember::MayKeep::default();
        self.fields
            .iter()
            .map(|field| may_keep.allows(field))
            .collect()
    }

    /// Whether NetworkManager keeps the answer of `field`.
    pub fn is_remembered(&self, field: &VpnField) -> bool {
        self.remembered.contains(&field.key)
    }

    /// What to keep of `values` (of the [`fields`](Self::fields), in their order) for the next
    /// sign-in ([`NetworkManager::remember_sign_in`]): those `chosen` (in the same order) are
    /// remembered, remembered ones not chosen are forgotten.
    ///
    /// [`NetworkManager::remember_sign_in`]: super::NetworkManager::remember_sign_in
    pub fn keep(&self, values: &[String], chosen: &[bool]) -> Keep {
        remember::choose(
            self.fields
                .iter()
                .zip(values)
                .zip(chosen)
                .map(|((field, value), chosen)| (field.key.clone(), value.clone(), *chosen)),
            &self.remembered,
        )
    }

    /// Answers with the `values` of the [`fields`](Self::fields), in their order. Dropping the
    /// prompt cancels the question, and NetworkManager gives up connecting.
    pub fn answer(self, values: Vec<String>) {
        // NetworkManager may have stopped waiting; then nobody does.
        crate::channel::offer(&self.reply, values);
    }
}

/// A sign-in to an OpenConnect VPN under way: the page shows its steps in one dialog until they
/// end, and answers each question. Dropping it cancels the sign-in.
#[derive(Debug)]
pub struct SignIn {
    /// The path of the saved connection it is for.
    pub connection: String,
    /// The connection's name. Untrusted: show it as plain text only.
    pub name: String,
    /// The keys of the answers of an earlier sign-in that are remembered.
    remembered: Vec<String>,
    /// The steps, until the sign-in ended.
    steps: Receiver<SignInStep>,
    /// Every answer given, remembered ones too, with its field.
    answered: Arc<Mutex<Vec<(VpnField, String)>>>,
    /// Where the answers go.
    answers: Sender<String>,
    /// Dropped with the sign-in, which tells the agent.
    _alive: Sender<()>,
}

impl SignIn {
    /// The next step; `None` once the sign-in ended (signed in, failed or canceled).
    pub async fn next(&self) -> Option<SignInStep> {
        self.steps.recv().await.ok()
    }

    /// The steps, to wait for without holding the sign-in; the channel ends with the sign-in.
    pub fn steps(&self) -> Receiver<SignInStep> {
        self.steps.clone()
    }

    /// What to keep of the sign-in for the next one ([`NetworkManager::remember_sign_in`]): the
    /// answers whose field's label `chosen` says to remember (the last choice for a field asked
    /// twice); remembered ones not chosen are forgotten.
    ///
    /// [`NetworkManager::remember_sign_in`]: super::NetworkManager::remember_sign_in
    pub fn keep(&self, chosen: &HashMap<String, bool>) -> Keep {
        let answered = lock(&self.answered);
        remember::choose(
            answered.iter().map(|(field, value)| {
                (
                    remember::form_key(&field.label),
                    value.clone(),
                    chosen.get(&field.label).copied().unwrap_or(false),
                )
            }),
            &self.remembered,
        )
    }

    /// Answers the field of the last [`SignInStep::Ask`].
    pub fn answer(&self, value: String) {
        crate::channel::offer(&self.answers, value);
    }
}

/// What the agent tells the page.
#[derive(Debug)]
pub enum AgentEvent {
    /// A password to ask for.
    Prompt(SecretPrompt),
    /// A VPN's fields to ask for.
    Vpn(VpnPrompt),
    /// A sign-in to an OpenConnect VPN.
    SignIn(SignIn),
    /// NetworkManager stopped waiting for the password of the connection at this path (it
    /// timed out or the connection was given up): close its dialog.
    Cancel(String),
}

/// A new channel for the agent's events.
pub(super) fn channel() -> (Sender<AgentEvent>, Receiver<AgentEvent>) {
    async_channel::unbounded()
}

/// The errors the agent answers NetworkManager with.
#[derive(Debug, zbus::DBusError)]
#[zbus(prefix = "org.freedesktop.NetworkManager.SecretAgent")]
enum AgentError {
    /// A zbus error.
    #[zbus(error)]
    ZBus(zbus::Error),
    /// The call doesn't come from NetworkManager.
    PermissionDenied(String),
    /// The user canceled the dialog, or the page went away.
    UserCanceled(String),
    /// Not a question this agent answers: another agent may.
    NoSecrets(String),
}

/// What the agent and the [`NetworkManager`](super::NetworkManager) handle share about VPNs.
#[derive(Debug, Default)]
pub(super) struct VpnState {
    /// Where the plugins' `.name` files are; `None` for where libnm looks.
    dirs: RwLock<Option<Vec<PathBuf>>>,
    /// The openconnect program instead of the installed one.
    openconnect: RwLock<Option<PathBuf>>,
    /// The nmcli program instead of the installed one.
    nmcli: RwLock<Option<PathBuf>>,
    /// Why the agent couldn't answer for a connection (by path): no auth dialog, no
    /// openconnect, a failed sign-in.
    failures: Mutex<HashMap<String, Error>>,
}

impl VpnState {
    /// Looks for the plugins in `dirs` instead.
    pub(super) fn use_dirs(&self, dirs: Vec<PathBuf>) {
        *self.dirs.write().unwrap_or_else(PoisonError::into_inner) = Some(dirs);
    }

    pub(super) fn dirs(&self) -> Vec<PathBuf> {
        self.dirs
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
            .unwrap_or_else(vpn::plugin_dirs)
    }

    /// Runs `program` instead of the installed openconnect.
    pub(super) fn use_openconnect(&self, program: PathBuf) {
        *self
            .openconnect
            .write()
            .unwrap_or_else(PoisonError::into_inner) = Some(program);
    }

    /// Runs `program` instead of the installed nmcli.
    pub(super) fn use_nmcli(&self, program: PathBuf) {
        *self.nmcli.write().unwrap_or_else(PoisonError::into_inner) = Some(program);
    }

    /// The nmcli to run, if there is one.
    pub(super) fn nmcli(&self) -> Option<PathBuf> {
        self.nmcli
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
            .or_else(super::new_vpn::find_nmcli)
    }

    fn openconnect(&self) -> Option<PathBuf> {
        self.openconnect
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
            .or_else(openconnect::find_program)
    }

    /// Why the agent couldn't answer for the connection at `path` since the last call, if it
    /// couldn't; forgets it.
    pub(super) fn take_failure(&self, path: &str) -> Option<Error> {
        lock(&self.failures).remove(path)
    }

    fn note_failure(&self, path: &str, error: Error) {
        lock(&self.failures).insert(path.to_owned(), error);
    }
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The D-Bus object.
pub(super) struct Agent {
    /// Where the prompts go.
    pub(super) events: Sender<AgentEvent>,
    /// What it shares with the handle about VPNs.
    pub(super) vpn: std::sync::Arc<VpnState>,
    /// The VPN questions under way, by connection path: a message stops one.
    pub(super) running: Mutex<HashMap<String, Sender<()>>>,
}

/// What the agent answers NetworkManager with.
type Reply = HashMap<String, HashMap<String, OwnedVariant>>;

impl Agent {
    /// The secrets of the VPN in `settings` at `path`: from our sign-in for OpenConnect, else
    /// from its plugin's auth dialog.
    async fn vpn_secrets(
        &self,
        settings: &Settings,
        path: &str,
        hints: Vec<String>,
        flags: u32,
    ) -> Result<Reply, AgentError> {
        let interactive = flags & ALLOW_INTERACTION != 0;
        let Some(request) = Request::of(settings, hints, interactive, flags & REQUEST_NEW != 0)
        else {
            return Err(no_secrets());
        };
        self.vpn.take_failure(path);
        let (stop, stopped) = async_channel::bounded::<()>(1);
        lock(&self.running).insert(path.to_owned(), stop.clone());
        let ask = async {
            if request.service == openconnect::SERVICE {
                self.sign_in(&request, path).await
            } else {
                self.plugin_secrets(&request, path).await
            }
        };
        let canceled = async {
            // A stop sent, or every sender gone: either ends the question.
            let (Ok(()) | Err(_)) = stopped.recv().await;
            Err(canceled())
        };
        let secrets = futures_lite::future::or(ask, canceled).await;
        {
            let mut running = lock(&self.running);
            if running.get(path).is_some_and(|s| s.same_channel(&stop)) {
                running.remove(path);
            }
        }
        let secrets: HashMap<String, String> = secrets?.into_iter().collect();
        let secrets =
            OwnedVariant::try_from(zbus::Variant::from(secrets)).map_err(AgentError::ZBus)?;
        Ok(HashMap::from([(
            VPN.to_owned(),
            HashMap::from([("secrets".to_owned(), secrets)]),
        )]))
    }

    /// The secrets of `request` from its plugin's auth dialog.
    async fn plugin_secrets(
        &self,
        request: &Request,
        path: &str,
    ) -> Result<Vec<(String, String)>, AgentError> {
        // The plugin directories are listed on the blocking pool.
        let (dirs, service) = (self.vpn.dirs(), request.service.clone());
        let plugin = blocking::unblock(move || vpn::find_plugin(&dirs, &service)).await;
        let Some((program, plugin)) = plugin
            .as_ref()
            .and_then(|plugin| plugin.auth_dialog.clone().map(|program| (program, plugin)))
        else {
            let name = plugin.map_or_else(|| vpn::short_name(&request.service), |p| p.name);
            self.vpn.note_failure(path, Error::NoAuthDialog(name));
            return Err(no_secrets());
        };
        self.ask_vpn(&program, plugin, request, path).await
    }

    /// The secrets of the OpenConnect VPN `request` from our own sign-in, whose steps the page
    /// shows.
    async fn sign_in(
        &self,
        request: &Request,
        path: &str,
    ) -> Result<Vec<(String, String)>, AgentError> {
        if !request.interactive {
            return Err(no_secrets());
        }
        let Some(program) = self
            .vpn
            .openconnect()
            .filter(|program| vpn::is_executable(program))
        else {
            self.vpn.note_failure(path, Error::NoOpenConnect);
            return Err(no_secrets());
        };
        let Some(args) = openconnect::arguments(&request.data) else {
            return Err(no_secrets());
        };
        let (steps, step_events) = async_channel::unbounded();
        let (answer, answers) = async_channel::bounded(1);
        let (alive, gone) = async_channel::bounded::<()>(1);
        let mut name = clean(&request.name);
        if name.is_empty() {
            "OpenConnect".clone_into(&mut name);
        }
        let known = remember::known_answers(&request.secrets);
        let answered = Arc::new(Mutex::new(Vec::new()));
        let sign_in = SignIn {
            connection: path.to_owned(),
            name,
            remembered: known
                .iter()
                .map(|(label, _)| remember::form_key(label))
                .collect(),
            steps: step_events,
            answered: Arc::clone(&answered),
            answers: answer,
            _alive: alive,
        };
        self.events
            .send(AgentEvent::SignIn(sign_in))
            .await
            .map_err(|_| canceled())?;
        let run = openconnect::sign_in(
            &program,
            (&args, &request.data),
            &steps,
            &answers,
            &known,
            &answered,
        );
        let dropped = async {
            // Nothing is ever sent: the receiver learns only that the sender went.
            let (Ok(()) | Err(_)) = gone.recv().await;
            Err(SignInFailure::Canceled)
        };
        let failure = match futures_lite::future::or(run, dropped).await {
            Ok(signed_in) => return Ok(signed_in.secrets.0),
            Err(SignInFailure::Canceled) => return Err(canceled()),
            Err(SignInFailure::Start) => Error::NoOpenConnect,
            Err(SignInFailure::Certificate) => Error::UntrustedCertificate,
            Err(SignInFailure::Failed(message)) => Error::SignIn(Text::data(message)),
        };
        self.vpn.note_failure(path, failure);
        Err(no_secrets())
    }

    /// Runs the auth dialog `program` of `plugin` for `request`, and asks the page for the fields
    /// it describes in external UI mode.
    async fn ask_vpn(
        &self,
        program: &Path,
        plugin: &Plugin,
        request: &Request,
        path: &str,
    ) -> Result<Vec<(String, String)>, AgentError> {
        let form = match vpn::run(program, plugin, request).await {
            Ok(Outcome::Secrets(secrets)) => return Ok(secrets),
            Ok(Outcome::Ask(form)) => form,
            Err(Failure::Canceled) => return Err(canceled()),
            Err(Failure::Start | Failure::Garbled) => return Err(no_secrets()),
        };
        let mut secrets = form.known;
        if form.fields.is_empty() {
            return Ok(secrets);
        }
        if !request.interactive {
            return Err(no_secrets());
        }
        let (reply, answer) = async_channel::bounded(1);
        let mut name = clean(&request.name);
        if name.is_empty() {
            name.clone_from(&plugin.name);
        }
        let keys: Vec<String> = form.fields.iter().map(|field| field.key.clone()).collect();
        let prompt = VpnPrompt {
            connection: path.to_owned(),
            name,
            description: form.description,
            retry: request.renew,
            fields: form.fields,
            remembered: remember::kept_keys(&request.data.iter().cloned().collect()),
            reply,
        };
        self.events
            .send(AgentEvent::Vpn(prompt))
            .await
            .map_err(|_| canceled())?;
        let values = answer.recv().await.map_err(|_| canceled())?;
        secrets.extend(keys.into_iter().zip(values));
        Ok(secrets)
    }

    /// Stops the VPN question about the connection at `path`, if one is under way.
    fn stop_vpn(&self, path: &str) {
        if let Some(stop) = lock(&self.running).remove(path) {
            crate::channel::offer(&stop, ());
        }
    }
}

/// What the agent asks for, read from the connection's settings: `None` if it doesn't ask.
#[derive(Debug, PartialEq, Eq)]
struct Question {
    network: String,
    ssid: Vec<u8>,
    secret: Secret,
}

/// The question about `settings` for the secrets of `setting`, or `None` if the agent leaves
/// it to others.
fn question(settings: &Settings, setting: &str, flags: u32) -> Option<Question> {
    if flags & ALLOW_INTERACTION == 0 {
        return None;
    }
    let text = |setting: &str, key: &str| {
        settings
            .get(setting)?
            .get(key)
            .and_then(|value| <&str>::try_from(value).ok())
    };
    let secret = match setting {
        WIRELESS_SECURITY => match text(WIRELESS_SECURITY, "key-mgmt")? {
            "wpa-psk" => Secret::Personal,
            "sae" => Secret::Wpa3Personal,
            _ => return None,
        },
        EAP => {
            let methods = settings
                .get(EAP)?
                .get("eap")
                .and_then(|value| <Vec<String>>::try_from(value.try_clone().ok()?).ok())?;
            match methods.first().map(String::as_str)? {
                "peap" | "ttls" => Secret::Account,
                "tls" => Secret::KeyPassword,
                _ => return None,
            }
        }
        _ => return None,
    };
    let ssid: Vec<u8> = settings
        .get("802-11-wireless")
        .and_then(|wireless| wireless.get("ssid"))
        .and_then(|value| value_bytes(value))
        .unwrap_or_default();
    let mut network = ssid_text(&ssid);
    if network.is_empty() {
        network = settings
            .get("connection")
            .and_then(|connection| connection.get("id"))
            .and_then(|value| <&str>::try_from(value).ok())
            .map(super::clean)
            .unwrap_or_default();
    }
    Some(Question {
        network,
        ssid,
        secret,
    })
}

/// The D-Bus interface, apart: zbus's macro reads every argument, and clippy counts that as
/// using the ones the agent ignores.
#[allow(
    clippy::used_underscore_binding,
    reason = "zbus's interface macro reads every argument, also those the agent ignores"
)]
mod dbus {
    use std::collections::HashMap;

    use zbus::message::Header;
    use zbus::{Connection, interface};
    use zbus::{ObjectPath, OwnedVariant};

    use super::{
        Agent, AgentError, AgentEvent, REQUEST_NEW, SecretPrompt, Settings, VPN, canceled, from_nm,
        no_secrets, question,
    };

    #[interface(name = "org.freedesktop.NetworkManager.SecretAgent")]
    impl Agent {
        #[allow(
            clippy::too_many_arguments,
            reason = "the five arguments of the D-Bus method, plus what zbus passes"
        )]
        async fn get_secrets(
            &self,
            connection: Settings,
            connection_path: ObjectPath<'_>,
            setting_name: String,
            hints: Vec<String>,
            flags: u32,
            #[zbus(header)] header: Header<'_>,
            #[zbus(connection)] bus: &Connection,
        ) -> Result<HashMap<String, HashMap<String, OwnedVariant>>, AgentError> {
            from_nm(&header, bus).await?;
            if setting_name == VPN {
                return self
                    .vpn_secrets(&connection, connection_path.as_str(), hints, flags)
                    .await;
            }
            let Some(question) = question(&connection, &setting_name, flags) else {
                return Err(no_secrets());
            };
            let (reply, answer) = async_channel::bounded(1);
            let prompt = SecretPrompt {
                connection: connection_path.to_string(),
                network: question.network,
                ssid: question.ssid,
                retry: flags & REQUEST_NEW != 0,
                secret: question.secret,
                reply,
            };
            self.events
                .send(AgentEvent::Prompt(prompt))
                .await
                .map_err(|_| canceled())?;
            let password = answer.recv().await.map_err(|_| canceled())?;
            let value =
                OwnedVariant::try_from(zbus::Variant::from(password)).map_err(AgentError::ZBus)?;
            let (setting, key) = question.secret.key();
            Ok(HashMap::from([(
                setting.to_owned(),
                HashMap::from([(key.to_owned(), value)]),
            )]))
        }

        async fn cancel_get_secrets(
            &self,
            connection_path: ObjectPath<'_>,
            _setting_name: String,
            #[zbus(header)] header: Header<'_>,
            #[zbus(connection)] bus: &Connection,
        ) -> Result<(), AgentError> {
            from_nm(&header, bus).await?;
            self.stop_vpn(connection_path.as_str());
            crate::channel::tell(
                &self.events,
                AgentEvent::Cancel(connection_path.to_string()),
            )
            .await;
            Ok(())
        }

        /// The Wi-Fi passwords the page gets are kept by NetworkManager (`psk-flags=0`); a VPN's
        /// secrets that its flags leave to the agent aren't kept: they are asked for again.
        async fn save_secrets(
            &self,
            _connection: Settings,
            _connection_path: ObjectPath<'_>,
            #[zbus(header)] header: Header<'_>,
            #[zbus(connection)] bus: &Connection,
        ) -> Result<(), AgentError> {
            from_nm(&header, bus).await
        }

        /// The agent keeps no passwords: nothing to delete.
        async fn delete_secrets(
            &self,
            _connection: Settings,
            _connection_path: ObjectPath<'_>,
            #[zbus(header)] header: Header<'_>,
            #[zbus(connection)] bus: &Connection,
        ) -> Result<(), AgentError> {
            from_nm(&header, bus).await
        }
    }
}

/// Fails unless the call comes from the program that owns NetworkManager's name.
async fn from_nm(header: &Header<'_>, connection: &Connection) -> Result<(), AgentError> {
    let sender = header.sender().ok_or_else(denied)?;
    let owner = crate::dbus::owner(connection, SERVICE)
        .await
        .map_err(|_| denied())?;
    if sender.as_str() == owner {
        Ok(())
    } else {
        Err(denied())
    }
}

fn denied() -> AgentError {
    AgentError::PermissionDenied("Only NetworkManager may ask".to_owned())
}

fn no_secrets() -> AgentError {
    AgentError::NoSecrets("No secrets".to_owned())
}

fn canceled() -> AgentError {
    AgentError::UserCanceled("Canceled".to_owned())
}

#[cfg(test)]
mod tests {
    use zbus::Variant;

    use super::*;

    fn settings(key_mgmt: &str, ssid: &[u8], id: &str) -> Settings {
        let value = |v: Variant<'_>| OwnedVariant::try_from(v).unwrap();
        HashMap::from([
            (
                "connection".to_owned(),
                HashMap::from([("id".to_owned(), value(Variant::from(id)))]),
            ),
            (
                "802-11-wireless".to_owned(),
                HashMap::from([("ssid".to_owned(), value(Variant::from(ssid.to_vec())))]),
            ),
            (
                WIRELESS_SECURITY.to_owned(),
                HashMap::from([("key-mgmt".to_owned(), value(Variant::from(key_mgmt)))]),
            ),
        ])
    }

    #[test]
    fn only_personal_passwords_are_asked_for() {
        let home = settings("wpa-psk", b"Home\n", "Home 1");
        assert_eq!(
            question(&home, WIRELESS_SECURITY, ALLOW_INTERACTION),
            Some(Question {
                network: "Home".to_owned(),
                ssid: b"Home\n".to_vec(),
                secret: Secret::Personal
            })
        );
        let sae = settings("sae", b"", "Hidden one");
        assert_eq!(
            question(&sae, WIRELESS_SECURITY, ALLOW_INTERACTION | REQUEST_NEW)
                .map(|q| (q.network, q.secret)),
            Some(("Hidden one".to_owned(), Secret::Wpa3Personal))
        );
        // Not allowed to ask, another setting, another kind of network.
        assert_eq!(question(&home, WIRELESS_SECURITY, 0), None);
        assert_eq!(question(&home, EAP, ALLOW_INTERACTION), None);
        let eap = settings("wpa-eap", b"Work", "Work");
        assert_eq!(question(&eap, WIRELESS_SECURITY, ALLOW_INTERACTION), None);
    }

    #[test]
    fn enterprise_passwords_are_asked_for_by_method() {
        let with_eap = |method: &str| {
            let mut work = settings("wpa-eap", b"eduroam", "eduroam");
            work.insert(
                EAP.to_owned(),
                HashMap::from([(
                    "eap".to_owned(),
                    OwnedVariant::try_from(Variant::from(vec![method])).unwrap(),
                )]),
            );
            question(&work, EAP, ALLOW_INTERACTION | REQUEST_NEW).map(|q| q.secret)
        };
        assert_eq!(with_eap("peap"), Some(Secret::Account));
        assert_eq!(with_eap("ttls"), Some(Secret::Account));
        assert_eq!(with_eap("tls"), Some(Secret::KeyPassword));
        assert_eq!(with_eap("fast"), None);
        assert_eq!(Secret::Account.key(), (EAP, "password"));
        assert_eq!(Secret::KeyPassword.key(), (EAP, "private-key-password"));
    }

    fn field(key: &str, label: &str, secret: bool) -> VpnField {
        VpnField {
            key: key.to_owned(),
            label: label.to_owned(),
            value: String::new(),
            secret,
            choices: Vec::new(),
        }
    }

    #[test]
    fn a_plugin_s_answers_are_kept_or_forgotten_as_chosen() {
        let (reply, _answer) = async_channel::bounded(1);
        let prompt = VpnPrompt {
            connection: String::new(),
            name: String::new(),
            description: String::new(),
            retry: false,
            fields: vec![
                field("username", "User name", false),
                field("password", "Password", true),
            ],
            remembered: vec!["password".to_owned()],
            reply,
        };
        assert_eq!(
            prompt.keep(&["ada".to_owned(), "secret".to_owned()], &[true, false]),
            Keep {
                remember: vec![("username".to_owned(), "ada".to_owned())],
                forget: vec!["password".to_owned()],
            }
        );
    }

    #[test]
    fn a_sign_in_s_answers_are_kept_or_forgotten_by_their_label() {
        let (_steps, steps) = async_channel::unbounded();
        let (answers, _answered) = async_channel::bounded(1);
        let (alive, _gone) = async_channel::bounded(1);
        let sign_in = SignIn {
            connection: String::new(),
            name: String::new(),
            remembered: vec![remember::form_key("Password")],
            steps,
            answered: Arc::new(Mutex::new(vec![
                (field("username", "User name", false), "ada".to_owned()),
                (field("password", "Password", true), "secret".to_owned()),
            ])),
            answers,
            _alive: alive,
        };
        let chosen = HashMap::from([("User name".to_owned(), true)]);
        assert_eq!(
            sign_in.keep(&chosen),
            Keep {
                remember: vec![(remember::form_key("User name"), "ada".to_owned())],
                forget: vec![remember::form_key("Password")],
            }
        );
    }

    #[test]
    fn a_dropped_prompt_cancels_and_an_answer_arrives() {
        let (reply, answer) = async_channel::bounded(1);
        let prompt = SecretPrompt {
            connection: String::new(),
            network: String::new(),
            ssid: Vec::new(),
            retry: false,
            secret: Secret::Personal,
            reply,
        };
        prompt.answer("secret".to_owned());
        assert_eq!(answer.try_recv(), Ok("secret".to_owned()));

        let (reply, answer) = async_channel::bounded::<String>(1);
        drop(SecretPrompt {
            connection: String::new(),
            network: String::new(),
            ssid: Vec::new(),
            retry: true,
            secret: Secret::Personal,
            reply,
        });
        assert!(answer.is_closed());
    }
}
