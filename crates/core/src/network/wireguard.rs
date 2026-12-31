// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! WireGuard connections: reading a `wg-quick` `.conf` file, checking what is typed into the
//! form, making keys, and naming the interface.
//!
//! A `.conf` file comes from whoever runs the server and is untrusted data: its values only go
//! into the form and from there, checked, into NetworkManager's settings. The `wg-quick` keys
//! that run commands (`PreUp`, `PostUp`, `PreDown`, `PostDown`) are never run, only listed.

use std::fmt;
use std::net::IpAddr;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;

use super::Hidden;
use crate::i18n::Text;
use crate::msg;

/// The length of a WireGuard key in bytes.
const KEY_BYTES: usize = 32;
/// The length of a key's base64 text.
const KEY_CHARS: usize = 44;
/// The longest interface name the kernel takes (`IFNAMSIZ` without the final zero).
pub const MAX_INTERFACE: usize = 15;
/// The allowed IPs of a peer that takes all traffic, as WireGuard's own tools suggest them.
pub const ALL_TRAFFIC: &str = "0.0.0.0/0, ::/0";

/// A WireGuard connection, as the form shows it and as it is saved.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct WireGuard {
    /// The connection's name.
    pub name: String,
    /// The private key, as base64.
    pub private_key: Hidden<String>,
    /// The addresses of the interface, each with an optional prefix (`10.0.0.2/24`).
    pub addresses: Vec<String>,
    /// The DNS servers, or search domains.
    pub dns: Vec<String>,
    /// The port to listen on; `None` picks one.
    pub listen_port: Option<u16>,
    /// The MTU; `None` leaves it to NetworkManager.
    pub mtu: Option<u32>,
    /// The peers: the form edits the first, the others stay as they were read.
    pub peers: Vec<Peer>,
}

/// A peer of a WireGuard connection: usually the server.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Peer {
    /// Its public key, as base64.
    pub public_key: String,
    /// Where it is (`host:port`); `None` if it connects to us.
    pub endpoint: Option<String>,
    /// The networks that go to it.
    pub allowed_ips: Vec<String>,
    /// A preshared key, as base64.
    pub preshared_key: Option<Hidden<String>>,
    /// Seconds between keepalive packets; `None` sends none.
    pub keepalive: Option<u16>,
}

/// A `.conf` file read into a [`WireGuard`], with what was left out.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Import {
    /// The connection, without a name (see [`suggested_name`]).
    pub wireguard: WireGuard,
    /// The keys that were ignored, as they are written in the file, each once.
    pub ignored: Vec<String>,
}

/// Why a file isn't a WireGuard `.conf` file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ParseError {
    /// It has no `[Interface]` section.
    NoInterface,
    /// The line, counted from 1, is outside a section.
    OutsideSection(usize),
    /// The line starts a section that WireGuard doesn't have.
    UnknownSection(usize),
    /// The line has no `=`.
    NoValue(usize),
    /// The line has nothing before its `=`.
    NoKey(usize),
    /// The line has a number that is out of range or not a number.
    BadNumber(usize),
}

impl ParseError {
    /// What is wrong, to show.
    pub fn text(&self) -> Text {
        match self {
            Self::NoInterface => {
                msg!("This isn't a WireGuard file. It has no [Interface] section.").into()
            }
            Self::OutsideSection(line) => {
                Text::new(msg!("Line {line} isn't in a section")).arg("line", line)
            }
            Self::UnknownSection(line) => {
                Text::new(msg!("Line {line} starts a section WireGuard doesn't know"))
                    .arg("line", line)
            }
            Self::NoValue(line) => Text::new(msg!("Line {line} has no “=”")).arg("line", line),
            Self::NoKey(line) => {
                Text::new(msg!("Line {line} has no key before “=”")).arg("line", line)
            }
            Self::BadNumber(line) => {
                Text::new(msg!("Line {line} has an invalid number")).arg("line", line)
            }
        }
    }
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.text().english())
    }
}

impl std::error::Error for ParseError {}

/// Reads the `wg-quick` `.conf` file `text`: an `[Interface]` section and any number of `[Peer]`
/// sections of `Key = Value` lines, keys in any case, `#` starting a comment. Lists (`Address`,
/// `DNS`, `AllowedIPs`) may be split over several lines. Unknown keys and the `wg-quick` ones
/// that NetworkManager has no use for are left out and listed in [`Import::ignored`]. The values
/// aren't checked here: the form checks them (see [`WireGuard::check`]), so a file with a wrong
/// key can still be fixed there.
///
/// # Errors
///
/// The [`ParseError`] of the first line that doesn't fit, or [`ParseError::NoInterface`].
pub fn parse(text: &str) -> Result<Import, ParseError> {
    #[derive(Clone, Copy, PartialEq, Eq)]
    enum Section {
        None,
        Interface,
        Peer,
    }

    let mut wireguard = WireGuard::default();
    let mut ignored: Vec<String> = Vec::new();
    let mut section = Section::None;
    let mut seen_interface = false;
    for (index, line) in text.lines().enumerate() {
        let number = index + 1;
        let line = line.split('#').next().unwrap_or_default().trim();
        if line.is_empty() {
            continue;
        }
        if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            section = match name.trim().to_ascii_lowercase().as_str() {
                "interface" => {
                    seen_interface = true;
                    Section::Interface
                }
                "peer" => {
                    wireguard.peers.push(Peer::default());
                    Section::Peer
                }
                _ => return Err(ParseError::UnknownSection(number)),
            };
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            return Err(ParseError::NoValue(number));
        };
        let (key, value) = (key.trim(), value.trim());
        if key.is_empty() {
            return Err(ParseError::NoKey(number));
        }
        let lower = key.to_ascii_lowercase();
        let known = match section {
            Section::None => return Err(ParseError::OutsideSection(number)),
            Section::Interface => interface_key(&mut wireguard, &lower, value, number)?,
            Section::Peer => match wireguard.peers.last_mut() {
                Some(peer) => peer_key(peer, &lower, value, number)?,
                None => false,
            },
        };
        if !known && !ignored.iter().any(|k| k.eq_ignore_ascii_case(key)) {
            ignored.push(key.to_owned());
        }
    }
    if !seen_interface {
        return Err(ParseError::NoInterface);
    }
    Ok(Import { wireguard, ignored })
}

/// Takes the `[Interface]` key `key` (in lower case) with `value` from line `number`; whether it
/// is one that is used.
fn interface_key(
    wireguard: &mut WireGuard,
    key: &str,
    value: &str,
    number: usize,
) -> Result<bool, ParseError> {
    match key {
        "privatekey" => value.clone_into(&mut wireguard.private_key.0),
        "address" => wireguard.addresses.extend(list(value)),
        "dns" => wireguard.dns.extend(list(value)),
        "listenport" => wireguard.listen_port = Some(parse_number(value, number)?),
        "mtu" => wireguard.mtu = Some(parse_number(value, number)?),
        _ => return Ok(false),
    }
    Ok(true)
}

/// Takes the `[Peer]` key `key` (in lower case) with `value` from line `number`; whether it is
/// one that is used.
fn peer_key(peer: &mut Peer, key: &str, value: &str, number: usize) -> Result<bool, ParseError> {
    match key {
        "publickey" => value.clone_into(&mut peer.public_key),
        "endpoint" => peer.endpoint = Some(value.to_owned()),
        "allowedips" => peer.allowed_ips.extend(list(value)),
        "presharedkey" => peer.preshared_key = Some(value.to_owned().into()),
        "persistentkeepalive" if value.eq_ignore_ascii_case("off") => peer.keepalive = None,
        "persistentkeepalive" => {
            peer.keepalive = Some(parse_number(value, number)?).filter(|seconds| *seconds > 0);
        }
        _ => return Ok(false),
    }
    Ok(true)
}

/// `value` as a number, or the error of line `number`.
fn parse_number<T: std::str::FromStr>(value: &str, number: usize) -> Result<T, ParseError> {
    value.parse().map_err(|_| ParseError::BadNumber(number))
}

/// The items of the list `text`, split at commas and white space.
pub fn list(text: &str) -> Vec<String> {
    text.split(|c: char| c == ',' || c.is_whitespace())
        .filter(|item| !item.is_empty())
        .map(ToOwned::to_owned)
        .collect()
}

/// A name for a connection imported from the file `file_name`: the name without `.conf`.
pub fn suggested_name(file_name: &str) -> String {
    let name = file_name.trim();
    let name = name
        .len()
        .checked_sub(".conf".len())
        .filter(|&cut| name.is_char_boundary(cut) && name[cut..].eq_ignore_ascii_case(".conf"))
        .map_or(name, |cut| &name[..cut]);
    crate::dbus::clean(name.trim())
}

/// What is wrong with a field of the form.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FieldError {
    /// The name is empty.
    EmptyName,
    /// A key is empty.
    EmptyKey,
    /// A key isn't 32 bytes of base64.
    BadKey,
    /// There is no address.
    NoAddress,
    /// The address isn't an IP address with an optional prefix.
    BadAddress(String),
    /// The DNS entry isn't an IP address or a domain.
    BadDns(String),
    /// The allowed IP isn't a network.
    BadAllowedIp(String),
    /// The endpoint isn't `host:port`.
    BadEndpoint,
    /// There is no peer.
    NoPeer,
}

impl FieldError {
    /// What is wrong, to show at the field.
    pub fn text(&self) -> Text {
        match self {
            Self::EmptyName => msg!("The name is empty").into(),
            Self::EmptyKey => msg!("The key is empty").into(),
            Self::BadKey => msg!("A key is 44 characters of base64 that end in “=”").into(),
            Self::NoAddress => msg!("The VPN needs at least one address").into(),
            Self::BadAddress(value) => {
                Text::new(msg!("“{value}” isn't an address like 10.0.0.2/24")).arg("value", value)
            }
            Self::BadDns(value) => {
                Text::new(msg!("“{value}” isn't an IP address or a domain")).arg("value", value)
            }
            Self::BadAllowedIp(value) => {
                Text::new(msg!("“{value}” isn't a network like 10.0.0.0/24")).arg("value", value)
            }
            Self::BadEndpoint => {
                msg!("The endpoint is a host and a port, like vpn.example.org:51820").into()
            }
            Self::NoPeer => msg!("The VPN needs a peer").into(),
        }
    }
}

impl fmt::Display for FieldError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.text().english())
    }
}

impl std::error::Error for FieldError {}

/// A field of the form, for [`WireGuard::check`] to say where an error is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Field {
    /// The name.
    Name,
    /// The private key.
    PrivateKey,
    /// The addresses.
    Addresses,
    /// The DNS servers.
    Dns,
    /// The public key of the peer (`index`).
    PublicKey(usize),
    /// The endpoint of the peer.
    Endpoint(usize),
    /// The allowed IPs of the peer.
    AllowedIps(usize),
    /// The preshared key of the peer.
    PresharedKey(usize),
}

impl WireGuard {
    /// The DNS servers that can't be used: NetworkManager takes those of an IP version only with an
    /// address of it.
    pub fn unused_dns(&self) -> Vec<&str> {
        let has = |v4: bool| {
            let mut addresses = self.addresses.iter().filter_map(|text| cidr(text));
            addresses.any(|(address, _)| address.is_ipv4() == v4)
        };
        self.dns
            .iter()
            .filter(|entry| {
                let server = entry.parse::<std::net::IpAddr>();
                server.is_ok_and(|server| !has(server.is_ipv4()))
            })
            .map(String::as_str)
            .collect()
    }

    /// Checks every field, as [`NetworkManager::add_wireguard`](super::NetworkManager) does
    /// before saving.
    ///
    /// # Errors
    ///
    /// The first field that is wrong, with why.
    pub fn check(&self) -> Result<(), (Field, FieldError)> {
        if self.name.trim().is_empty() {
            return Err((Field::Name, FieldError::EmptyName));
        }
        check_key(&self.private_key).map_err(|e| (Field::PrivateKey, e))?;
        check_addresses(&self.addresses).map_err(|e| (Field::Addresses, e))?;
        check_dns(&self.dns).map_err(|e| (Field::Dns, e))?;
        if self.peers.is_empty() {
            return Err((Field::PublicKey(0), FieldError::NoPeer));
        }
        for (index, peer) in self.peers.iter().enumerate() {
            check_key(&peer.public_key).map_err(|e| (Field::PublicKey(index), e))?;
            if let Some(endpoint) = &peer.endpoint {
                check_endpoint(endpoint).map_err(|e| (Field::Endpoint(index), e))?;
            }
            check_allowed_ips(&peer.allowed_ips).map_err(|e| (Field::AllowedIps(index), e))?;
            if let Some(key) = &peer.preshared_key {
                check_key(key).map_err(|e| (Field::PresharedKey(index), e))?;
            }
        }
        Ok(())
    }
}

/// Checks the base64 text `key`: 44 characters that decode to 32 bytes.
///
/// # Errors
///
/// [`FieldError::EmptyKey`] or [`FieldError::BadKey`].
pub fn check_key(key: &str) -> Result<(), FieldError> {
    decode_key(key).map(|_| ())
}

/// The bytes of the base64 text `key`.
fn decode_key(key: &str) -> Result<[u8; KEY_BYTES], FieldError> {
    let key = key.trim();
    if key.is_empty() {
        return Err(FieldError::EmptyKey);
    }
    if key.len() != KEY_CHARS {
        return Err(FieldError::BadKey);
    }
    let bytes = STANDARD.decode(key).map_err(|_| FieldError::BadKey)?;
    bytes.try_into().map_err(|_| FieldError::BadKey)
}

/// An IP address with an optional prefix, split: the address and the prefix, which defaults to
/// the whole address (32 or 128).
pub fn cidr(text: &str) -> Option<(IpAddr, u8)> {
    let (address, prefix) = match text.split_once('/') {
        Some((address, prefix)) => (address, Some(prefix)),
        None => (text, None),
    };
    let address: IpAddr = address.parse().ok()?;
    let max = if address.is_ipv4() { 32 } else { 128 };
    let prefix = match prefix {
        // Digits only: `u8::from_str` takes a `+`.
        Some(p) if !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()) => p.parse().ok()?,
        Some(_) => return None,
        None => max,
    };
    (prefix <= max).then_some((address, prefix))
}

/// Checks the addresses of the interface: at least one, each an IP address with an optional
/// prefix.
///
/// # Errors
///
/// [`FieldError::NoAddress`] or [`FieldError::BadAddress`] with the first wrong one.
pub fn check_addresses(addresses: &[String]) -> Result<(), FieldError> {
    if addresses.is_empty() {
        return Err(FieldError::NoAddress);
    }
    match addresses.iter().find(|a| cidr(a).is_none()) {
        Some(bad) => Err(FieldError::BadAddress(bad.clone())),
        None => Ok(()),
    }
}

/// Checks the allowed IPs of a peer: each a network with an optional prefix. None is fine: the
/// peer then gets no traffic.
///
/// # Errors
///
/// [`FieldError::BadAllowedIp`] with the first wrong one.
pub fn check_allowed_ips(allowed: &[String]) -> Result<(), FieldError> {
    match allowed.iter().find(|a| cidr(a).is_none()) {
        Some(bad) => Err(FieldError::BadAllowedIp(bad.clone())),
        None => Ok(()),
    }
}

/// Checks the DNS entries: each an IP address, or a search domain as `wg-quick` takes them.
///
/// # Errors
///
/// [`FieldError::BadDns`] with the first wrong one.
pub fn check_dns(dns: &[String]) -> Result<(), FieldError> {
    match dns
        .iter()
        .find(|d| d.parse::<IpAddr>().is_err() && !is_domain(d))
    {
        Some(bad) => Err(FieldError::BadDns(bad.clone())),
        None => Ok(()),
    }
}

/// Whether `text` is a host name or domain: labels of letters, digits and `-`, split by dots,
/// none empty, at most 253 bytes.
fn is_domain(text: &str) -> bool {
    let text = text.strip_suffix('.').unwrap_or(text);
    !text.is_empty()
        && text.len() <= 253
        && text.split('.').all(|label| {
            !label.is_empty()
                && label.len() <= 63
                && !label.starts_with('-')
                && !label.ends_with('-')
                && label
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-')
        })
}

/// Checks the endpoint `host:port`: a host name, an IPv4 address or an IPv6 address in brackets,
/// and a port from 1 to 65535.
///
/// # Errors
///
/// [`FieldError::BadEndpoint`].
pub fn check_endpoint(endpoint: &str) -> Result<(), FieldError> {
    let bad = || FieldError::BadEndpoint;
    let (host, port) = endpoint.trim().rsplit_once(':').ok_or_else(bad)?;
    let port: u16 = port
        .bytes()
        .all(|b| b.is_ascii_digit())
        .then(|| port.parse().ok())
        .flatten()
        .ok_or_else(bad)?;
    if port == 0 {
        return Err(bad());
    }
    let host_ok = match host.strip_prefix('[').and_then(|h| h.strip_suffix(']')) {
        Some(v6) => v6.parse::<std::net::Ipv6Addr>().is_ok(),
        None => host.parse::<std::net::Ipv4Addr>().is_ok() || is_domain(host),
    };
    if host_ok { Ok(()) } else { Err(bad()) }
}

/// Why no key could be made.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RandomError(pub String);

impl RandomError {
    /// What went wrong, to show.
    pub fn text(&self) -> Text {
        Text::new(msg!("Couldn't make a key: {error}")).arg("error", &self.0)
    }
}

/// A new private key from the OS's random bytes, clamped as `wg genkey` does, as base64.
///
/// # Errors
///
/// [`RandomError`] if the OS has no random bytes to give.
pub fn generate_private_key() -> Result<String, RandomError> {
    let mut bytes = [0u8; KEY_BYTES];
    getrandom::fill(&mut bytes).map_err(|error| RandomError(error.to_string()))?;
    Ok(STANDARD.encode(clamp(bytes)))
}

/// `bytes` made a Curve25519 private key as `wg genkey` makes it: the lowest three bits and the
/// highest bit cleared, the second highest set.
fn clamp(mut bytes: [u8; KEY_BYTES]) -> [u8; KEY_BYTES] {
    bytes[0] &= 0xf8;
    bytes[31] = (bytes[31] & 0x7f) | 0x40;
    bytes
}

/// The public key of the private key `private`, as base64, as `wg pubkey` gives it.
///
/// # Errors
///
/// As [`check_key`].
pub fn public_key(private: &str) -> Result<String, FieldError> {
    let private = decode_key(private)?;
    let public = x25519_dalek::x25519(private, x25519_dalek::X25519_BASEPOINT_BYTES);
    Ok(STANDARD.encode(public))
}

/// Where the traffic goes with the allowed IPs of a peer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Routing {
    /// Everything: both `0.0.0.0/0` and `::/0`.
    All,
    /// All IPv4 traffic (`0.0.0.0/0`), and the IPv6 networks listed, if any.
    AllIpv4,
    /// All IPv6 traffic (`::/0`), and the IPv4 networks listed, if any.
    AllIpv6,
    /// Only these networks.
    Only(Vec<String>),
    /// Nothing.
    Nothing,
}

impl Routing {
    /// Where the allowed IPs `allowed` send traffic. Entries that aren't networks are left out.
    pub fn of(allowed: &[String]) -> Self {
        let networks: Vec<(IpAddr, u8)> = allowed.iter().filter_map(|a| cidr(a)).collect();
        let v4 = networks.iter().any(|(a, p)| a.is_ipv4() && *p == 0);
        let v6 = networks.iter().any(|(a, p)| a.is_ipv6() && *p == 0);
        match (v4, v6) {
            (true, true) => Self::All,
            (true, false) => Self::AllIpv4,
            (false, true) => Self::AllIpv6,
            (false, false) if networks.is_empty() => Self::Nothing,
            (false, false) => Self::Only(
                allowed
                    .iter()
                    .filter(|a| cidr(a).is_some())
                    .cloned()
                    .collect(),
            ),
        }
    }

    /// What it means, to show under the allowed IPs.
    pub fn text(&self) -> Text {
        match self {
            Self::All => msg!("All traffic goes through this VPN").into(),
            Self::AllIpv4 => msg!("All IPv4 traffic goes through this VPN").into(),
            Self::AllIpv6 => msg!("All IPv6 traffic goes through this VPN").into(),
            Self::Only(networks) => Text::new(msg!("Only {networks} goes through this VPN"))
                .arg("networks", networks.join(", ")),
            Self::Nothing => msg!("No traffic goes through this VPN").into(),
        }
    }
}

/// The interface name for a connection called `name`: `wg-` and the name in lower case, with
/// every character but letters and digits made a `-`, cut to 15 bytes, and made different from
/// the names in `taken` by a number at the end.
pub fn interface_name(name: &str, taken: &[String]) -> String {
    let mut base = String::from("wg-");
    for c in name.chars().flat_map(char::to_lowercase) {
        if c.is_ascii_alphanumeric() {
            base.push(c);
        } else if !base.ends_with('-') {
            base.push('-');
        }
    }
    let base = base.trim_end_matches('-');
    let base = if base == "wg" { "wg0" } else { base };
    let free = |candidate: &str| !taken.iter().any(|t| t == candidate);
    let first = cut(base, MAX_INTERFACE);
    if free(first) {
        return first.to_owned();
    }
    // One of `taken.len() + 1` numbers is free.
    (2..=taken.len() + 2)
        .map(|n| {
            let suffix = format!("-{n}");
            let stem = cut(base, MAX_INTERFACE - suffix.len()).trim_end_matches('-');
            format!("{stem}{suffix}")
        })
        .find(|candidate| free(candidate))
        .unwrap_or_else(|| first.to_owned())
}

/// The first `max` bytes of the ASCII text `text`.
fn cut(text: &str, max: usize) -> &str {
    text.get(..max).unwrap_or(text)
}

#[cfg(test)]
mod tests;
