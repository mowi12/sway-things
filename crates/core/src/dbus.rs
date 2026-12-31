// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The way to every D-Bus service (BlueZ, NetworkManager, timedated, CUPS's helper, Avahi): where
//! it is ([`Endpoint`]), how long to wait for its answer ([`call`], [`call_patient`],
//! [`call_asking`]), reading properties, cleaning the names services report, and
//! recognizing a service that isn't running. Each backend maps D-Bus errors
//! to its own error type; the stand-ins of the tests share the private bus they run on.

use std::collections::HashMap;
use std::io;
use std::num::NonZeroUsize;
use std::sync::Arc;
use std::time::Duration;

use async_io::Timer;
use futures_lite::future;
use serde::Serialize;
use zbus::names::ErrorName;
use zbus::proxy::MethodFlags;
use zbus::{Connection, DBusError, DynamicType, MatchRule, Message, MessageStream, OwnedVariant};

/// Where a D-Bus service is: on the system bus (most), on the session bus, on a private bus with a
/// stand-in for it (tests), or nowhere.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum Endpoint {
    /// The system bus.
    #[default]
    System,
    /// The session bus.
    Session,
    /// The bus at this address, with a stand-in for the service on it (tests).
    Address(String),
    /// None: the service is treated as missing.
    Off,
}

impl Endpoint {
    /// A builder of a connection to the bus; `None` for [`Endpoint::Off`]. An address zbus can't
    /// read is an error of its `build`.
    pub fn builder(&self) -> Option<zbus::connection::Builder<'static>> {
        Some(match self {
            Self::System => zbus::connection::Builder::system(),
            Self::Session => zbus::connection::Builder::session(),
            Self::Address(address) => zbus::connection::Builder::address(address.as_str()),
            Self::Off => return None,
        })
    }

    /// A connection to the bus; `None` for [`Endpoint::Off`].
    ///
    /// # Errors
    ///
    /// The error of zbus if the bus can't be reached.
    pub async fn connect(&self) -> Option<zbus::Result<zbus::Connection>> {
        Some(self.builder()?.build().await)
    }
}

/// A connection to the session bus.
///
/// # Errors
///
/// The error of zbus without one.
pub(crate) async fn session() -> zbus::Result<Connection> {
    zbus::connection::Builder::session().build().await
}

/// A connection to the system bus.
///
/// # Errors
///
/// The error of zbus without one.
pub(crate) async fn system() -> zbus::Result<Connection> {
    zbus::connection::Builder::system().build().await
}

/// How long [`call`] waits for the answer. A service the bus has to start first needs a second or
/// two.
const LIMIT: Duration = Duration::from_secs(5);

/// What a call goes to: the bus name of a service, the path of an object and its interface.
pub(crate) type Target<'a> = (&'a str, &'a str, &'a str);

/// Calls `method` of `target`, for everything a service answers on its own. zbus waits for an
/// answer without a limit, so a service that hangs would keep the caller, and with it the save, a
/// page or the doctor.
///
/// # Errors
///
/// The error of zbus, or [`io::ErrorKind::TimedOut`] after [`LIMIT`].
pub(crate) async fn call<B>(
    connection: &Connection,
    target: Target<'_>,
    method: &str,
    body: &B,
) -> zbus::Result<Message>
where
    B: Serialize + DynamicType,
{
    future::or(call_patient(connection, target, method, body), async {
        Timer::after(LIMIT).await;
        Err(zbus::Error::InputOutput(Arc::new(io::Error::new(
            io::ErrorKind::TimedOut,
            "no answer",
        ))))
    })
    .await
}

/// [`call`] without a limit, for what may wait for the user or for another device: a password,
/// pairing, joining a network. Never where something else waits for it.
///
/// # Errors
///
/// The error of zbus.
pub(crate) async fn call_patient<B>(
    connection: &Connection,
    (service, path, interface): Target<'_>,
    method: &str,
    body: &B,
) -> zbus::Result<Message>
where
    B: Serialize + DynamicType,
{
    connection
        .call_method(Some(service), path, Some(interface), method, body)
        .await
}

/// [`call_patient`], and polkit may ask the user for a password.
///
/// # Errors
///
/// The error of zbus.
pub(crate) async fn call_asking<B, R>(
    connection: &Connection,
    (service, path, interface): Target<'_>,
    method: &str,
    body: &B,
) -> zbus::Result<R>
where
    B: Serialize + DynamicType,
    R: for<'d> zbus::wire::DynamicDeserialize<'d>,
{
    let reply = zbus::Proxy::new(connection, service, path, interface)
        .await?
        .call_with_flags(method, MethodFlags::ALLOW_INTERACTIVE_AUTH, body)
        .await?;
    reply.ok_or(zbus::Error::InvalidReply)
}

/// How many unread signals a subscription of [`signals`] keeps.
const SIGNALS: NonZeroUsize = NonZeroUsize::new(4096).unwrap();

/// The signals `rule` matches. zbus reads answers and signals from one socket and stops reading
/// while a subscription is full, which it is after 64 signals unless told otherwise. A page that
/// asks its service something would then wait for an answer behind them. This one keeps far more
/// than a service sends meanwhile (a building full of access points), and after that [`call`]
/// gives up, so the signals are read again.
///
/// # Errors
///
/// The error of zbus.
pub(crate) async fn signals(
    connection: &Connection,
    rule: MatchRule<'_>,
) -> zbus::Result<MessageStream> {
    MessageStream::for_match_rule(rule, connection, Some(SIGNALS)).await
}

/// Whether the name `name` has an owner on the bus; starts nothing.
///
/// # Errors
///
/// The error of zbus.
pub(crate) async fn has_owner(connection: &Connection, name: &str) -> zbus::Result<bool> {
    call(connection, BUS, "NameHasOwner", &(name,))
        .await?
        .body()
        .deserialize()
}

/// The unique name (`:1.42`) of the program that owns `name`; starts nothing.
///
/// # Errors
///
/// The error of zbus; [`is_gone`] knows the one for a name without an owner.
pub(crate) async fn owner(connection: &Connection, name: &str) -> zbus::Result<String> {
    call(connection, BUS, "GetNameOwner", &(name,))
        .await?
        .body()
        .deserialize()
}

/// The process that owns `name`; starts nothing.
///
/// # Errors
///
/// The error of zbus.
pub(crate) async fn process(connection: &Connection, name: &str) -> zbus::Result<u32> {
    call(connection, BUS, "GetConnectionUnixProcessID", &(name,))
        .await?
        .body()
        .deserialize()
}

/// The bus itself.
const BUS: Target<'static> = (
    "org.freedesktop.DBus",
    "/org/freedesktop/DBus",
    "org.freedesktop.DBus",
);

/// The properties of one interface of an object, by name.
pub(crate) type Properties = HashMap<String, OwnedVariant>;

/// `text` with control characters replaced by spaces and trimmed: names come from devices and
/// networks, and are only ever shown as plain text.
pub(crate) fn clean(text: &str) -> String {
    text.chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect::<String>()
        .trim()
        .to_owned()
}

/// The text property `name`, cleaned; `None` if missing or empty.
pub(crate) fn text(properties: &Properties, name: &str) -> Option<String> {
    let value = properties.get(name)?;
    let text = clean(<&str>::try_from(value).ok()?);
    (!text.is_empty()).then_some(text)
}

/// The number property `name`; 0 if missing.
pub(crate) fn number(properties: &Properties, name: &str) -> u32 {
    properties
        .get(name)
        .and_then(|value| u32::try_from(value).ok())
        .unwrap_or(0)
}

/// The boolean property `name`; false if missing.
pub(crate) fn flag(properties: &Properties, name: &str) -> bool {
    properties
        .get(name)
        .and_then(|value| bool::try_from(value).ok())
        .unwrap_or(false)
}

/// The name and the description (empty without one) of the D-Bus error a call was answered with;
/// `None` for another problem, such as a lost connection. zbus turns the standard errors into
/// [`zbus::Error::FDO`] and leaves only the others as [`zbus::Error::MethodError`], so code that
/// matches one of the two misses half of them.
pub(crate) fn answered(error: &zbus::Error) -> Option<(ErrorName<'_>, &str)> {
    match error {
        zbus::Error::MethodError(name, description, _) => {
            Some((name.as_ref(), description.as_deref().unwrap_or_default()))
        }
        zbus::Error::FDO(error) if !matches!(**error, zbus::fdo::Error::ZBus(_)) => Some((
            DBusError::name(&**error),
            DBusError::description(&**error).unwrap_or_default(),
        )),
        _ => None,
    }
}

/// Whether the D-Bus error `name` says the service isn't there: not running, or not installed.
pub(crate) fn is_gone(name: &str) -> bool {
    matches!(
        name,
        "org.freedesktop.DBus.Error.ServiceUnknown" | "org.freedesktop.DBus.Error.NameHasNoOwner"
    )
}

/// The last part of the D-Bus error `name`: `PermissionDenied` for
/// `org.freedesktop.NetworkManager.PermissionDenied`.
pub(crate) fn short_name(name: &str) -> &str {
    name.rsplit('.').next().unwrap_or(name)
}

/// A private session bus for the stand-ins of the tests: `dbus-daemon` with its socket in a
/// directory of its own, and a connection to it.
/// Drops the result of a signal a stand-in of the tests sends. One that can't be sent fails the
/// test that waits for it, which says more than the stand-in could.
#[cfg(any(test, feature = "test-support"))]
pub(crate) fn sent(result: zbus::Result<()>) {
    drop(result);
}

#[cfg(any(test, feature = "test-support"))]
pub(crate) struct TestBus {
    /// The directory of the socket; removed when dropped.
    pub(crate) dir: tempfile::TempDir,
    /// The address of the bus.
    pub(crate) address: String,
    /// The daemon, to stop when the stand-in goes.
    pub(crate) daemon: std::process::Child,
    /// A connection to the bus.
    pub(crate) connection: zbus::Connection,
}

#[cfg(any(test, feature = "test-support"))]
impl TestBus {
    /// A service `name` that hangs: it has the name and never answers. It goes when dropped.
    #[cfg(test)]
    pub(crate) async fn silent(&self, name: &'static str) -> zbus::Result<zbus::Connection> {
        // Nothing is served, so zbus answers nothing.
        zbus::connection::Builder::address(self.address.as_str())
            .name(name)
            .build()
            .await
    }

    /// Starts `dbus-daemon` on a socket in a new temporary directory and connects to it.
    pub(crate) async fn start() -> Result<Self, Box<dyn std::error::Error + Send + Sync>> {
        use std::io::{BufRead, BufReader};
        use std::process::{Command, Stdio};

        let dir = tempfile::tempdir()?;
        let socket = dir.path().join("bus");
        let mut daemon = Command::new("dbus-daemon")
            .arg("--session")
            .arg("--nofork")
            .arg("--nopidfile")
            .arg(format!("--address=unix:path={}", socket.display()))
            .arg("--print-address")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|error| format!("can't start dbus-daemon: {error}"))?;
        let mut address = String::new();
        if let Some(stdout) = daemon.stdout.take() {
            BufReader::new(stdout).read_line(&mut address)?;
        }
        let address = address.trim().to_owned();
        if address.is_empty() {
            crate::child::end(&mut daemon);
            return Err("dbus-daemon printed no address".into());
        }
        let connection = zbus::connection::Builder::address(address.as_str())
            .build()
            .await?;
        Ok(Self {
            dir,
            address,
            daemon,
            connection,
        })
    }
}

/// The error zbus makes of a reply with the error `name` and its `message`.
#[cfg(test)]
pub(crate) fn reply_error(name: &'static str, message: &str) -> zbus::Error {
    let call = zbus::Message::method_call("/", "Ping").build(&()).unwrap();
    let reply = zbus::Message::error(&call.header(), name).build(&(message,));
    zbus::Error::from(reply.unwrap())
}

#[cfg(test)]
mod tests {
    use std::pin::Pin;
    use std::task::Poll;

    use futures_lite::StreamExt;

    use super::*;

    /// Has more to say than zbus keeps before it answers.
    struct Chatty;

    #[zbus::interface(name = "org.example.Chatty")]
    impl Chatty {
        async fn ask(
            &self,
            #[zbus(signal_emitter)] emitter: zbus::object_server::SignalEmitter<'_>,
        ) -> u32 {
            for _ in 0..1000 {
                sent(Self::changed(&emitter).await);
            }
            7
        }

        #[zbus(signal)]
        async fn changed(emitter: &zbus::object_server::SignalEmitter<'_>) -> zbus::Result<()>;
    }

    #[test]
    fn an_answer_gets_past_the_signals_before_it() {
        async_io::block_on(async {
            let mut bus = TestBus::start().await.unwrap();
            let name = "org.example.Chatty";
            let service = zbus::connection::Builder::address(bus.address.as_str())
                .serve_at("/", Chatty)
                .name(name)
                .build()
                .await
                .unwrap();
            let rule = MatchRule::builder().interface(name).build().unwrap();
            let mut changes = signals(&bus.connection, rule).await.unwrap();
            let reply = call(&bus.connection, (name, "/", name), "Ask", &()).await;
            assert_eq!(reply.unwrap().body().deserialize::<u32>().unwrap(), 7);
            for _ in 0..1000 {
                changes.next().await.unwrap().unwrap();
            }
            drop(service);
            crate::child::end(&mut bus.daemon);
        });
    }

    type Asked<'a> = (&'static str, Pin<Box<dyn Future<Output = bool> + 'a>>);

    /// Every backend asked for what it shows, on the bus `at`; true if it says that it got no
    /// answer.
    fn everything_asked(at: &Endpoint) -> Vec<Asked<'_>> {
        use crate::{bluetooth, environment, network, notifications, power, region};

        vec![
            (
                "bluetooth",
                Box::pin(async {
                    let bluez = bluetooth::Bluez::at(at).await.unwrap();
                    bluez.snapshot().await.is_err()
                }),
            ),
            (
                "network",
                Box::pin(async {
                    let nm = network::NetworkManager::at(at).await.unwrap();
                    nm.snapshot().await.is_err()
                }),
            ),
            (
                "network version",
                Box::pin(async {
                    let nm = network::NetworkManager::at(at).await.unwrap();
                    nm.version().await.is_none()
                }),
            ),
            (
                "notifications",
                Box::pin(async {
                    let connection = at.connect().await.unwrap().unwrap();
                    let daemon = notifications::bus::Notifications::new(connection);
                    daemon.server().await.is_err()
                }),
            ),
            (
                "batteries",
                Box::pin(async {
                    let upower = power::Upower::connect(at).await.unwrap();
                    upower.batteries().await.is_err()
                }),
            ),
            (
                "lid",
                Box::pin(async { power::logind::lid_closed(at).await.is_none() }),
            ),
            (
                "clock",
                Box::pin(async {
                    let timedate = region::Timedate::connect(at).await.unwrap();
                    timedate.clock().await.is_err()
                }),
            ),
            (
                "locale",
                Box::pin(async {
                    let localed = region::localed::Localed::connect(at).await.unwrap();
                    localed.locale().await.is_err()
                }),
            ),
            (
                "location",
                Box::pin(async { region::geo::locate(at).await.is_err() }),
            ),
            (
                "portal",
                Box::pin(async {
                    let portal = environment::portals::appearance::Appearance::connect(at);
                    portal
                        .await
                        .unwrap()
                        .unwrap()
                        .color_scheme()
                        .await
                        .is_none()
                }),
            ),
        ]
    }

    /// Every backend asked for what it shows, with a service that hangs: none waits for longer
    /// than the limit, so a save, a page and the doctor go on.
    #[test]
    fn no_backend_waits_for_a_service_that_hangs() {
        async_io::block_on(async {
            let mut bus = TestBus::start().await.unwrap();
            let at = Endpoint::Address(bus.address.clone());
            let mut services = Vec::new();
            for name in [
                "org.bluez",
                "org.freedesktop.NetworkManager",
                "org.freedesktop.Notifications",
                "org.freedesktop.UPower",
                "org.freedesktop.login1",
                "org.freedesktop.locale1",
                "org.freedesktop.timedate1",
                "org.freedesktop.portal.Desktop",
                "org.freedesktop.GeoClue2",
            ] {
                services.push(bus.silent(name).await.unwrap());
            }
            let mut asked = everything_asked(&at);
            // The portal is asked twice, by its new and its old method.
            let mut limit = Timer::after(LIMIT * 3);
            future::poll_fn(|cx| {
                asked.retain_mut(|(what, asked)| match asked.as_mut().poll(cx) {
                    Poll::Ready(gave_up) => {
                        assert!(gave_up, "{what}");
                        false
                    }
                    Poll::Pending => true,
                });
                let waiting: Vec<&str> = asked.iter().map(|(what, _)| *what).collect();
                let late = Pin::new(&mut limit).poll(cx).is_ready();
                assert!(!late || waiting.is_empty(), "still waiting: {waiting:?}");
                if waiting.is_empty() {
                    Poll::Ready(())
                } else {
                    Poll::Pending
                }
            })
            .await;
            drop(asked);
            drop(services);
            crate::child::end(&mut bus.daemon);
        });
    }

    #[test]
    fn standard_and_other_errors_are_both_an_answer() {
        for name in [
            "org.freedesktop.DBus.Error.ServiceUnknown",
            "org.freedesktop.DBus.Error.AccessDenied",
            "org.freedesktop.DBus.Error.NoReply",
            "org.freedesktop.DBus.Error.UnknownObject",
            "org.freedesktop.DBus.Error.UnknownMethod",
            "org.freedesktop.DBus.Error.InteractiveAuthorizationRequired",
            "org.bluez.Error.Blocked",
        ] {
            let error = reply_error(name, "why");
            let (answered, message) = answered(&error).unwrap();
            assert_eq!((answered.as_str(), message), (name, "why"));
        }
        assert!(answered(&zbus::Error::InvalidReply).is_none());
    }
}
