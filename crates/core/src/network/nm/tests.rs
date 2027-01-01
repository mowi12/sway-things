// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

use zbus::Array;
use zbus::wire::StructureBuilder;

use super::*;
use crate::network::{ConnectionKind, Connectivity, DeviceState, IpConfig};

fn value(value: impl Into<Variant<'static>>) -> OwnedVariant {
    OwnedVariant::try_from(value.into()).unwrap()
}

fn path(path: &str) -> OwnedObjectPath {
    OwnedObjectPath::try_from(path).unwrap()
}

fn object_path_value(p: &str) -> OwnedVariant {
    value(ObjectPath::try_from(p.to_owned()).unwrap())
}

fn paths_value(paths: &[&str]) -> OwnedVariant {
    let paths: Vec<ObjectPath<'static>> = paths
        .iter()
        .map(|p| ObjectPath::try_from((*p).to_owned()).unwrap())
        .collect();
    value(Array::from(paths))
}

fn props(entries: Vec<(&str, OwnedVariant)>) -> Properties {
    entries
        .into_iter()
        .map(|(k, v)| (k.to_owned(), v))
        .collect()
}

fn wifi_settings_of(id: &str, ssid: &[u8]) -> Settings {
    HashMap::from([
        (
            "connection".to_owned(),
            props(vec![
                ("id", value(id.to_owned())),
                ("uuid", value("u-1")),
                ("type", value("802-11-wireless")),
            ]),
        ),
        (
            "802-11-wireless".to_owned(),
            props(vec![("ssid", value(ssid.to_vec()))]),
        ),
        (
            "802-11-wireless-security".to_owned(),
            props(vec![("key-mgmt", value("wpa-psk"))]),
        ),
    ])
}

#[test]
#[allow(
    clippy::too_many_lines,
    reason = "one snapshot with every kind of object"
)]
fn the_snapshot_has_devices_networks_and_connections() {
    let reason = StructureBuilder::new()
        .add_field(100u32)
        .add_field(0u32)
        .build()
        .unwrap();
    let wifi = HashMap::from([
        (
            DEVICE.to_owned(),
            props(vec![
                ("Interface", value("wlan0")),
                ("DeviceType", value(2u32)),
                ("State", value(100u32)),
                ("StateReason", value(reason)),
                ("Managed", value(true)),
                ("ActiveConnection", object_path_value("/active/0")),
                ("Ip4Config", object_path_value("/ip4/1")),
                ("Ip6Config", object_path_value("/")),
                ("AvailableConnections", paths_value(&["/settings/1"])),
            ]),
        ),
        (
            WIRELESS.to_owned(),
            props(vec![
                ("HwAddress", value("11:22:33:44:55:66")),
                ("Bitrate", value(866_000u32)),
                ("AccessPoints", paths_value(&["/ap/1", "/ap/2"])),
                ("ActiveAccessPoint", object_path_value("/ap/1")),
            ]),
        ),
    ]);
    let ethernet = HashMap::from([
        (
            DEVICE.to_owned(),
            props(vec![
                ("Interface", value("enp3s0")),
                ("DeviceType", value(1u32)),
                ("State", value(20u32)),
                ("Managed", value(true)),
                ("ActiveConnection", object_path_value("/")),
            ]),
        ),
        (
            WIRED.to_owned(),
            props(vec![("Speed", value(0u32)), ("Carrier", value(false))]),
        ),
    ]);
    let ap = |ssid: &str, strength: u8, rsn: u32| {
        HashMap::from([(
            ACCESS_POINT.to_owned(),
            props(vec![
                ("Ssid", value(ssid.as_bytes().to_vec())),
                ("Strength", value(strength)),
                ("Flags", value(u32::from(rsn != 0))),
                ("WpaFlags", value(0u32)),
                ("RsnFlags", value(rsn)),
                ("Frequency", value(5180u32)),
            ]),
        )])
    };
    let address = |a: &str, prefix: u32| {
        HashMap::from([
            ("address".to_owned(), Variant::from(a.to_owned())),
            ("prefix".to_owned(), Variant::from(prefix)),
        ])
    };
    let ip4 = HashMap::from([(
        IP4.to_owned(),
        props(vec![
            ("AddressData", value(vec![address("192.168.1.20", 24)])),
            ("Gateway", value("192.168.1.1")),
            // 9.9.9.9 and 1.1.1.1 in network byte order.
            (
                "Nameservers",
                value(vec![
                    u32::from_ne_bytes([9, 9, 9, 9]),
                    u32::from_ne_bytes([1, 1, 1, 1]),
                ]),
            ),
        ]),
    )]);
    let active = HashMap::from([(
        ACTIVE.to_owned(),
        props(vec![
            ("Connection", object_path_value("/settings/1")),
            ("State", value(2u32)),
            ("Devices", paths_value(&["/dev/1"])),
        ]),
    )]);
    let objects: Objects = HashMap::from([
        (path("/dev/1"), wifi),
        (path("/dev/2"), ethernet),
        (path("/ap/1"), ap("Home", 80, 0x188)),
        (path("/ap/2"), ap("Cafe\u{7}", 20, 0)),
        (path("/ip4/1"), ip4),
        (path("/active/0"), active),
    ]);
    let manager = props(vec![
        ("WirelessEnabled", value(true)),
        ("WirelessHardwareEnabled", value(true)),
        ("NetworkingEnabled", value(true)),
        ("Connectivity", value(2u32)),
    ]);
    let settings = HashMap::from([
        ("/settings/1".to_owned(), wifi_settings_of("Home", b"Home")),
        (
            "/settings/2".to_owned(),
            HashMap::from([
                (
                    "connection".to_owned(),
                    props(vec![("id", value("Work VPN")), ("type", value("vpn"))]),
                ),
                (
                    "vpn".to_owned(),
                    props(vec![(
                        "service-type",
                        value("org.freedesktop.NetworkManager.openvpn"),
                    )]),
                ),
            ]),
        ),
    ]);
    let snapshot = snapshot(&manager, &objects, &settings);

    assert!(snapshot.wifi_enabled && snapshot.wifi_hardware_enabled);
    assert_eq!(snapshot.connectivity, Connectivity::Portal);
    let names: Vec<&str> = snapshot
        .devices
        .iter()
        .map(|d| d.interface.as_str())
        .collect();
    assert_eq!(names, ["enp3s0", "wlan0"]);
    let wlan = snapshot.device("/dev/1").unwrap();
    assert_eq!(wlan.state, DeviceState::Connected);
    assert_eq!(wlan.speed, Some(866));
    assert_eq!(wlan.hw_address, "11:22:33:44:55:66");
    assert_eq!(wlan.access_point.as_deref(), Some("/ap/1"));
    assert_eq!(
        wlan.ip4,
        Some(IpConfig {
            addresses: vec!["192.168.1.20/24".to_owned()],
            gateway: Some("192.168.1.1".to_owned()),
            dns: vec!["9.9.9.9".to_owned(), "1.1.1.1".to_owned()],
        })
    );
    assert_eq!(wlan.ip6, None);
    let wired = snapshot.device("/dev/2").unwrap();
    assert_eq!((wired.speed, wired.carrier), (None, false));
    assert_eq!(wired.active_connection, None);

    let networks = snapshot.networks("/dev/1");
    let names: Vec<&str> = networks.iter().map(|n| n.name.as_str()).collect();
    assert_eq!(names, ["Home", "Cafe"]);
    assert_eq!(networks[0].security, Security::Personal);
    assert!(networks[0].active.is_some());
    assert_eq!(networks[1].security, Security::Open);

    let vpns: Vec<&str> = snapshot.vpns().map(|c| c.name.as_str()).collect();
    assert_eq!(vpns, ["Work VPN"]);
    assert_eq!(
        snapshot.connection("/settings/1").map(|c| &c.kind),
        Some(&ConnectionKind::Wifi(b"Home".to_vec()))
    );
    assert!(snapshot.active_of("/settings/1").is_some());
}

#[test]
fn new_wifi_connections_keep_the_password_for_everyone() {
    let settings = wifi_settings(b"Home", Security::Personal, Some("password1"), false).unwrap();
    assert_eq!(
        settings["connection"]["type"],
        Variant::from("802-11-wireless")
    );
    assert_eq!(settings["connection"]["id"], Variant::from("Home"));
    assert!(!settings["connection"].contains_key("permissions"));
    assert_eq!(
        settings["802-11-wireless"]["ssid"],
        Variant::from(b"Home".to_vec())
    );
    assert!(!settings["802-11-wireless"].contains_key("hidden"));
    let security = &settings["802-11-wireless-security"];
    assert_eq!(security["key-mgmt"], Variant::from("wpa-psk"));
    assert_eq!(security["psk"], Variant::from("password1"));
    assert_eq!(security["psk-flags"], Variant::from(0u32));

    let hidden = wifi_settings(b"Lab", Security::Wpa3Personal, Some("x"), true).unwrap();
    assert_eq!(hidden["802-11-wireless"]["hidden"], Variant::from(true));
    assert_eq!(
        hidden["802-11-wireless-security"]["key-mgmt"],
        Variant::from("sae")
    );

    let open = wifi_settings(b"Cafe", Security::Open, None, false).unwrap();
    assert!(!open.contains_key("802-11-wireless-security"));
    let owe = wifi_settings(b"Cafe", Security::EnhancedOpen, None, false).unwrap();
    assert!(!owe["802-11-wireless-security"].contains_key("psk"));

    assert!(matches!(
        wifi_settings(b"Home", Security::Personal, Some("short"), false),
        Err(Error::Invalid(_))
    ));
    assert!(matches!(
        wifi_settings(b"Work", Security::Enterprise, None, false),
        Err(Error::Failed(_))
    ));
}

#[test]
fn errors_are_mapped() {
    assert!(matches!(
        method_error("org.freedesktop.DBus.Error.ServiceUnknown", ""),
        Error::Unavailable(_)
    ));
    assert_eq!(
        method_error(
            "org.freedesktop.NetworkManager.PermissionDenied",
            "Not\nauthorized"
        ),
        Error::Denied("Not authorized".to_owned())
    );
    assert_eq!(
        method_error("org.freedesktop.NetworkManager.UnknownConnection", ""),
        Error::Failed(Text::data("UnknownConnection"))
    );
}

#[test]
fn noisy_changes_are_not_relevant() {
    let names = |names: &[&str]| names.iter().map(|&n| n.to_owned()).collect::<Vec<_>>();
    assert!(!relevant_change(ACCESS_POINT, names(&["LastSeen"]).iter()));
    assert!(relevant_change(
        ACCESS_POINT,
        names(&["Strength", "LastSeen"]).iter()
    ));
    assert!(!relevant_change(STATISTICS, names(&["RxBytes"]).iter()));
    assert!(relevant_change(DEVICE, names(&["State"]).iter()));
}

/// A WireGuard connection with one peer, as the form makes it.
#[test]
fn an_enterprise_connection_is_only_for_the_user() {
    use crate::network::enterprise::{Enterprise, ServerCheck};
    let enterprise = Enterprise {
        identity: "jane".to_owned(),
        password: "secret".to_owned().into(),
        server: ServerCheck::None,
        ..Enterprise::default()
    };
    let settings = enterprise_settings(b"eduroam", &enterprise, "jane");
    let connection = &settings["connection"];
    assert_eq!(connection["id"], Variant::from("eduroam"));
    assert_eq!(connection["type"], Variant::from("802-11-wireless"));
    assert_eq!(
        connection["permissions"],
        Variant::from(vec!["user:jane:".to_owned()])
    );
    assert_eq!(
        settings["802-11-wireless-security"]["key-mgmt"],
        Variant::from("wpa-eap")
    );
    assert_eq!(settings["802-1x"]["password-flags"], Variant::from(0u32));
    // The Personal path refuses 802.1X: it has nothing to sign in with.
    assert!(wifi_settings(b"eduroam", Security::Enterprise, None, false).is_err());
}

fn office() -> WireGuard {
    WireGuard {
        name: " Office ".to_owned(),
        private_key: "yAnz5TF+lXXJte14tji3zlMNq+hd2rYUIgJBgB3fBmk="
            .to_owned()
            .into(),
        addresses: vec!["10.44.0.2/24".to_owned(), "fd00::2".to_owned()],
        dns: vec!["10.44.0.1".to_owned()],
        listen_port: None,
        mtu: Some(1420),
        peers: vec![wireguard::Peer {
            public_key: "xTIBA5rboUvnH4htodjb6e697QjLERt1NAB4mZqp8Dg=".to_owned(),
            endpoint: Some("vpn.example.org:51820".to_owned()),
            allowed_ips: vec!["0.0.0.0/0".to_owned(), "::/0".to_owned()],
            preshared_key: None,
            keepalive: Some(25),
        }],
    }
}

#[test]
fn a_wireguard_connection_has_the_settings_of_nms_importer() {
    let settings = wireguard_settings(&office(), "wg-office", "u-1");
    let connection = &settings["connection"];
    assert_eq!(connection["id"], Variant::from("Office"));
    assert_eq!(connection["type"], Variant::from("wireguard"));
    assert_eq!(connection["interface-name"], Variant::from("wg-office"));
    assert_eq!(connection["autoconnect"], Variant::from(false));
    assert!(!connection.contains_key("permissions"));
    let wg = &settings["wireguard"];
    assert_eq!(wg["private-key-flags"], Variant::from(0u32));
    assert_eq!(wg["mtu"], Variant::from(1420u32));
    assert!(!wg.contains_key("listen-port"));
    let peers =
        <Vec<HashMap<String, OwnedVariant>>>::try_from(value(wg["peers"].try_clone().unwrap()))
            .unwrap();
    assert_eq!(peers.len(), 1);
    assert_eq!(peers[0]["endpoint"], value("vpn.example.org:51820"));
    assert_eq!(peers[0]["persistent-keepalive"], value(25u32));
    assert!(!peers[0].contains_key("preshared-key"));
    assert_eq!(
        peers[0]["allowed-ips"],
        value(vec!["0.0.0.0/0".to_owned(), "::/0".to_owned()])
    );
    let ipv4 = &settings["ipv4"];
    assert_eq!(ipv4["method"], Variant::from("manual"));
    assert_eq!(
        ipv4["dns"],
        Variant::from(vec![u32::from_ne_bytes([10, 44, 0, 1])])
    );
    assert_eq!(ipv4["dns-search"], Variant::from(vec!["~".to_owned()]));
    let addresses = <Vec<HashMap<String, OwnedVariant>>>::try_from(value(
        ipv4["address-data"].try_clone().unwrap(),
    ))
    .unwrap();
    assert_eq!(addresses[0]["address"], value("10.44.0.2"));
    assert_eq!(addresses[0]["prefix"], value(24u32));
    let ipv6 = &settings["ipv6"];
    assert_eq!(ipv6["method"], Variant::from("manual"));
    assert!(!ipv6.contains_key("dns"), "no IPv6 server, no DNS on IPv6");
}

#[test]
fn a_family_without_addresses_is_disabled_and_search_domains_are_kept() {
    let mut wireguard = office();
    wireguard.addresses = vec!["10.44.0.2/24".to_owned()];
    wireguard.dns = vec!["10.44.0.1".to_owned(), "corp.example".to_owned()];
    wireguard.peers[0].preshared_key = Some(wireguard.private_key.clone());
    let settings = wireguard_settings(&wireguard, "wg-office", "u-1");
    assert_eq!(
        settings["ipv6"],
        HashMap::from([("method", Variant::from("disabled"))])
    );
    assert_eq!(
        settings["ipv4"]["dns-search"],
        Variant::from(vec!["corp.example".to_owned()])
    );
    let peers = <Vec<HashMap<String, OwnedVariant>>>::try_from(value(
        settings["wireguard"]["peers"].try_clone().unwrap(),
    ))
    .unwrap();
    assert_eq!(peers[0]["preshared-key-flags"], value(0u32));
}

#[test]
fn a_vpn_is_remembered_only_with_a_sign_in_that_is_kept() {
    let vpn = |data: &[(&str, &str)]| -> Settings {
        let data: HashMap<String, String> = data
            .iter()
            .map(|(key, value)| ((*key).to_owned(), (*value).to_owned()))
            .collect();
        HashMap::from([
            (
                "connection".to_owned(),
                props(vec![("id", value("Work")), ("type", value("vpn"))]),
            ),
            ("vpn".to_owned(), props(vec![("data", value(data))])),
        ])
    };
    assert!(super::snapshot::saved("/s/1", &vpn(&[("password-flags", "0")])).remembered);
    assert!(!super::snapshot::saved("/s/1", &vpn(&[("password-flags", "2")])).remembered);
    assert!(!super::snapshot::saved("/s/1", &vpn(&[])).remembered);
}

#[test]
fn ipv6_name_servers_are_read_from_their_bytes() {
    let mut quad9 = vec![0x26_u8, 0x20, 0, 0xfe];
    quad9.resize(15, 0);
    quad9.push(0xfe);
    let properties = props(vec![("Nameservers", value(vec![quad9, vec![1, 2, 3]]))]);
    assert_eq!(
        super::snapshot::ip_config(&properties, "org.freedesktop.NetworkManager.IP6Config").dns,
        ["2620:fe::fe"]
    );
}
