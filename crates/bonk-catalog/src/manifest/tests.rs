use std::fs;
use std::path::PathBuf;

use ring::digest::{SHA256, digest};

use super::load::*;
use super::verify::*;
use super::*;
use ring::signature::{Ed25519KeyPair, KeyPair};

const NOW: u64 = 1_000;

fn pair(seed: u8) -> Result<(Ed25519KeyPair, [u8; 32]), Box<dyn std::error::Error>> {
    let pair = Ed25519KeyPair::from_seed_unchecked(&[seed; 32]).map_err(|e| e.to_string())?;
    let public = pair.public_key().as_ref().try_into()?;
    Ok((pair, public))
}

fn manifest(sequence: u64, expires: u64, images: &str) -> Vec<u8> {
    format!(
        r#"{{"schema_version":2,"sequence":{sequence},"expires_unix":{expires},"families":[{}],"images":[{images}]}}"#,
        families()
    )
    .into_bytes()
}

fn families() -> String {
    let sha = "b".repeat(64);
    ["debian", "windows"]
        .map(|id| {
            format!(
                r#"{{"id":"{id}","name":"{id}","icon":"icons/{id}.svg","icon_sha256":"{sha}"}}"#
            )
        })
        .join(",")
}

fn debian() -> String {
    format!(
        r#"{{"id":"debian-13-netinst-x86_64","family":"debian","name":"Debian","version":"13.6","channel":"stable","released":"2026-01-10","edition":"netinst","arch":"x86_64","homepage":"https://www.debian.org/","url":"https://cdimage.debian.org/x.iso","sha256":"{}","size_bytes":123}}"#,
        "a".repeat(64)
    )
}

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

fn windows() -> String {
    r#"{"id":"windows-11-x86_64","family":"windows","name":"Windows","version":"11","channel":"stable","released":"2021-10-05","arch":"x86_64","homepage":"https://www.microsoft.com/","official_page":"https://www.microsoft.com/software-download/windows11"}"#.to_owned()
}

fn check(
    bytes: &[u8],
    key: &Ed25519KeyPair,
    keys: &[[u8; 32]],
    seen: u64,
) -> Result<Catalog, CatalogError> {
    let signature = key.sign(bytes);
    verify(
        bytes,
        signature.as_ref(),
        &Trust {
            keys,
            now_unix: NOW,
            seen_sequence: seen,
        },
    )
}

#[test]
fn signed_manifest_reads_with_both_image_forms() -> Result<(), Box<dyn std::error::Error>> {
    let (key, public) = pair(1)?;
    let images = format!("{},{}", debian(), windows());
    let catalog = check(&manifest(5, NOW + 1, &images), &key, &[public], 5)?;
    assert_eq!(catalog.images.len(), 2);
    assert!(matches!(
        catalog.images[0].source,
        ImageSource::Download {
            size_bytes: 123,
            ..
        }
    ));
    assert!(matches!(
        catalog.images[1].source,
        ImageSource::OfficialPage { .. }
    ));
    Ok(())
}

#[test]
fn forged_signature_changed_byte_or_other_key_are_refused() -> Result<(), Box<dyn std::error::Error>>
{
    let ((key, public), (other, fallback)) = (pair(1)?, pair(2)?);
    let bytes = manifest(1, NOW + 1, &debian());
    assert_eq!(
        check(&bytes, &other, &[public], 0),
        Err(CatalogError::BadSignature)
    );
    assert!(check(&bytes, &other, &[public, fallback], 0).is_ok());

    let signature = key.sign(&bytes);
    let mut change = bytes.clone();
    change[20] ^= 1;
    let trust = Trust {
        keys: &[public],
        now_unix: NOW,
        seen_sequence: 0,
    };
    assert_eq!(
        verify(&change, signature.as_ref(), &trust),
        Err(CatalogError::BadSignature)
    );
    assert_eq!(verify(&bytes, &[], &trust), Err(CatalogError::BadSignature));
    assert_eq!(check(&bytes, &key, &[], 0), Err(CatalogError::BadSignature));
    Ok(())
}

#[test]
fn unreadable_clock_refuses_a_catalog_that_may_be_expired() -> Result<(), Box<dyn std::error::Error>>
{
    let (key, public) = pair(1)?;
    let bytes = manifest(1, NOW + 1, &debian());
    let signature = key.sign(&bytes);
    let trust = Trust {
        keys: &[public],
        now_unix: 0,
        seen_sequence: 0,
    };
    assert_eq!(
        verify(&bytes, signature.as_ref(), &trust),
        Err(CatalogError::NoClock)
    );
    Ok(())
}

#[test]
fn expired_old_or_future_format_are_refused_even_signed() -> Result<(), Box<dyn std::error::Error>>
{
    let (key, public) = pair(1)?;
    assert!(matches!(
        check(&manifest(1, NOW, &debian()), &key, &[public], 0),
        Err(CatalogError::Expired { .. })
    ));
    assert!(matches!(
        check(&manifest(4, NOW + 1, &debian()), &key, &[public], 5),
        Err(CatalogError::Rollback {
            sequence: 4,
            seen: 5
        })
    ));
    let future = br#"{"schema_version":3,"something_else":true}"#;
    assert_eq!(
        check(future, &key, &[public], 0),
        Err(CatalogError::UnsupportedVersion(3))
    );
    assert!(matches!(
        check(b"not json", &key, &[public], 0),
        Err(CatalogError::Unreadable(_))
    ));
    Ok(())
}

struct TempDir(PathBuf);

impl TempDir {
    fn new(name: &str) -> Self {
        Self(std::env::temp_dir().join(format!("bonk-catalog-{name}-{}", std::process::id())))
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn server(manifest_bytes: Vec<u8>, signature: Vec<u8>) -> impl Fn(&str) -> Result<Vec<u8>, String> {
    move |url: &str| {
        Ok(if url.ends_with(".sig") {
            signature.clone()
        } else {
            manifest_bytes.clone()
        })
    }
}

#[test]
fn copy_serves_when_the_network_fails_never_when_the_file_is_refused()
-> Result<(), Box<dyn std::error::Error>> {
    let (key, public) = pair(1)?;
    let dir = TempDir::new("copy");
    let bytes = manifest(5, NOW + 1, &debian());
    let signature = key.sign(&bytes).as_ref().to_vec();
    let good = server(bytes.clone(), signature.clone());
    let offline = |_: &str| Err("cut".to_owned());
    let read = |now, fetch: &dyn Fn(&str) -> Result<Vec<u8>, String>| {
        load("https://c/", &dir.0, now, &[public], fetch)
    };

    assert!(matches!(
        read(NOW, &offline),
        Err(CatalogError::Unavailable(_))
    ));
    assert!(!read(NOW, &good)?.saved_copy);
    assert!(read(NOW, &offline)?.saved_copy);

    let mut f = bytes.clone();
    f[20] ^= 1;
    let forged = server(f, signature.clone());
    assert_eq!(read(NOW, &forged), Err(CatalogError::BadSignature));

    let older = manifest(4, NOW + 1, &debian());
    let s3 = key.sign(&older).as_ref().to_vec();
    let rolled_back = server(older, s3);
    assert!(matches!(
        read(NOW, &rolled_back),
        Err(CatalogError::Rollback { .. })
    ));

    assert!(matches!(
        read(NOW + 1, &offline),
        Err(CatalogError::Expired { .. })
    ));
    Ok(())
}

#[test]
fn forged_logo_is_dropped() -> Result<(), Box<dyn std::error::Error>> {
    let dir = TempDir::new("logo");
    let content = b"<svg/>".to_vec();
    let sha = hex(digest(&SHA256, &content).as_ref());
    let family = |sha: String| Family {
        id: "ubuntu".to_owned(),
        name: "Ubuntu".to_owned(),
        category: None,
        icon: "icons/ubuntu.svg".to_owned(),
        icon_sha256: sha,
        parent: None,
        homepage: None,
        icon_source: None,
        uses: Vec::new(),
        ram_mb: None,
        ram_source: None,
        not_affiliated_with: None,
    };
    let fetch = move |_: &str| Ok(content.clone());
    assert_eq!(
        icon_path("https://c/", &dir.0, &family("0".repeat(64)), &fetch),
        None
    );
    let path = icon_path("https://c/", &dir.0, &family(sha.clone()), &fetch);
    assert!(path.is_some_and(|p| p.is_file()));
    let offline = |_: &str| Err("cut".to_owned());
    let path = icon_path("https://c/", &dir.0, &family(sha.clone()), &offline);
    std::fs::write(path.ok_or("cached")?, b"<svg>other</svg>")?;
    assert_eq!(
        icon_path("https://c/", &dir.0, &family(sha.clone()), &offline),
        None
    );
    let refetched = icon_path("https://c/", &dir.0, &family(sha), &fetch);
    assert_eq!(std::fs::read(refetched.ok_or("fetched again")?)?, b"<svg/>");
    Ok(())
}

fn with_grub(grub: &str) -> Vec<u8> {
    let mut bytes = manifest(1, NOW + 1, &debian());
    bytes.truncate(bytes.len() - 1);
    bytes.extend(format!(r#","grub":{grub}}}"#).into_bytes());
    bytes
}

fn grub(efi_path: &str) -> String {
    grub_with(efi_path, "grub/2.14/bios/core.img")
}

fn grub_with(efi_path: &str, core_path: &str) -> String {
    let (a, b) = ("a".repeat(64), "b".repeat(64));
    format!(
        r#"{{"version":"2.14","released":"2026-01-14","build":"6e330c761ee82877","efi":{{"x86_64":{{"path":"{efi_path}","sha256":"{a}","size_bytes":1}}}},"bios":{{"boot":{{"path":"grub/2.14/bios/boot.img","sha256":"{a}","size_bytes":512}},"core":{{"path":"{core_path}","sha256":"{a}","size_bytes":4}}}},"source":{{"path":"grub/2.14/grub-2.14.tar.xz","sha256":"{b}","size_bytes":2}},"source_signature":{{"path":"grub/2.14/grub-2.14.tar.xz.sig","sha256":"{b}","size_bytes":3}}}}"#
    )
}

#[test]
fn grub_entry_reads_and_stays_in_the_catalog_folder() -> Result<(), Box<dyn std::error::Error>> {
    let (key, public) = pair(1)?;
    let catalog = check(&manifest(1, NOW + 1, &debian()), &key, &[public], 0)?;
    assert_eq!(catalog.grub, None);
    let catalog = check(
        &with_grub(&grub("grub/2.14/BOOTX64.EFI")),
        &key,
        &[public],
        0,
    )?;
    let entry = catalog.grub.ok_or("no grub entry")?;
    assert_eq!(entry.efi["x86_64"].path, "grub/2.14/BOOTX64.EFI");
    assert_eq!(
        entry.bios.map(|bios| bios.core.path).as_deref(),
        Some("grub/2.14/bios/core.img")
    );
    for path in [
        "../BOOTX64.EFI",
        "/BOOTX64.EFI",
        "https://other/BOOTX64.EFI",
    ] {
        for entry_json in [grub(path), grub_with("grub/2.14/BOOTX64.EFI", path)] {
            assert!(matches!(
                check(&with_grub(&entry_json), &key, &[public], 0),
                Err(CatalogError::InvalidGrub(_))
            ));
        }
    }
    Ok(())
}

#[test]
fn published_file_is_checked_then_cached() -> Result<(), String> {
    let dir = TempDir::new("asset");
    let content = b"MZ grub".to_vec();
    let asset = Asset {
        path: "grub/2.14/BOOTX64.EFI".to_owned(),
        sha256: hex(digest(&SHA256, &content).as_ref()),
        size_bytes: 7,
    };
    let wrong = |_: &str, _: u64| Ok(b"other".to_vec());
    assert!(asset_path("https://c/", &dir.0, "grub", &asset, &wrong).is_err());
    let served = |url: &str, limit: u64| {
        assert_eq!(url, "https://c/grub/2.14/BOOTX64.EFI");
        assert_eq!(limit, 7);
        Ok(content.clone())
    };
    let path = asset_path("https://c/", &dir.0, "grub", &asset, &served)?;
    assert_eq!(fs::read(&path).map_err(|e| e.to_string())?, content);
    let offline = |_: &str, _: u64| Err("cut".to_owned());
    assert_eq!(
        asset_path("https://c/", &dir.0, "grub", &asset, &offline)?,
        path
    );
    fs::write(&path, b"damaged").map_err(|e| e.to_string())?;
    assert!(asset_path("https://c/", &dir.0, "grub", &asset, &offline).is_err());
    Ok(())
}

#[test]
fn embedded_keys_are_distinct_and_refuse_a_test_signature() -> Result<(), Box<dyn std::error::Error>>
{
    assert_ne!(TRUSTED_KEYS[0], TRUSTED_KEYS[1]);
    let (key, _) = pair(1)?;
    assert_eq!(
        check(&manifest(1, NOW + 1, &debian()), &key, &TRUSTED_KEYS, 0),
        Err(CatalogError::BadSignature)
    );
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
    let family = |icon: &str| Family {
        id: "ubuntu".to_owned(),
        name: "Ubuntu".to_owned(),
        category: None,
        icon: icon.to_owned(),
        icon_sha256: "b".repeat(64),
        parent: None,
        homepage: None,
        icon_source: None,
        uses: Vec::new(),
        ram_mb: None,
        ram_source: None,
        not_affiliated_with: None,
    };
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

#[test]
fn saved_copy_reads_offline_and_stays_verified() -> Result<(), Box<dyn std::error::Error>> {
    let (key, public) = pair(1)?;
    let dir = TempDir::new("saved");
    assert!(matches!(
        saved(&dir.0, NOW, &[public]),
        Err(CatalogError::Unavailable(_))
    ));
    let bytes = manifest(5, NOW + 1, &debian());
    let signature = key.sign(&bytes).as_ref().to_vec();
    let loaded = load(
        "https://c/",
        &dir.0,
        NOW,
        &[public],
        &server(bytes.clone(), signature),
    )?;
    assert_eq!(saved(&dir.0, NOW, &[public])?, loaded.catalog);
    assert!(matches!(
        saved(&dir.0, NOW + 1, &[public]),
        Err(CatalogError::Expired { .. })
    ));
    let mut f = bytes;
    f[20] ^= 1;
    std::fs::write(dir.0.join(MANIFEST), f)?;
    assert_eq!(
        saved(&dir.0, NOW, &[public]),
        Err(CatalogError::BadSignature)
    );
    Ok(())
}
