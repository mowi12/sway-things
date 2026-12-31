// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

use super::*;

/// A key of 32 bytes, as base64.
const KEY: &str = "yAnz5TF+lXXJte14tji3zlMNq+hd2rYUIgJBgB3fBmk=";
/// Another one.
const PEER_KEY: &str = "xTIBA5rboUvnH4htodjb6e697QjLERt1NAB4mZqp8Dg=";

/// The bytes of the hexadecimal text `hex`, as base64.
fn base64_of_hex(hex: &str) -> String {
    let bytes: Vec<u8> = (0..hex.len())
        .step_by(2)
        .filter_map(|i| u8::from_str_radix(hex.get(i..i + 2)?, 16).ok())
        .collect();
    STANDARD.encode(bytes)
}

#[test]
fn a_whole_file_is_read() -> Result<(), ParseError> {
    let text = format!(
        "# from the server\n\
         [Interface]\n\
         PrivateKey = {KEY}\n\
         Address = 10.44.0.2/24, fd00::2/64\n\
         DNS = 10.44.0.1\n\
         ListenPort = 51820\n\
         MTU = 1420\n\
         \n\
         [Peer]\n\
         PublicKey = {PEER_KEY}\n\
         PresharedKey = {KEY}\n\
         Endpoint = vpn.example.org:51820\n\
         AllowedIPs = 10.44.0.0/24\n\
         AllowedIPs = 192.168.1.0/24 # the LAN\n\
         PersistentKeepalive = 25\n"
    );
    let import = parse(&text)?;
    assert_eq!(import.ignored, Vec::<String>::new());
    assert_eq!(
        import.wireguard,
        WireGuard {
            name: String::new(),
            private_key: KEY.to_owned().into(),
            addresses: vec!["10.44.0.2/24".to_owned(), "fd00::2/64".to_owned()],
            dns: vec!["10.44.0.1".to_owned()],
            listen_port: Some(51820),
            mtu: Some(1420),
            peers: vec![Peer {
                public_key: PEER_KEY.to_owned(),
                endpoint: Some("vpn.example.org:51820".to_owned()),
                allowed_ips: vec!["10.44.0.0/24".to_owned(), "192.168.1.0/24".to_owned()],
                preshared_key: Some(KEY.to_owned().into()),
                keepalive: Some(25),
            }],
        }
    );
    Ok(())
}

#[test]
fn keys_are_read_in_any_case_with_crlf_and_several_peers() -> Result<(), ParseError> {
    let text = format!(
        "[interface]\r\nprivatekey={KEY}\r\naddress=10.0.0.2\r\n\
         [PEER]\r\npublickey = {PEER_KEY}\r\nallowedips = 10.0.0.1/32\r\n\
         [Peer]\r\nPublicKey = {KEY}\r\nPersistentKeepalive = off\r\n\
         [Peer]\r\nPublicKey = {PEER_KEY}\r\nPersistentKeepalive = 0\r\n"
    );
    let import = parse(&text)?;
    assert_eq!(import.wireguard.addresses, ["10.0.0.2"]);
    assert_eq!(import.wireguard.peers.len(), 3);
    assert_eq!(import.wireguard.peers[0].allowed_ips, ["10.0.0.1/32"]);
    assert_eq!(import.wireguard.peers[1].public_key, KEY);
    assert_eq!(import.wireguard.peers[1].keepalive, None);
    // 0 seconds turns it off too.
    assert_eq!(import.wireguard.peers[2].keepalive, None);
    Ok(())
}

#[test]
fn wg_quick_and_unknown_keys_are_listed_once_and_not_kept() -> Result<(), ParseError> {
    let text = format!(
        "[Interface]\nPrivateKey = {KEY}\nPostUp = rm -rf ~\nPostUp = curl evil\n\
         Table = off\nSaveConfig = true\nFwMark = 1\n[Peer]\nPublicKey = {PEER_KEY}\nColor = red\n"
    );
    let import = parse(&text)?;
    assert_eq!(
        import.ignored,
        ["PostUp", "Table", "SaveConfig", "FwMark", "Color"]
    );
    Ok(())
}

#[test]
fn broken_files_say_which_line() {
    assert_eq!(parse(""), Err(ParseError::NoInterface));
    assert_eq!(
        parse("[Peer]\nPublicKey = x\n"),
        Err(ParseError::NoInterface)
    );
    assert_eq!(parse("Key = 1\n"), Err(ParseError::OutsideSection(1)));
    assert_eq!(
        parse("[Interface]\n\n[Other]\n"),
        Err(ParseError::UnknownSection(3))
    );
    assert_eq!(
        parse("[Interface]\nPrivateKey\n"),
        Err(ParseError::NoValue(2))
    );
    assert_eq!(parse("[Interface]\n = 1\n"), Err(ParseError::NoKey(2)));
    assert_eq!(
        parse("[Interface]\nListenPort = 70000\n"),
        Err(ParseError::BadNumber(2))
    );
    assert_eq!(
        parse("[Interface]\n[Peer]\nPersistentKeepalive = soon\n"),
        Err(ParseError::BadNumber(3))
    );
    assert_eq!(
        parse("<html>\n<body>\n").map_err(|e| e.text().english()),
        Err("Line 1 has no “=”".to_owned())
    );
}

#[test]
fn the_file_name_suggests_the_name() {
    assert_eq!(suggested_name("lanparty (1).conf"), "lanparty (1)");
    assert_eq!(suggested_name("Office.CONF"), "Office");
    assert_eq!(suggested_name("wg0"), "wg0");
    assert_eq!(suggested_name("office.txt"), "office.txt");
    assert_eq!(suggested_name(".conf"), "");
    assert_eq!(suggested_name("ä.conf"), "ä");
}

#[test]
fn keys_are_44_characters_of_base64() {
    assert_eq!(check_key(KEY), Ok(()));
    assert_eq!(check_key(&format!(" {KEY} ")), Ok(()));
    assert_eq!(check_key(""), Err(FieldError::EmptyKey));
    assert_eq!(check_key("abc="), Err(FieldError::BadKey));
    assert_eq!(check_key(&KEY.replace('=', "A")), Err(FieldError::BadKey));
    assert_eq!(check_key(&KEY.replace('y', "!")), Err(FieldError::BadKey));
    // 33 bytes take 44 characters without padding.
    assert_eq!(
        check_key(&STANDARD.encode([1u8; 33])),
        Err(FieldError::BadKey)
    );
}

#[test]
fn addresses_networks_dns_and_endpoints_are_checked() {
    let strings = |items: &[&str]| items.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
    assert_eq!(
        check_addresses(&strings(&["10.0.0.2/24", "fd00::2"])),
        Ok(())
    );
    assert_eq!(check_addresses(&[]), Err(FieldError::NoAddress));
    for bad in [
        "10.0.0.2/33",
        "10.0.0/24",
        "fd00::/129",
        "10.0.0.2/",
        "10.0.0.2/+8",
        "x",
    ] {
        assert_eq!(
            check_addresses(&strings(&[bad])),
            Err(FieldError::BadAddress(bad.to_owned())),
            "{bad}"
        );
    }
    assert_eq!(check_allowed_ips(&strings(&["0.0.0.0/0", "::/0"])), Ok(()));
    assert_eq!(check_allowed_ips(&[]), Ok(()));
    assert_eq!(
        check_allowed_ips(&strings(&["10.0.0.0/8", "lan"])),
        Err(FieldError::BadAllowedIp("lan".to_owned()))
    );
    assert_eq!(
        check_dns(&strings(&["1.1.1.1", "2606:4700::1111", "corp.example."])),
        Ok(())
    );
    assert_eq!(
        check_dns(&strings(&["-bad.example"])),
        Err(FieldError::BadDns("-bad.example".to_owned()))
    );
    for good in [
        "vpn.example.org:51820",
        "203.0.113.1:1",
        "[2001:db8::1]:51820",
        "vpn:65535",
    ] {
        assert_eq!(check_endpoint(good), Ok(()), "{good}");
    }
    for bad in [
        "vpn.example.org",
        "vpn.example.org:0",
        "vpn.example.org:65536",
        "vpn.example.org:+1",
        "2001:db8::1:51820",
        ":51820",
        "a b:1",
    ] {
        assert_eq!(check_endpoint(bad), Err(FieldError::BadEndpoint), "{bad}");
    }
}

#[test]
fn the_form_is_checked_field_by_field() {
    let mut wireguard = WireGuard {
        name: "Office".to_owned(),
        private_key: KEY.to_owned().into(),
        addresses: vec!["10.0.0.2/24".to_owned()],
        dns: Vec::new(),
        listen_port: None,
        mtu: None,
        peers: vec![Peer {
            public_key: PEER_KEY.to_owned(),
            endpoint: Some("vpn.example.org:51820".to_owned()),
            allowed_ips: vec!["0.0.0.0/0".to_owned()],
            preshared_key: None,
            keepalive: None,
        }],
    };
    assert_eq!(wireguard.check(), Ok(()));
    wireguard.peers.push(Peer::default());
    assert_eq!(
        wireguard.check(),
        Err((Field::PublicKey(1), FieldError::EmptyKey))
    );
    wireguard.peers.clear();
    assert_eq!(
        wireguard.check(),
        Err((Field::PublicKey(0), FieldError::NoPeer))
    );
    wireguard.name = " ".to_owned();
    assert_eq!(wireguard.check(), Err((Field::Name, FieldError::EmptyName)));
}

#[test]
fn public_keys_match_the_rfc_7748_vectors() -> Result<(), FieldError> {
    // RFC 7748, section 6.1: Alice's and Bob's key pairs.
    for (private, public) in [
        (
            "77076d0a7318a57d3c16c17251b26645df4c2f87ebc0992ab177fba51db92c2a",
            "8520f0098930a754748b7ddcb43ef75a0dbf3a0d26381af4eba4a98eaa9b4e6a",
        ),
        (
            "5dab087e624a8a4b79e17f8b83800ee66f3bb1292618b6fd1c2f8b27ff88e0eb",
            "de9edb7d7b7dc1b4d35b61c2ece435373f8343c85b78674dadfc7e146f882b4f",
        ),
    ] {
        assert_eq!(public_key(&base64_of_hex(private))?, base64_of_hex(public));
    }
    Ok(())
}

#[test]
fn generated_keys_are_clamped_and_new() -> Result<(), RandomError> {
    let first = generate_private_key()?;
    let second = generate_private_key()?;
    assert_ne!(first, second);
    let bytes = decode_key(&first).map_err(|e| RandomError(e.to_string()))?;
    assert_eq!(bytes[0] & 7, 0);
    assert_eq!(bytes[31] & 0xc0, 0x40);
    assert!(public_key(&first).is_ok());
    Ok(())
}

#[test]
fn clamping_clears_and_sets_the_same_bits_of_any_key() {
    let ones = clamp([0xff; KEY_BYTES]);
    assert_eq!(
        (ones[0], ones[1], ones[30], ones[31]),
        (0xf8, 0xff, 0xff, 0x7f)
    );
    let zeros = clamp([0; KEY_BYTES]);
    assert_eq!((zeros[0], zeros[1], zeros[30], zeros[31]), (0, 0, 0, 0x40));
}

#[test]
fn the_routing_line_says_what_goes_through() {
    let strings = |items: &[&str]| items.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
    assert_eq!(Routing::of(&list(ALL_TRAFFIC)), Routing::All);
    assert_eq!(Routing::of(&strings(&["0.0.0.0/0"])), Routing::AllIpv4);
    assert_eq!(
        Routing::of(&strings(&["::/0", "10.0.0.0/8"])),
        Routing::AllIpv6
    );
    assert_eq!(Routing::of(&[]), Routing::Nothing);
    let only = Routing::of(&strings(&["10.44.0.0/24", "bad", "fd00::/64"]));
    assert_eq!(
        only.text().english(),
        "Only 10.44.0.0/24, fd00::/64 goes through this VPN"
    );
}

#[test]
fn interface_names_fit_the_kernel_and_are_unique() {
    assert_eq!(interface_name("Office", &[]), "wg-office");
    assert_eq!(interface_name("lanparty (1)", &[]), "wg-lanparty-1");
    assert_eq!(interface_name("Ünï VPN", &[]), "wg-n-vpn");
    assert_eq!(interface_name("", &[]), "wg0");
    assert_eq!(interface_name("!!!", &[]), "wg0");
    assert_eq!(
        interface_name("A very long company name", &[]),
        "wg-a-very-long-"
    );
    let taken = vec!["wg-office".to_owned(), "wg-office-2".to_owned()];
    assert_eq!(interface_name("Office", &taken), "wg-office-3");
    let taken = vec!["wg-a-very-long-".to_owned()];
    assert_eq!(
        interface_name("A very long company name", &taken),
        "wg-a-very-lon-2"
    );
    for name in ["x", "A very long company name", "lanparty (1)"] {
        assert!(interface_name(name, &[]).len() <= MAX_INTERFACE);
    }
}

#[test]
fn dns_servers_without_an_address_of_their_kind_are_unused() {
    let mut wireguard = WireGuard {
        addresses: list("10.0.0.2/24"),
        dns: list("10.0.0.1, fd00::1, example.org"),
        ..WireGuard::default()
    };
    assert_eq!(wireguard.unused_dns(), ["fd00::1"]);
    wireguard.addresses = list("10.0.0.2/24, fd00::2/64");
    assert_eq!(wireguard.unused_dns(), Vec::<&str>::new());
}
