// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

#[test]
fn shown_route_names_each_route_and_never_the_password() -> Result<(), Box<dyn std::error::Error>> {
    assert_eq!(bonk_net::route_shown(), "direct");
    let address = bonk_net::ProxyAddress::parse("socks5h://user:hunter2@127.0.0.1:9050")?;
    bonk_net::route_through(&address)?;
    let shown = bonk_net::route_shown();
    assert_eq!(shown, "proxy socks5h://user:***@127.0.0.1:9050");
    assert!(!shown.contains("hunter2"));
    bonk_net::block("configuration unreadable");
    assert_eq!(bonk_net::route_shown(), "network closed");
    Ok(())
}
