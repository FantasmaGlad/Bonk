// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use super::*;

#[test]
fn id_outside_the_link_rule_is_refused() -> Result<(), serde_json::Error> {
    for id in ["-debian", &"a".repeat(129)] {
        let image: Image = serde_json::from_str(&debian().replace("debian-13-netinst-x86_64", id))?;
        assert_eq!(
            check_image(&image),
            Err("identifier must be lowercase ASCII"),
            "{id}"
        );
    }
    let image: Image = serde_json::from_str(&debian())?;
    assert_eq!(check_image(&image), Ok(()));
    Ok(())
}

#[test]
fn catalog_file_name_names_the_download_and_stays_one_segment() -> Result<(), serde_json::Error> {
    let shared = debian().replace(
        r#""url":"https://cdimage.debian.org/x.iso""#,
        r#""url":"https://share.example/files/686/download","file_name":"GLF-OS-STABLE.iso""#,
    );
    let image: Image = serde_json::from_str(&shared)?;
    assert_eq!(check_image(&image), Ok(()));
    assert_eq!(image.download_name(), Some("GLF-OS-STABLE.iso"));
    assert!(!image.hybrid && !image.vault, "absent: false");
    let hybrid: Image =
        serde_json::from_str(&debian().replace(r#""usb_boot""#, r#""x""#).replace(
            r#""arch":"x86_64""#,
            r#""arch":"x86_64","usb_boot":false,"hybrid":true"#,
        ))?;
    assert!(hybrid.hybrid && !hybrid.usb_boot);
    let unnamed: Image = serde_json::from_str(&debian())?;
    assert_eq!(
        (unnamed.file_name.as_deref(), unnamed.download_name()),
        (None, Some("x.iso"))
    );
    for name in ["../x.iso", "a/b.iso", "%2e.iso", ""] {
        let image: Image = serde_json::from_str(&shared.replace("GLF-OS-STABLE.iso", name))?;
        assert_eq!(
            check_image(&image),
            Err("file name must be one plain path segment"),
            "{name}"
        );
    }
    Ok(())
}

#[test]
fn third_party_build_names_the_original_publisher_in_short_text() -> Result<(), serde_json::Error> {
    let base = |extra: &str| {
        format!(
            r#"{{"id":"tiny11","name":"tiny11","icon":"icons/t.png","icon_sha256":"{}"{extra}}}"#,
            "b".repeat(64)
        )
    };
    let third_party: Family = serde_json::from_str(&base(r#","not_affiliated_with":"Microsoft""#))?;
    assert_eq!(
        third_party.not_affiliated_with.as_deref(),
        Some("Microsoft")
    );
    assert_eq!(check_family(&third_party), Ok(()));
    let official: Family = serde_json::from_str(&base(""))?;
    assert_eq!(official.not_affiliated_with, None);
    for refused in ["", "a\nb", &"x".repeat(65)] {
        let family: Family =
            serde_json::from_str(&base(&format!(r#","not_affiliated_with":{refused:?}"#)))?;
        assert_eq!(
            check_family(&family),
            Err("not_affiliated_with must be a short name"),
            "{refused:?}"
        );
    }
    Ok(())
}

#[test]
fn several_versions_of_a_system_and_lifecycle() -> Result<(), Box<dyn std::error::Error>> {
    let (key, public) = pair(1)?;
    let older = debian()
        .replace("debian-13-netinst", "debian-12-netinst")
        .replace("13.6", "12.11")
        .replace(r#""channel":"stable""#, r#""channel":"end_of_life""#);
    let images = format!("{},{older}", debian());
    let catalog = check(&manifest(1, NOW + 1, &images), &key, &[public], 0)?;
    assert_eq!(catalog.images[1].channel, Channel::EndOfLife);
    assert_eq!(catalog.images[1].family, catalog.images[0].family);
    Ok(())
}

#[test]
fn mirror_is_https_or_onion() {
    assert!(is_mirror("https://m/x.iso"));
    assert!(is_mirror("http://abc.onion/x.iso"));
    assert!(!is_mirror("http://m/x.iso"));
    assert!(!is_mirror("http://onion.evil/abc.onion"));
    assert!(!is_mirror("ftp://abc.onion/x.iso"));
}

#[test]
fn logo_stays_inside_the_catalog_folder() {
    let family = |icon: &str| ubuntu(icon, "b".repeat(64));
    assert_eq!(check_family(&family("icons/ubuntu.svg")), Ok(()));
    for refuse in [
        "../x.svg",
        "/x.svg",
        "https://x/y.svg",
        "a//b.svg",
        r"a\b.svg",
        "",
    ] {
        assert!(check_family(&family(refuse)).is_err(), "{refuse}");
    }
}

#[test]
fn invalid_image_refuses_the_whole_manifest() -> Result<(), Box<dyn std::error::Error>> {
    let (key, public) = pair(1)?;
    let cases = [
        debian().replace("https://cdimage", "http://cdimage"),
        debian().replace(&"a".repeat(64), "abc"),
        debian().replace("debian-13", "Debian 13"),
        debian().replace("https://www.debian.org/", "http://www.debian.org/"),
        windows().replace("https://www.microsoft.com/software", "ftp://x/software"),
        format!("{},{}", debian(), debian()),
        debian().replace(r#""family":"debian""#, r#""family":"missing""#),
        debian().replace("2026-01-10", "January 10"),
    ];
    for images in cases {
        assert!(
            matches!(
                check(&manifest(1, NOW + 1, &images), &key, &[public], 0),
                Err(CatalogError::InvalidImage { .. })
            ),
            "{images}"
        );
    }
    Ok(())
}

#[test]
fn boot_proof_reads_and_an_unknown_form_is_ignored() -> Result<(), Box<dyn std::error::Error>> {
    let with_boot = |boot: &str| {
        debian().replacen(
            r#""size_bytes":123"#,
            &format!(r#""size_bytes":123,"boot":{boot}"#),
            1,
        )
    };
    let proved = with_boot(
        r#"{"firmware":["bios","uefi","aarch64"],"proved":{"date":"2026-11-23","bench":"https://github.com/o/r/actions/runs/1"},"secure_boot":"unsigned","route":"raw"}"#,
    );
    let catalog = parse(&manifest(1, NOW + 1, &proved))?;
    let boot = catalog.images[0].boot.as_ref().ok_or("proof")?;
    assert_eq!(boot.firmware, ["bios", "uefi", "aarch64"]);
    assert_eq!(
        boot.proved.as_ref().map(|p| p.date.as_str()),
        Some("2026-11-23")
    );
    assert_eq!(boot.secure_boot, Some(serde_json::json!("unsigned")));
    for unknown in [r#"{"proved":"yesterday"}"#, r#"{"firmware":"uefi"}"#, "42"] {
        let catalog = parse(&manifest(1, NOW + 1, &with_boot(unknown)))?;
        assert_eq!(catalog.images.len(), 1, "{unknown}");
        assert_eq!(catalog.images[0].boot, None, "{unknown}");
    }
    assert_eq!(
        parse(&manifest(1, NOW + 1, &debian()))?.images[0].boot,
        None
    );
    Ok(())
}
