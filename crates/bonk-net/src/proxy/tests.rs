// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use super::*;
use crate::Secret;

#[test]
fn accepted_addresses_are_normalized_and_shown_without_password() {
    for (text, shown, secret) in [
        (
            "socks5h://127.0.0.1:9050",
            "socks5h://127.0.0.1:9050",
            "socks5h://127.0.0.1:9050",
        ),
        (
            " HTTP://Proxy.Example.net:8080/ ",
            "http://proxy.example.net:8080",
            "http://proxy.example.net:8080",
        ),
        (
            "socks5h://user:pa%40ss@h.example:1080",
            "socks5h://user:***@h.example:1080",
            "socks5h://user:pa%40ss@h.example:1080",
        ),
        ("http://user@h:1", "http://user@h:1", "http://user@h:1"),
        ("http://u:a:b@h:1", "http://u:***@h:1", "http://u:a:b@h:1"),
        (
            "HTTPS://u:pass@Proxy.Example.net:443",
            "https://u:***@proxy.example.net:443",
            "https://u:pass@proxy.example.net:443",
        ),
        (
            "http://[::1]:3128",
            "http://[::1]:3128",
            "http://[::1]:3128",
        ),
    ] {
        let address = ProxyAddress::parse(text).unwrap_or_else(|e| panic!("{text}: {e}"));
        assert_eq!(address.to_string(), shown, "{text}");
        assert_eq!(format!("{address:?}"), shown, "{text}");
        assert_eq!(address.secret_url().expose(), secret, "{text}");
    }
}

#[test]
fn refused_addresses_name_their_fault_and_never_their_password() {
    for (text, fault) in [
        ("", ProxyError::NoScheme),
        ("127.0.0.1:9050", ProxyError::NoScheme),
        ("ftp://h:1", ProxyError::UnknownScheme),
        ("socks5://h:1", ProxyError::ResolvesLocally),
        ("socks://h:1", ProxyError::ResolvesLocally),
        ("socks4://h:1", ProxyError::Socks4),
        ("socks4a://h:1", ProxyError::Socks4),
        ("http://h:1/x", ProxyError::Path),
        ("http://h:1?x", ProxyError::Path),
        ("http://h:1#x", ProxyError::Path),
        ("http://h", ProxyError::Port),
        ("http://h:", ProxyError::Port),
        ("http://h:0", ProxyError::Port),
        ("http://h:65536", ProxyError::Port),
        ("http://h:+80", ProxyError::Port),
        ("http://:80", ProxyError::Host),
        ("http://h_x:80", ProxyError::Host),
        ("http://-h:80", ProxyError::Host),
        ("http://[zz]:80", ProxyError::Host),
        ("http://[::1]80", ProxyError::Port),
        ("http://:secret@h:80", ProxyError::Credentials),
        ("http://u:sec ret@h:80", ProxyError::Credentials),
        ("http://u:secret%4@h:80", ProxyError::Credentials),
        ("http://u:sec@ret@h:80", ProxyError::Credentials),
        ("http://u:@h:80", ProxyError::Credentials),
        (
            format!("http://{}:secret@h:80", "u".repeat(256)).as_str(),
            ProxyError::Credentials,
        ),
        (
            format!("http://u:{}@h:80", "%41".repeat(256)).as_str(),
            ProxyError::Credentials,
        ),
        (
            format!("http://h{}:80", "a".repeat(2048)).as_str(),
            ProxyError::TooLong,
        ),
    ] {
        assert_eq!(ProxyAddress::parse(text), Err(fault), "{text}");
        assert!(!fault.to_string().contains("secret"), "{text}");
    }
}

#[test]
fn typed_login_is_encoded_and_accepted_up_to_its_limits() {
    for (user, password, secret) in [
        ("user", "p@ss:w/rd%", "http://user:p%40ss%3Aw%2Frd%25@h:1"),
        ("jean dupont", "", "http://jean%20dupont@h:1"),
        ("", "", "http://h:1"),
        (
            "u".repeat(255).as_str(),
            "x",
            format!("http://{}:x@h:1", "u".repeat(255)).as_str(),
        ),
    ] {
        let address = ProxyAddress::with_login("http://h:1", user, &Secret::from(password))
            .unwrap_or_else(|e| panic!("{user}: {e}"));
        assert_eq!(address.secret_url().expose(), secret, "{user}");
        assert!(!address.to_string().contains(password) || password.is_empty());
    }
}

#[test]
fn typed_login_refusals() {
    for (address, user, password, fault) in [
        ("http://a@h:1", "b", "x", ProxyError::TwoLogins),
        ("http://h:1", "", "secret", ProxyError::Credentials),
        ("http://h:1", "u\n", "secret", ProxyError::Credentials),
        ("http://h:1", "u", "sec\0ret", ProxyError::Credentials),
        (
            "http://h:1",
            "u".repeat(256).as_str(),
            "secret",
            ProxyError::Credentials,
        ),
        (
            "http://h:1",
            "u",
            "é".repeat(128).as_str(),
            ProxyError::Credentials,
        ),
        ("ftp://h:1", "u", "secret", ProxyError::UnknownScheme),
    ] {
        let result = ProxyAddress::with_login(address, user, &Secret::from(password));
        assert_eq!(result, Err(fault), "{address} {user:?}");
    }
}

#[test]
fn login_fields_give_back_what_a_person_typed() {
    for (text, bare, user, password) in [
        ("http://h:1", "http://h:1", "", ""),
        ("socks5h://u@h:1", "socks5h://h:1", "u", ""),
        (
            "https://jean%20d:p%40ss%3A@[::1]:443",
            "https://[::1]:443",
            "jean d",
            "p@ss:",
        ),
    ] {
        let address = ProxyAddress::parse(text).unwrap_or_else(|e| panic!("{text}: {e}"));
        let (shown, typed_user, typed_password) =
            address.login_fields().unwrap_or_else(|| panic!("{text}"));
        assert_eq!(
            (shown.as_str(), typed_user.as_str()),
            (bare, user),
            "{text}"
        );
        assert_eq!(typed_password.expose(), password, "{text}");
        let again = ProxyAddress::with_login(&shown, &typed_user, &typed_password);
        assert_eq!(
            again.map(|a| a.secret_url()),
            Ok(address.secret_url()),
            "{text}"
        );
    }
}

#[test]
fn only_socks5_and_socks_are_corrected() {
    for (text, corrected) in [
        ("socks5://u:p@h:1", Some("socks5h://u:p@h:1")),
        (" SOCKS://h:1 ", Some("socks5h://h:1")),
        ("socks5h://h:1", None),
        ("socks4://h:1", None),
        ("http://h:1", None),
        ("h:1", None),
    ] {
        assert_eq!(socks5h_instead(text).as_deref(), corrected, "{text}");
    }
}
