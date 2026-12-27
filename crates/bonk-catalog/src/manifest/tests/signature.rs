// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use super::*;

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
