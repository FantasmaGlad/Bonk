// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use super::*;

fn catalog_file(name: &str, image_id: &str) -> std::path::PathBuf {
    let hash = "a".repeat(64);
    let path = std::env::temp_dir().join(format!("bonk-job-{}-{name}.json", std::process::id()));
    let manifest = format!(
        r#"{{"schema_version":2,"sequence":1,"expires_unix":2,"families":[{{"id":"debian","name":"Debian","icon":"icons/debian.svg","icon_sha256":"{hash}"}}],"images":[{{"id":"{image_id}","family":"debian","name":"Debian","version":"13","channel":"stable","released":"2026-01-10","edition":"netinst","arch":"x86_64","homepage":"https://www.debian.org/","url":"https://cdimage.debian.org/x.iso","sha256":"{hash}","size_bytes":1}}]}}"#
    );
    std::fs::write(&path, manifest).expect("test catalog");
    path
}

#[test]
fn an_unsigned_catalog_is_checked_with_the_reader_rules() {
    let good = catalog_file("check-good", "debian-13");
    let bad = catalog_file("check-bad", "-debian");
    let missing =
        std::env::temp_dir().join(format!("bonk-job-{}-check-none.json", std::process::id()));
    let cases = [
        (&good, 0, "OK", ""),
        (&bad, EXIT_SOURCE, "", "E3009"),
        (&missing, EXIT_SOURCE, "", "E3001"),
    ];
    for (path, expected, stdout, stderr) in cases {
        let arg = path.display().to_string();
        let (code, out, err) = Scenario::new().run(&["catalog", "check", &arg]);
        assert_eq!(code, expected, "{arg}: {err}");
        assert!(
            out.contains(stdout) && err.contains(stderr),
            "{arg}: {out} {err}"
        );
    }
    for path in [&good, &bad] {
        let _ = std::fs::remove_file(path);
    }
}
