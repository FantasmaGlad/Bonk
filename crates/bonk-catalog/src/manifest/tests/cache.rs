// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use ring::digest::{SHA256, digest};

use super::*;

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
    let family = |sha: String| ubuntu("icons/ubuntu.svg", sha);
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
