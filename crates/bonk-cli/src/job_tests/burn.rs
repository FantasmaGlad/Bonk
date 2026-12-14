use bonk_ops::job::Optical;
use bonk_optical::sim::Sim;
use bonk_optical::{Disc, DiscState, Drive, KINDS, Mmc, OpticalError, Scsi};
use serde_json::json;

use super::notices::Shown;
use super::*;

pub(crate) const DRIVE_ID: &str = "usb-Test_Burner_0001-0:0";
const CD_R: u16 = 0x09;
const CD_R_BLOCKS: u32 = 359_844;

fn drive() -> Drive {
    let kind = |mmc: u16| KINDS.iter().find(|kind| kind.mmc == mmc);
    Drive {
        id: DRIVE_ID.to_owned(),
        path: "/dev/sr9".to_owned(),
        model: "Test Burner".to_owned(),
        bus: Bus::Usb,
        records: [CD_R, 0x0A].into_iter().filter_map(kind).collect(),
        disc: Some(Disc {
            kind: kind(CD_R),
            state: Some(DiscState::Blank),
            volume: None,
            size_bytes: None,
        }),
        mount_points: Vec::new(),
    }
}

pub(crate) fn burner(disc: fn() -> Sim) -> Optical {
    Optical {
        drives: Box::new(|| Ok(vec![drive()])),
        open: Box::new(move |_, _| {
            let transport: Box<dyn Scsi + Send> = Box::new(disc());
            Ok(Mmc::new(transport))
        }),
    }
}

pub(crate) fn blank() -> Sim {
    Sim::blank(CD_R, CD_R_BLOCKS)
}

fn burn(disc: fn() -> Sim, args: &[&str]) -> (u8, String, String) {
    let args: Vec<&str> = ["burn"].into_iter().chain(args.iter().copied()).collect();
    bonk(
        &Env {
            optical: burner(disc),
            ..Env::default()
        },
        &args,
    )
}

fn bonk(env: &Env, args: &[&str]) -> (u8, String, String) {
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let code = execute(
        ["bonk"].into_iter().chain(args.iter().copied()),
        env,
        &mut out,
        &mut err,
        |_| Ok(()),
        || Ok(Vec::new()),
        |_| Ok(()),
    );
    (
        code,
        String::from_utf8_lossy(&out).into_owned(),
        String::from_utf8_lossy(&err).into_owned(),
    )
}

#[test]
fn burn_writes_and_reads_back_a_blank_disc() {
    let source = TempSource::new("burn", 5000);
    let (code, out, err) = burn(blank, &[DRIVE_ID, &source.arg(), "--yes", "--json"]);
    assert_eq!((code, err.as_str()), (0, ""));
    let done: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert_eq!(done["event"], "result");
    assert_eq!(done["disc"]["kind"], "CD-R");
    assert_eq!(done["burned"]["blocks"], 3);
    assert_eq!(done["verified"], true);
    assert_eq!(done["tray"]["state"], "reloaded");
    let source = TempSource::new("burn-text", 5000);
    let (code, out, _) = burn(blank, &[DRIVE_ID, &source.arg(), "--yes"]);
    assert_eq!(code, 0);
    assert!(
        out.contains("  Tray: disc ejected and loaded back, the system reads what was burned"),
        "{out}"
    );
}

#[test]
fn burn_dry_run_describes_without_burning() {
    let source = TempSource::new("burn-plan", 4096);
    let (code, out, err) = burn(blank, &[DRIVE_ID, &source.arg(), "--dry-run"]);
    assert_eq!((code, err.as_str()), (0, ""));
    assert!(out.starts_with("Plan (nothing is burned):"), "{out}");
    assert!(out.contains("  Disc: CD-R, "), "{out}");
    assert!(
        out.contains("  Warning: an interrupted burn leaves this CD-R unusable"),
        "{out}"
    );
    assert!(out.contains(DRIVE_ID), "{out}");
}

#[test]
fn burn_refuses_without_yes_and_on_a_written_disc() {
    let source = TempSource::new("burn-refused", 4096);
    let (code, _, err) = burn(blank, &[DRIVE_ID, &source.arg()]);
    assert_eq!(code, EXIT_USAGE);
    assert!(err.trim_end().ends_with("[E2004]"), "{err}");
    let (code, _, err) = burn(
        || blank().closed(),
        &[DRIVE_ID, &source.arg(), "--yes", "--progress", "none"],
    );
    assert_eq!(code, EXIT_TARGET_REFUSED);
    assert!(err.trim_end().ends_with("[E2006]"), "{err}");
    assert!(
        err.contains("the disc is already written: insert a blank CD"),
        "{err}"
    );
}

#[test]
fn burn_erases_a_rewritable_disc_that_holds_data_when_asked() {
    let rewritable = || Sim::blank(0x0A, CD_R_BLOCKS).closed();
    let source = TempSource::new("burn-erase", 5000);
    let quiet = ["--yes", "--progress", "none"];
    let (code, _, err) = burn(
        rewritable,
        &[&[DRIVE_ID, &source.arg()], &quiet[..]].concat(),
    );
    assert_eq!(code, EXIT_TARGET_REFUSED);
    assert!(
        err.contains("the rewritable disc already holds data: add --erase to erase it before the burn [E2006]"),
        "{err}"
    );
    let (code, out, _) = burn(
        rewritable,
        &[DRIVE_ID, &source.arg(), "--erase", "--dry-run"],
    );
    assert_eq!(code, 0);
    assert!(out.contains(" free once erased\n"), "{out}");
    assert!(
        out.contains("  Warning: the data on this CD-RW is erased before the burn"),
        "{out}"
    );
    let (code, out, _) = burn(rewritable, &[DRIVE_ID, &source.arg(), "--erase", "--yes"]);
    assert_eq!(code, 0);
    assert!(out.contains("  Erased: the data the CD-RW held"), "{out}");
    assert!(out.contains("  Verification: passed"), "{out}");
    let args = [DRIVE_ID, &source.arg(), "--erase", "--yes", "--json"];
    let (code, out, _) = burn(rewritable, &args);
    assert_eq!(code, 0);
    let done: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert_eq!(done["disc"]["erase"], true);
    assert_eq!(done["burned"]["blocks"], 3);
    let (_, out, _) = burn(blank, &[DRIVE_ID, &source.arg(), "--erase", "--dry-run"]);
    assert!(!out.contains("erased"), "{out}");
}

#[test]
fn burn_test_runs_the_burn_with_the_laser_off() {
    let source = TempSource::new("burn-test", 5000);
    let args = [DRIVE_ID, &source.arg(), "--test", "--yes"];
    let (code, out, err) = burn(blank, &[&args[..], &["--json"]].concat());
    assert_eq!((code, err.as_str()), (0, ""));
    let done: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert_eq!(done["test"], true);
    assert_eq!(done["burned"]["blocks"], 3);
    assert_eq!(done["verified"], false);
    assert_eq!(done["tray"], serde_json::Value::Null);
    let (code, out, _) = burn(blank, &args);
    assert_eq!(code, 0);
    assert!(
        out.starts_with("Test burn finished, nothing written: the drive took 3 blocks from block 0 with the laser off\n"),
        "{out}"
    );
    assert!(
        out.contains("  Mode: test, the drive runs the burn with the laser off\n"),
        "{out}"
    );
    assert!(
        out.contains("  Verification: none, the disc stays blank\n"),
        "{out}"
    );
    assert!(!out.contains("Tray"), "{out}");
}

#[test]
fn burn_test_refuses_an_erasure_and_a_disc_without_a_test_mode() {
    let source = TempSource::new("burn-test-refused", 5000);
    let quiet = ["--yes", "--progress", "none"];
    let args = [DRIVE_ID, &source.arg(), "--test", "--erase"];
    let (code, _, err) = burn(blank, &[&args[..], &quiet[..]].concat());
    assert_eq!(code, EXIT_USAGE);
    assert!(
        err.contains("a test burn writes nothing, so it erases nothing [E0001]"),
        "{err}"
    );
    let dvd_plus_r = || Sim::blank(0x1B, CD_R_BLOCKS);
    let (code, _, err) = burn(
        dvd_plus_r,
        &[DRIVE_ID, &source.arg(), "--test", "--dry-run"],
    );
    assert_eq!(code, EXIT_TARGET_REFUSED);
    assert!(
        err.contains("a DVD+R disc cannot be burned in test mode: a test burn takes a blank CD-R, CD-RW or DVD-R [E2006]"),
        "{err}"
    );
}

#[test]
fn the_catalog_list_for_a_target_reads_the_disk_or_the_disc_of_the_drive() {
    use bonk_catalog::search::Support;
    let key = usb("A");
    let key_id = key.id.clone();
    let disks = move || Ok(vec![key.clone()]);
    let support = |disc: fn() -> Sim, target: &str| {
        crate::catalog::support_for(target, &burner(disc), &disks)
    };
    let cd = Some(u64::from(CD_R_BLOCKS) * 2048);
    assert_eq!(
        support(blank, DRIVE_ID).ok(),
        Some(Support::Disc { free_bytes: cd })
    );
    assert_eq!(
        support(|| blank().closed(), DRIVE_ID).ok(),
        Some(Support::Disc {
            free_bytes: Some(360_000 * 2048)
        })
    );
    assert_eq!(support(blank, &key_id).ok(), Some(Support::Drive));
    let (code, _, err) = bonk(
        &Env {
            optical: burner(blank),
            ..Env::default()
        },
        &["catalog", "list", "--for", "usb-z"],
    );
    assert_eq!(code, crate::errors::EXIT_RUNTIME_ERROR);
    assert!(
        err.contains("no disk or optical drive 'usb-z' (identifiers: bonk list) [E1003]"),
        "{err}"
    );
}

#[test]
fn burn_takes_a_file_or_a_catalog_image_and_downloads_nothing_unconfirmed() {
    let (code, _, err) = burn(blank, &[DRIVE_ID, "--image", "templeos-5.03-x86_64"]);
    assert_eq!(code, EXIT_USAGE);
    assert!(
        err.contains("nothing downloaded or burned without --yes [E2004]"),
        "{err}"
    );
    for args in [
        &[DRIVE_ID][..],
        &[DRIVE_ID, "/x.iso", "--image", "templeos-5.03-x86_64"],
        &[DRIVE_ID, "--image", "t", "--sha256", "00"],
        &[DRIVE_ID, "/x.iso", "--cache-dir", "/c"],
    ] {
        let (code, out, _) = burn(blank, args);
        assert_eq!((code, out.as_str()), (EXIT_USAGE, ""), "{args:?}");
    }
}

#[test]
fn burn_reports_a_disc_that_reads_back_wrong() {
    let source = TempSource::new("burn-corrupt", 4096);
    let (code, _, err) = burn(
        || blank().corrupting_reads(),
        &[DRIVE_ID, &source.arg(), "--yes", "--progress", "none"],
    );
    assert_eq!(code, EXIT_VERIFY_FAILED);
    assert!(err.trim_end().ends_with("[E4002]"), "{err}");
}

#[test]
fn list_shows_the_optical_drives_after_the_disks() {
    let env = Env {
        optical: burner(blank),
        ..Env::default()
    };
    let (code, out, err) = bonk(&env, &["list"]);
    assert_eq!((code, err.as_str()), (0, ""));
    let lines: Vec<&str> = out.lines().collect();
    let header = lines.iter().position(|line| line.contains("BURNS"));
    let header = header.unwrap_or_else(|| panic!("{out}"));
    assert_eq!(lines[..header].first(), Some(&"No disk offered."), "{out}");
    assert_eq!(lines[header - 1], "Optical drives:", "{out}");
    let row: Vec<&str> = lines[header + 1]
        .split("  ")
        .map(str::trim)
        .filter(|cell| !cell.is_empty())
        .collect();
    let expected = [
        DRIVE_ID,
        "/dev/sr9",
        "Test Burner",
        "usb",
        "CD",
        "blank CD-R",
    ];
    assert_eq!(row, expected, "{out}");
    let (code, out, _) = bonk(&env, &["list", "--json"]);
    assert_eq!(code, 0);
    let listed: serde_json::Value = serde_json::from_str(&out).unwrap();
    let drive = &listed["optical_drives"][0];
    assert_eq!(drive["id"], DRIVE_ID);
    assert_eq!(drive["families"], json!(["CD"]));
    assert_eq!(drive["records"], json!(["CD-R", "CD-RW"]));
    assert_eq!(
        drive["disc"],
        json!({"kind": "CD-R", "state": "blank", "volume": null, "size_bytes": null, "catalog_image": null})
    );
}

const TEMPLEOS_BYTES: u64 = 17_350_656;

fn saved_catalog(images: serde_json::Value) -> crate::catalog::Access {
    let saved: bonk_catalog::manifest::Catalog = serde_json::from_value(json!({
        "schema_version": 2, "sequence": 1, "expires_unix": 0, "families": [], "images": images,
    }))
    .unwrap();
    crate::catalog::Access {
        saved: Box::new(move |_| Some(saved.clone())),
        ..crate::catalog::Access::default()
    }
}

fn templeos(id: &str, file: &str) -> serde_json::Value {
    json!({
        "id": id, "family": "templeos", "name": "TempleOS", "version": "5.03", "channel": "stable",
        "released": "2026-01-10", "arch": "x86_64", "homepage": "https://templeos.org/", "media": "optical",
        "usb_boot": false, "url": format!("https://e.org/{file}"), "sha256": "0".repeat(64),
        "size_bytes": TEMPLEOS_BYTES,
    })
}

fn holding_templeos(catalog: crate::catalog::Access) -> Env {
    Env {
        optical: Optical {
            drives: Box::new(|| {
                let mut holding = drive();
                holding.disc = Some(Disc {
                    kind: KINDS.iter().find(|kind| kind.mmc == CD_R),
                    state: Some(DiscState::Complete),
                    volume: Some("TEMPLEOS".to_owned()),
                    size_bytes: Some(TEMPLEOS_BYTES),
                });
                Ok(vec![holding])
            }),
            ..Optical::default()
        },
        catalog,
        ..Env::default()
    }
}

#[test]
fn list_names_the_volume_and_the_catalog_image_of_the_disc_in_a_drive() {
    let env = holding_templeos(saved_catalog(json!([
        templeos("templeos-5.03-x86_64", "TempleOS.ISO"),
        templeos("templeos-5.03-raw", "TempleOS.img"),
    ])));
    let (code, out, err) = bonk(&env, &["list"]);
    assert_eq!((code, err.as_str()), (0, ""));
    let row = out.lines().find(|line| line.starts_with(DRIVE_ID));
    let row = row.unwrap_or_else(|| panic!("{out}"));
    assert!(
        row.ends_with("  complete CD-R (TEMPLEOS)  templeos-5.03-x86_64"),
        "{out}"
    );
    let (code, out, _) = bonk(&env, &["list", "--json"]);
    assert_eq!(code, 0);
    let listed: serde_json::Value = serde_json::from_str(&out).unwrap();
    let disc = &listed["optical_drives"][0]["disc"];
    assert_eq!(disc["volume"], "TEMPLEOS");
    assert_eq!(disc["size_bytes"], TEMPLEOS_BYTES);
    assert_eq!(disc["catalog_image"], "templeos-5.03-x86_64");
}

#[test]
fn list_names_no_catalog_image_for_two_disc_images_of_the_disc_size() {
    let env = holding_templeos(saved_catalog(json!([
        templeos("templeos-5.03-x86_64", "TempleOS.ISO"),
        templeos("templeos-5.03-copy", "Copy.iso"),
    ])));
    let (code, out, _) = bonk(&env, &["list", "--json"]);
    assert_eq!(code, 0);
    let listed: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert_eq!(
        listed["optical_drives"][0]["disc"]["catalog_image"],
        json!(null)
    );
}

#[test]
fn a_host_without_readable_drives_lists_its_disks_alone() {
    let failures: [fn() -> OpticalError; 2] = [
        || OpticalError::Unsupported,
        || OpticalError::Busy("/dev/sr0".to_owned()),
    ];
    for failure in failures {
        let env = Env {
            optical: Optical {
                drives: Box::new(move || Err(failure())),
                ..Optical::default()
            },
            ..Env::default()
        };
        let (code, out, err) = bonk(&env, &["list", "--json"]);
        assert_eq!((code, err.as_str()), (0, ""));
        let listed: serde_json::Value = serde_json::from_str(&out).unwrap();
        assert_eq!(listed["optical_drives"], json!([]));
    }
}

#[test]
fn burn_names_its_end_in_a_notification_when_asked() {
    let source = TempSource::new("burn-notify", 4096);
    let shown = Shown::default();
    let env = Env {
        optical: burner(blank),
        notices: shown.opener(),
        ..Env::default()
    };
    let args = ["burn", DRIVE_ID, &source.arg(), "--yes", "--notify"];
    let (code, _, err) = bonk(&env, &args);
    assert_eq!((code, err.as_str()), (0, ""));
    let end = Some(("Disc ready".to_owned(), "Burned and read back.".to_owned()));
    assert_eq!(shown.last(), end);
    let silent = Shown::default();
    let env = Env {
        optical: burner(blank),
        notices: silent.opener(),
        ..Env::default()
    };
    let (code, _, _) = bonk(&env, &["burn", DRIVE_ID, &source.arg(), "--dry-run"]);
    assert_eq!(code, 0);
    assert_eq!(silent.last(), None);
}

pub(crate) fn written() -> Sim {
    blank().holding(vec![0x5A; 3 * 2048])
}

#[test]
fn verify_compares_the_disc_in_a_drive_with_an_image() {
    let env = Env {
        optical: burner(written),
        ..Env::default()
    };
    let same = TempSource::from_bytes("verify-disc", &[0x5A; 5000]);
    let (code, out, err) = bonk(&env, &["verify", DRIVE_ID, &same.arg(), "--json"]);
    assert_eq!((code, err.as_str()), (0, ""));
    let done: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert_eq!(done["event"], "result");
    assert_eq!(done["drive"]["id"], DRIVE_ID);
    assert_eq!(done["image_bytes"], 5000);
    assert_eq!(done["disc_bytes"], 3 * 2048);
    let (code, out, _) = bonk(&env, &["disk", "verify", DRIVE_ID, &same.arg()]);
    assert_eq!(code, 0);
    assert!(
        out.starts_with("Verification passed: ") && out.contains("disc in drive"),
        "{out}"
    );
    let other = TempSource::new("verify-disc-other", 5000);
    let (code, _, err) = bonk(&env, &["verify", DRIVE_ID, &other.arg()]);
    assert_eq!(code, EXIT_VERIFY_FAILED);
    assert!(err.contains("E4002"), "{err}");
}

pub(crate) fn catalog_with(file: &str, sha256: &str) -> crate::catalog::Access {
    let image = format!(
        r#""families":[{{"id":"templeos","name":"TempleOS","icon":"icons/templeos.svg","icon_sha256":"{sha256}"}}],"images":[{{"id":"templeos-5.03-x86_64","family":"templeos","name":"TempleOS","version":"5.03","channel":"stable","released":"2026-01-10","arch":"x86_64","homepage":"https://templeos.org/","media":"optical","usb_boot":false,"url":"https://e.org/{file}","sha256":"{sha256}","size_bytes":5000}}]"#
    );
    super::vault::signed_catalog(&image, std::collections::HashMap::new()).access()
}

fn verify_signed(catalog: crate::catalog::Access, extra: &[&str]) -> (u8, String, String) {
    let cache = TempSource::dir("verify-signed-cache");
    let cache = cache.arg();
    let env = Env {
        optical: burner(written),
        catalog,
        ..Env::default()
    };
    let base = super::vault::BASE;
    let args = ["verify", DRIVE_ID, "--image", "templeos-5.03-x86_64"];
    let tail = ["--catalog-url", base, "--cache-dir", &cache];
    let all: Vec<&str> = args.iter().chain(&tail).chain(extra).copied().collect();
    bonk(&env, &all)
}

#[test]
fn verify_compares_the_disc_with_the_signed_hash_of_a_catalog_image() {
    let image = TempSource::from_bytes("verify-signed", &[0x5A; 5000]);
    let hash =
        bonk_core::write::hex(ring::digest::digest(&ring::digest::SHA256, &image.bytes()).as_ref());
    let (code, out, err) = verify_signed(catalog_with("TempleOS.ISO", &hash), &["--json"]);
    assert_eq!((code, err.as_str()), (0, ""));
    let done: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert_eq!(done["catalog_image"], "templeos-5.03-x86_64");
    assert_eq!(done["source"], serde_json::Value::Null);
    assert_eq!(done["sha256"], hash.as_str());
    let (code, out, _) = verify_signed(catalog_with("TempleOS.ISO", &hash), &[]);
    assert_eq!(code, 0);
    assert!(
        out.contains("the signed hash of templeos-5.03-x86_64"),
        "{out}"
    );
    let (code, _, err) = verify_signed(catalog_with("TempleOS.ISO", &"0".repeat(64)), &[]);
    assert_eq!(code, EXIT_VERIFY_FAILED);
    assert!(err.contains("E4002"), "{err}");
    let (code, _, err) = verify_signed(catalog_with("TempleOS.ISO.xz", &hash), &[]);
    assert_eq!(code, EXIT_USAGE);
    assert!(err.contains("is not published as an ISO image"), "{err}");
}

#[test]
fn verify_takes_a_catalog_image_only_for_the_disc_in_a_drive() {
    let env = Env {
        optical: burner(written),
        ..Env::default()
    };
    let (code, _, err) = bonk(&env, &["verify", "usb-Other-0:0", "--image", "t"]);
    assert_eq!(code, EXIT_USAGE);
    assert!(
        err.contains("--image compares the disc in an optical drive"),
        "{err}"
    );
    for args in [
        &["verify", DRIVE_ID][..],
        &["verify", DRIVE_ID, "/x.iso", "--image", "t"],
        &[
            "verify",
            DRIVE_ID,
            "/x.iso",
            "--catalog-url",
            "https://c.test/",
        ],
        &["verify", DRIVE_ID, "/x.iso", "--cache-dir", "/c"],
    ] {
        let (code, out, _) = bonk(&env, args);
        assert_eq!((code, out.as_str()), (EXIT_USAGE, ""), "{args:?}");
    }
}

#[test]
fn backup_copies_the_disc_in_a_drive_without_its_run_out_blocks() {
    let env = Env {
        optical: burner(written),
        ..Env::default()
    };
    let file = TempSource::dir("backup-disc.iso");
    let (code, out, err) = bonk(&env, &["backup", DRIVE_ID, &file.arg(), "--json"]);
    assert_eq!((code, err.as_str()), (0, ""));
    let done: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert_eq!(done["drive"]["id"], DRIVE_ID);
    assert_eq!(done["read"]["bytes"], 3 * 2048);
    assert_eq!(file.bytes(), vec![0x5A; 3 * 2048]);
    let (code, _, err) = bonk(&env, &["backup", DRIVE_ID, &file.arg()]);
    assert_ne!(code, 0);
    assert!(err.contains("E5004"), "{err}");
    assert_eq!(file.bytes(), vec![0x5A; 3 * 2048]);
    std::fs::remove_file(&file.0).unwrap();
    let (code, out, _) = bonk(&env, &["backup", DRIVE_ID, &file.arg()]);
    assert_eq!(code, 0);
    assert!(
        out.starts_with("Backup done: 6.1 KB read from the disc in drive"),
        "{out}"
    );
}
