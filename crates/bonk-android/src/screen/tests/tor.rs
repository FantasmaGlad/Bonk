// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use super::*;

#[path = "../../../tests/support/local_tor.rs"]
mod local_tor;

#[test]
fn tor_found_by_the_app_starts_the_read_that_waited_for_it() -> std::io::Result<()> {
    let tor = local_tor::start()?;
    let mut model = Model {
        use_tor: true,
        catalog: CatalogState::Failed("waiting".to_owned()),
        ..android()
    };
    let out = effects_out(&mut model, vec![Effect::DetectTor], None);
    assert!(model.incognito());
    assert_eq!(out, [json!({"do": "catalog"})]);
    tor.replace_by_another_program();
    if tor.found() {
        let _ = effects_out(&mut model, vec![Effect::DetectTor], None);
        assert!(model.tor_awaited(), "another program took the port");
    }
    Ok(())
}
