// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use super::*;
use crate::job_tests::burn::{catalog_with, written};

fn holding_written() -> Fake {
    let mut f = fake(false, fixed());
    f.cfg.optical = Arc::new(|| burner(written));
    f
}

fn image_of(label: &str, bytes: &[u8]) -> TempSource {
    TempSource::from_bytes(label, bytes)
}

#[test]
fn disc_burn_follows_the_burn_then_reports_the_disc() {
    let source = TempSource::new("disc", 5000);
    let path = source.0.display().to_string();
    let burn = format!(
        r#"{{"id":1,"method":"disc.burn","params":{{"target":{DRIVE_ID:?},"source":{path:?},"yes":true}}}}"#
    );
    let out = session_until(&[&burn], &fake(false, fixed()).cfg, r#""id":1"#);
    let result = &response(&out, 1)["result"];
    assert_eq!(result["event"], "result", "{out:?}");
    assert_eq!(result["drive"]["id"], DRIVE_ID);
    assert_eq!(result["burned"]["blocks"], 3);
    assert_eq!(result["verified"], true);
    let phases: Vec<&Value> = out
        .iter()
        .filter(|m| m["event"] == "progress" && m["request_id"] == 1)
        .map(|m| &m["phase"])
        .collect();
    for phase in ["source", "write", "close", "verify"] {
        assert!(phases.contains(&&json!(phase)), "{phase} {out:?}");
    }
}

#[test]
fn disc_burn_takes_a_test_burn_a_speed_and_copies() {
    let source = TempSource::new("disc-test", 5000);
    let path = source.0.display().to_string();
    let request = |id: u64, params: &str| {
        format!(
            r#"{{"id":{id},"method":"disc.burn","params":{{"target":{DRIVE_ID:?},"source":{path:?},"yes":true,{params}}}}}"#
        )
    };
    let f = fake(false, fixed());
    let out = session_until(&[&request(1, r#""test":true"#)], &f.cfg, r#""id":1"#);
    let result = &response(&out, 1)["result"];
    assert_eq!(result["event"], "result", "{out:?}");
    assert_eq!(result["test"], true);
    assert_eq!(result["burned"]["blocks"], 3);
    assert_eq!(result["verified"], false);
    assert_eq!(result["tray"], Value::Null);
    let both = request(2, r#""test":true,"erase":true"#);
    let out = session_until(&[&both], &f.cfg, r#""id":2"#);
    assert_eq!(response(&out, 2)["error"]["code"], "E0001", "{out:?}");
    let out = session_until(&[&request(3, r#""speed":4"#)], &f.cfg, r#""id":3"#);
    assert_eq!(response(&out, 3)["result"]["speed"], 4, "{out:?}");
    assert_eq!(response(&out, 3)["result"]["verified"], true);
    let copies = &response(&out, 3)["result"]["copies"];
    assert_eq!(*copies, json!({"asked": 1, "burned": 1}));
    let out = session_until(&[&request(4, r#""copies":0"#)], &f.cfg, r#""id":4"#);
    let error = &response(&out, 4)["error"];
    assert_eq!(error["code"], "E0001", "{out:?}");
    assert_eq!(error["message"], "a burn makes one copy or more");
}

#[test]
fn disc_verify_compares_the_disc_in_a_drive_with_an_image() {
    let same = image_of("disc-verify", &[0x5A; 5000]);
    let other = image_of("disc-verify-other", &[0xA5; 5000]);
    let request = |id: u64, image: &TempSource| {
        let path = image.0.display().to_string();
        format!(
            r#"{{"id":{id},"method":"disc.verify","params":{{"target":{DRIVE_ID:?},"source":{path:?}}}}}"#
        )
    };
    let f = holding_written();
    let out = session_until(&[&request(1, &same)], &f.cfg, r#""id":1"#);
    let result = &response(&out, 1)["result"];
    assert_eq!(result["event"], "result", "{out:?}");
    assert_eq!(result["drive"]["id"], DRIVE_ID);
    assert_eq!(result["image_bytes"], 5000);
    assert_eq!(result["disc_bytes"], 3 * 2048);
    let out = session_until(&[&request(2, &other)], &f.cfg, r#""id":2"#);
    assert_eq!(response(&out, 2)["error"]["code"], "E4002", "{out:?}");
}

#[test]
fn disc_verify_takes_the_signed_hash_of_a_catalog_image() {
    let bytes = [0x5A; 5000];
    let hash = bonk_core::write::hex(ring::digest::digest(&ring::digest::SHA256, &bytes).as_ref());
    let cache = std::env::temp_dir().join(format!("bonk-serve-{}-disc-cache", std::process::id()));
    let mut f = holding_written();
    f.cfg.catalog = catalog_with("TempleOS.ISO", &hash);
    let base = crate::job_tests::vault::BASE;
    let request = format!(
        r#"{{"id":1,"method":"disc.verify","params":{{"target":{DRIVE_ID:?},"image":"templeos-5.03-x86_64","catalog_url":{base:?},"cache_dir":{:?}}}}}"#,
        cache.display().to_string()
    );
    let out = session_until(&[&request], &f.cfg, r#""id":1"#);
    std::fs::remove_dir_all(&cache).unwrap();
    let result = &response(&out, 1)["result"];
    assert_eq!(result["catalog_image"], "templeos-5.03-x86_64", "{out:?}");
    assert_eq!(result["sha256"], hash.as_str());
}

#[test]
fn disc_verify_takes_one_reference() {
    let request = |id: u64, params: &str| {
        format!(
            r#"{{"id":{id},"method":"disc.verify","params":{{"target":{DRIVE_ID:?}{params}}}}}"#
        )
    };
    let f = holding_written();
    for (id, params, code) in [
        (1, "", "E6001"),
        (2, r#","source":"/x.iso","image":"t""#, "E0001"),
        (
            3,
            r#","source":"/x.iso","catalog_url":"https://c.test/""#,
            "E0001",
        ),
        (4, r#","source":"/x.iso","cache_dir":"/c""#, "E0001"),
    ] {
        let out = session(&[&request(id, params)], &f.cfg, Duration::ZERO);
        assert_eq!(response(&out, id)["error"]["code"], code, "{id} {out:?}");
    }
}

#[test]
fn disc_backup_copies_the_disc_in_a_drive_to_a_new_file() {
    let file =
        std::env::temp_dir().join(format!("bonk-serve-{}-disc-backup.iso", std::process::id()));
    let request = |id: u64| {
        let path = file.display().to_string();
        format!(
            r#"{{"id":{id},"method":"disc.backup","params":{{"target":{DRIVE_ID:?},"destination":{path:?}}}}}"#
        )
    };
    let f = holding_written();
    let out = session_until(&[&request(1)], &f.cfg, r#""id":1"#);
    let copied = std::fs::read(&file).unwrap_or_default();
    let again = session_until(&[&request(2)], &f.cfg, r#""id":2"#);
    std::fs::remove_file(&file).unwrap();
    let result = &response(&out, 1)["result"];
    assert_eq!(result["drive"]["id"], DRIVE_ID, "{out:?}");
    assert_eq!(result["read"]["bytes"], 3 * 2048);
    assert_eq!(copied, vec![0x5A; 3 * 2048]);
    assert_eq!(response(&again, 2)["error"]["code"], "E5004", "{again:?}");
    let missing =
        format!(r#"{{"id":3,"method":"disc.backup","params":{{"target":{DRIVE_ID:?}}}}}"#);
    let out = session(&[&missing], &f.cfg, Duration::ZERO);
    assert_eq!(response(&out, 3)["error"]["code"], "E6001", "{out:?}");
}

#[test]
fn disc_burn_keeps_the_safeguards_of_bonk_burn() {
    let source = TempSource::new("disc-refused", 5000);
    let path = source.0.display().to_string();
    let request = |id: u64, params: &str| {
        format!(r#"{{"id":{id},"method":"disc.burn","params":{{"source":{path:?},{params}}}}}"#)
    };
    let f = fake(false, fixed());
    for (id, params, code) in [
        (1, format!("\"target\":{DRIVE_ID:?}"), "E2004"),
        (2, "\"yes\":true".to_owned(), "E6001"),
        (3, "\"target\":\"usb-a\",\"yes\":true".to_owned(), "E1003"),
    ] {
        let out = session(&[&request(id, &params)], &f.cfg, Duration::ZERO);
        assert_eq!(response(&out, id)["error"]["code"], code, "{id}");
    }
    let plan = request(
        4,
        &format!("\"target\":{DRIVE_ID:?},\"dry_run\":true,\"erase\":true"),
    );
    let out = session_until(&[&plan], &f.cfg, r#""id":4"#);
    assert_eq!(response(&out, 4)["result"]["event"], "plan", "{out:?}");
    assert_eq!(response(&out, 4)["result"]["burned"], Value::Null);
    assert_eq!(response(&out, 4)["result"]["disc"]["erase"], false);
}
