// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

use super::*;

fn eduroam() -> Enterprise {
    Enterprise {
        identity: "jane@uni.example".to_owned(),
        anonymous_identity: " anonymous@uni.example ".to_owned(),
        password: "secret".to_owned().into(),
        server: ServerCheck::System {
            domain: "radius.uni.example".to_owned(),
        },
        ..Enterprise::default()
    }
}

fn tls() -> Enterprise {
    Enterprise {
        method: Method::Tls,
        identity: "jane".to_owned(),
        client_cert: Some(PathBuf::from("/home/jane/certs/jane.pem")),
        private_key: Some(PathBuf::from("/home/jane/certs/jane.key")),
        key_password: "key secret".to_owned().into(),
        server: ServerCheck::File {
            ca: PathBuf::from("/home/jane/certs/ca.pem"),
            domain: String::new(),
        },
        ..Enterprise::default()
    }
}

#[test]
fn peap_with_the_systems_certificates_checks_the_domain() {
    let setting = eduroam().setting();
    assert_eq!(setting["eap"], Variant::from(vec!["peap"]));
    assert_eq!(setting["identity"], Variant::from("jane@uni.example"));
    assert_eq!(
        setting["anonymous-identity"],
        Variant::from("anonymous@uni.example")
    );
    assert_eq!(setting["phase2-auth"], Variant::from("mschapv2"));
    assert_eq!(setting["password"], Variant::from("secret"));
    assert_eq!(setting["password-flags"], Variant::from(0u32));
    assert_eq!(setting["system-ca-certs"], Variant::from(true));
    assert_eq!(
        setting["domain-suffix-match"],
        Variant::from("radius.uni.example")
    );
    assert!(!setting.contains_key("ca-cert"));
    assert!(!setting.contains_key("private-key"));
}

#[test]
fn ttls_with_pap_and_no_check_sends_no_certificate() {
    let enterprise = Enterprise {
        method: Method::Ttls,
        inner: Inner::Pap,
        anonymous_identity: String::new(),
        server: ServerCheck::None,
        ..eduroam()
    };
    let setting = enterprise.setting();
    assert_eq!(setting["eap"], Variant::from(vec!["ttls"]));
    assert_eq!(setting["phase2-auth"], Variant::from("pap"));
    for key in [
        "anonymous-identity",
        "system-ca-certs",
        "ca-cert",
        "domain-suffix-match",
    ] {
        assert!(!setting.contains_key(key), "{key}");
    }
}

#[test]
fn tls_sends_its_files_as_file_paths_and_no_password() {
    let setting = tls().setting();
    assert_eq!(setting["eap"], Variant::from(vec!["tls"]));
    assert_eq!(
        setting["client-cert"],
        Variant::from(b"file:///home/jane/certs/jane.pem\0".to_vec())
    );
    assert_eq!(
        setting["private-key"],
        Variant::from(b"file:///home/jane/certs/jane.key\0".to_vec())
    );
    assert_eq!(setting["private-key-password"], Variant::from("key secret"));
    assert_eq!(setting["private-key-password-flags"], Variant::from(0u32));
    assert_eq!(
        setting["ca-cert"],
        Variant::from(b"file:///home/jane/certs/ca.pem\0".to_vec())
    );
    for key in ["password", "phase2-auth", "domain-suffix-match"] {
        assert!(!setting.contains_key(key), "{key}");
    }
}

#[test]
fn the_check_names_the_field() {
    assert_eq!(eduroam().check(), Ok(()));
    assert_eq!(tls().check(), Ok(()));
    let check = |enterprise: Enterprise| enterprise.check().unwrap_err();
    assert_eq!(
        check(Enterprise {
            identity: " ".to_owned(),
            ..eduroam()
        }),
        (Field::Identity, FieldError::NoIdentity)
    );
    assert_eq!(
        check(Enterprise {
            password: String::new().into(),
            ..eduroam()
        }),
        (Field::Password, FieldError::NoPassword)
    );
    assert_eq!(
        check(Enterprise {
            server: ServerCheck::default(),
            ..eduroam()
        }),
        (Field::Domain, FieldError::NoDomain)
    );
    assert_eq!(
        check(Enterprise {
            server: ServerCheck::System {
                domain: "uni example".to_owned()
            },
            ..eduroam()
        }),
        (
            Field::Domain,
            FieldError::BadDomain("uni example".to_owned())
        )
    );
    assert_eq!(
        check(Enterprise {
            client_cert: None,
            ..tls()
        }),
        (Field::ClientCert, FieldError::NoFile)
    );
    assert_eq!(
        check(Enterprise {
            private_key: Some(PathBuf::from("jane.key")),
            ..tls()
        }),
        (Field::PrivateKey, FieldError::NotAbsolute)
    );
    assert_eq!(
        check(Enterprise {
            server: ServerCheck::File {
                ca: PathBuf::new(),
                domain: String::new()
            },
            ..tls()
        }),
        (Field::CaCert, FieldError::NoFile)
    );
    // A TLS key without a password is fine; the password isn't asked for.
    assert_eq!(
        Enterprise {
            key_password: String::new().into(),
            password: String::new().into(),
            ..tls()
        }
        .check(),
        Ok(())
    );
}

#[test]
fn domains() {
    for good in ["example.org", "radius-1.uni.example", "localhost"] {
        assert_eq!(check_domain(good), Ok(()), "{good}");
    }
    for bad in [
        "",
        ".example.org",
        "example..org",
        "-a.org",
        "a b",
        "*.example.org",
    ] {
        assert!(check_domain(bad).is_err(), "{bad}");
    }
}
