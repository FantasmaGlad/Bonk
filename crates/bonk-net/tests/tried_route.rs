// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

#[test]
fn a_tried_proxy_serves_its_thread_alone_and_only_while_it_runs()
-> Result<(), Box<dyn std::error::Error>> {
    bonk_net::block("waiting for Tor");
    let address = bonk_net::ProxyAddress::parse("socks5h://user:hunter2@127.0.0.1:9050")?;
    let (here, elsewhere) = bonk_net::through(&address, || {
        let elsewhere = std::thread::spawn(|| bonk_net::agent(true).is_ok()).join();
        (bonk_net::agent(true).is_ok(), elsewhere)
    })?;
    assert!(here);
    assert_eq!(elsewhere.ok(), Some(false));
    assert!(bonk_net::agent(true).is_err());
    assert_eq!(bonk_net::route_shown(), "network closed");
    Ok(())
}
