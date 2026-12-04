use super::*;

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
            "http://[::1]:3128",
            "http://[::1]:3128",
            "http://[::1]:3128",
        ),
    ] {
        let address = ProxyAddress::parse(text).unwrap_or_else(|e| panic!("{text}: {e}"));
        assert_eq!(address.to_string(), shown, "{text}");
        assert_eq!(format!("{address:?}"), shown, "{text}");
        assert_eq!(address.secret_url(), secret, "{text}");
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
        ("https://h:1", ProxyError::TlsToProxy),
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
    ] {
        assert_eq!(ProxyAddress::parse(text), Err(fault), "{text}");
        assert!(!fault.to_string().contains("secret"), "{text}");
    }
}
