// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use std::net::TcpListener;

#[test]
fn blocked_route_sends_nothing() -> Result<(), Box<dyn std::error::Error>> {
    let direct = TcpListener::bind("127.0.0.1:0")?;
    direct.set_nonblocking(true)?;
    let address = format!("http://localhost:{}/page", direct.local_addr()?.port());
    bonk_net::block("configuration unreadable");
    let refused = bonk_catalog::fetch_text(&address);
    assert!(refused.is_err_and(|e| e.to_string().contains("network closed")));
    assert!(
        direct.accept().is_err(),
        "direct connection while the route is blocked"
    );
    Ok(())
}
