// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! WPA Enterprise (802.1X) networks: what the page asks for, checked, and the `802-1x` setting
//! NetworkManager gets for it.

use std::collections::HashMap;
use std::fmt;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};

use zbus::Variant;

use super::Hidden;
use crate::i18n::Text;
use crate::msg;

/// How the network checks who the user is (`802-1x.eap`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Method {
    /// Protected EAP: a user name and password in a TLS tunnel; the usual one, also for eduroam.
    #[default]
    Peap,
    /// Tunneled TLS: as PEAP, with `MSCHAPv2` or PAP inside.
    Ttls,
    /// TLS: a certificate and key of the user's own instead of a password.
    Tls,
}

impl Method {
    /// Every method, in the order the page offers them.
    pub const ALL: [Self; 3] = [Self::Peap, Self::Ttls, Self::Tls];

    /// NetworkManager's name of it.
    fn eap(self) -> &'static str {
        match self {
            Self::Peap => "peap",
            Self::Ttls => "ttls",
            Self::Tls => "tls",
        }
    }

    /// Whether it signs in with a password, not a certificate of the user's own.
    pub fn uses_password(self) -> bool {
        self != Self::Tls
    }
}

/// How a password goes inside the tunnel of PEAP or TTLS (`802-1x.phase2-auth`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Inner {
    /// `MSCHAPv2`, the usual one.
    #[default]
    Mschapv2,
    /// PAP: the password in plain text, inside the tunnel.
    Pap,
}

impl Inner {
    /// Both, in the order the page offers them.
    pub const ALL: [Self; 2] = [Self::Mschapv2, Self::Pap];

    /// NetworkManager's name of it.
    fn phase2(self) -> &'static str {
        match self {
            Self::Mschapv2 => "mschapv2",
            Self::Pap => "pap",
        }
    }
}

/// How the network's server is checked before the password goes to it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ServerCheck {
    /// Against the system's CA certificates; `domain` says which server's certificate it must be,
    /// else any server with a certificate from a public CA would do.
    System {
        /// The end of the server's name, like `example.org`.
        domain: String,
    },
    /// Against the CA certificate in the file `ca`, and against `domain` if it isn't empty.
    File {
        /// The CA certificate.
        ca: PathBuf,
        /// The end of the server's name, or empty.
        domain: String,
    },
    /// Not at all: any server gets the password.
    None,
}

impl Default for ServerCheck {
    fn default() -> Self {
        Self::System {
            domain: String::new(),
        }
    }
}

/// What the page asks for to connect to an 802.1X network.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Enterprise {
    /// How the network checks the user.
    pub method: Method,
    /// The user name.
    pub identity: String,
    /// The user name sent before the tunnel is up, or empty.
    pub anonymous_identity: String,
    /// How the password goes inside the tunnel (PEAP, TTLS).
    pub inner: Inner,
    /// The password (PEAP, TTLS).
    pub password: Hidden<String>,
    /// The user's certificate (TLS).
    pub client_cert: Option<PathBuf>,
    /// The private key of the user's certificate (TLS).
    pub private_key: Option<PathBuf>,
    /// The password of the private key (TLS), or empty.
    pub key_password: Hidden<String>,
    /// How the server is checked.
    pub server: ServerCheck,
}

/// A field of the 802.1X form, for [`Enterprise::check`] to say where an error is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Field {
    /// The user name.
    Identity,
    /// The password.
    Password,
    /// The user's certificate.
    ClientCert,
    /// The private key.
    PrivateKey,
    /// The CA certificate.
    CaCert,
    /// The domain.
    Domain,
}

/// What is wrong with a field of the 802.1X form.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FieldError {
    /// No user name.
    NoIdentity,
    /// No password.
    NoPassword,
    /// No file chosen.
    NoFile,
    /// A file not given as a full path.
    NotAbsolute,
    /// No domain, with the system's certificates.
    NoDomain,
    /// A domain that isn't one.
    BadDomain(String),
}

impl FieldError {
    /// What it says, to show at the field.
    pub fn text(&self) -> Text {
        match self {
            Self::NoIdentity => msg!("The user name is empty").into(),
            Self::NoPassword => msg!("The password is empty").into(),
            Self::NoFile => msg!("Choose a file").into(),
            Self::NotAbsolute => msg!("Choose the file again").into(),
            Self::NoDomain => {
                msg!("Enter the domain of the network's server, like example.org").into()
            }
            Self::BadDomain(value) => {
                Text::new(msg!("“{value}” isn't a domain like example.org")).arg("value", value)
            }
        }
    }
}

impl fmt::Display for FieldError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.text().english())
    }
}

impl std::error::Error for FieldError {}

impl Enterprise {
    /// Checks every field the method uses, as [`NetworkManager::connect_enterprise`] does before
    /// connecting.
    ///
    /// # Errors
    ///
    /// The first field that is wrong, and what is wrong with it.
    ///
    /// [`NetworkManager::connect_enterprise`]: super::NetworkManager::connect_enterprise
    pub fn check(&self) -> Result<(), (Field, FieldError)> {
        if self.identity.trim().is_empty() {
            return Err((Field::Identity, FieldError::NoIdentity));
        }
        if self.method.uses_password() {
            if self.password.is_empty() {
                return Err((Field::Password, FieldError::NoPassword));
            }
        } else {
            check_file(self.client_cert.as_deref()).map_err(|e| (Field::ClientCert, e))?;
            check_file(self.private_key.as_deref()).map_err(|e| (Field::PrivateKey, e))?;
        }
        match &self.server {
            ServerCheck::System { domain } => {
                if domain.trim().is_empty() {
                    return Err((Field::Domain, FieldError::NoDomain));
                }
                check_domain(domain).map_err(|e| (Field::Domain, e))?;
            }
            ServerCheck::File { ca, domain } => {
                check_file(Some(ca)).map_err(|e| (Field::CaCert, e))?;
                if !domain.trim().is_empty() {
                    check_domain(domain).map_err(|e| (Field::Domain, e))?;
                }
            }
            ServerCheck::None => {}
        }
        Ok(())
    }

    /// The `802-1x` setting for it, checked already: the secrets kept by NetworkManager (flags
    /// 0), files as `file://` paths.
    pub(super) fn setting(&self) -> HashMap<&'static str, Variant<'static>> {
        let mut setting = HashMap::from([
            ("eap", Variant::from(vec![self.method.eap()])),
            ("identity", Variant::from(self.identity.trim().to_owned())),
        ]);
        let anonymous = self.anonymous_identity.trim();
        if !anonymous.is_empty() {
            setting.insert("anonymous-identity", Variant::from(anonymous.to_owned()));
        }
        if self.method.uses_password() {
            setting.insert("phase2-auth", Variant::from(self.inner.phase2()));
            setting.insert("password", Variant::from(self.password.0.clone()));
            setting.insert("password-flags", Variant::from(0u32));
        } else {
            if let Some(cert) = &self.client_cert {
                setting.insert("client-cert", Variant::from(file_scheme(cert)));
            }
            if let Some(key) = &self.private_key {
                setting.insert("private-key", Variant::from(file_scheme(key)));
            }
            setting.insert(
                "private-key-password",
                Variant::from(self.key_password.0.clone()),
            );
            setting.insert("private-key-password-flags", Variant::from(0u32));
        }
        match &self.server {
            ServerCheck::System { domain } => {
                setting.insert("system-ca-certs", Variant::from(true));
                setting.insert(
                    "domain-suffix-match",
                    Variant::from(domain.trim().to_owned()),
                );
            }
            ServerCheck::File { ca, domain } => {
                setting.insert("ca-cert", Variant::from(file_scheme(ca)));
                if !domain.trim().is_empty() {
                    setting.insert(
                        "domain-suffix-match",
                        Variant::from(domain.trim().to_owned()),
                    );
                }
            }
            ServerCheck::None => {}
        }
        setting
    }
}

/// Checks that a file is chosen and given as a full path, as NetworkManager wants it.
fn check_file(path: Option<&Path>) -> Result<(), FieldError> {
    match path {
        None => Err(FieldError::NoFile),
        Some(path) if path.as_os_str().is_empty() => Err(FieldError::NoFile),
        Some(path) if !path.is_absolute() => Err(FieldError::NotAbsolute),
        Some(_) => Ok(()),
    }
}

/// Checks `domain`: labels of letters, digits and hyphens, with dots between them.
///
/// # Errors
///
/// [`FieldError::BadDomain`].
pub fn check_domain(domain: &str) -> Result<(), FieldError> {
    let domain = domain.trim();
    let label = |label: &str| {
        !label.is_empty()
            && label.len() <= 63
            && !label.starts_with('-')
            && !label.ends_with('-')
            && label.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
    };
    if domain.len() <= 253 && domain.split('.').all(label) {
        Ok(())
    } else {
        Err(FieldError::BadDomain(domain.to_owned()))
    }
}

/// A file for NetworkManager's certificate properties: `file://` and the path, ending in NUL.
fn file_scheme(path: &Path) -> Vec<u8> {
    let mut bytes = b"file://".to_vec();
    bytes.extend_from_slice(path.as_os_str().as_bytes());
    bytes.push(0);
    bytes
}

#[cfg(test)]
mod tests;
