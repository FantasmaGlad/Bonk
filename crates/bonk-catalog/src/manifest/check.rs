use bonk_core::vault::{VaultFamily, family_errors};

use super::CatalogError;
use super::verify::{check_entries, check_grub, parse};

/// The reader's rules without signature, expiry or sequence: what a publisher checks before signing.
/// A vault family the reader would leave out is a problem too.
#[must_use]
pub fn check_unsigned(manifest: &[u8]) -> Vec<String> {
    let catalog = match parse(manifest) {
        Ok(catalog) => catalog,
        Err(error) => return vec![error.to_string()],
    };
    let mut problems = Vec::new();
    if let Err(error) = check_entries(&catalog) {
        problems.push(error.to_string());
    }
    if let Some(Err(reason)) = catalog.grub.as_ref().map(check_grub) {
        problems.push(CatalogError::InvalidGrub(reason).to_string());
    }
    for value in &catalog.vault_families {
        match serde_json::from_value::<VaultFamily>(value.clone()) {
            Ok(family) => problems.extend(family_errors(&family)),
            Err(error) => problems.push(format!("vault family not read: {error}")),
        }
    }
    problems
}

#[cfg(test)]
mod tests {
    use super::check_unsigned;

    fn catalog(images: &str, vault_families: &str) -> Vec<u8> {
        let hash = "a".repeat(64);
        format!(
            r#"{{"schema_version":2,"sequence":1,"expires_unix":2,"families":[{{"id":"debian","name":"Debian","icon":"icons/debian.svg","icon_sha256":"{hash}"}}],"images":[{images}],"vault_families":[{vault_families}]}}"#
        )
        .into_bytes()
    }

    fn image(id: &str) -> String {
        let hash = "a".repeat(64);
        format!(
            r#"{{"id":"{id}","family":"debian","name":"Debian","version":"13","channel":"stable","released":"2026-01-10","edition":"netinst","arch":"x86_64","homepage":"https://www.debian.org/","url":"https://cdimage.debian.org/x.iso","sha256":"{hash}","size_bytes":1}}"#
        )
    }

    fn family(kernel: &str) -> String {
        format!(
            r#"{{"id":"q4os","name":"Q4OS","detect":[["{kernel}"]],"kernel":"{kernel}","initrd":"live/initrd.img","options":"boot=live findiso={{path}}"}}"#
        )
    }

    #[test]
    fn each_rule_of_the_reader_applies_without_a_signature() {
        let cases = [
            (
                catalog(&image("debian-13"), &family("live/vmlinuz-*")),
                None,
            ),
            (catalog(&image("debian-13"), ""), None),
            (catalog(&image("-debian"), ""), Some("identifier")),
            (
                catalog(&image("debian-13"), &family("live/*/vmlinuz")),
                Some("vault family q4os"),
            ),
            (
                catalog(&image("debian-13"), r#"{"id":1}"#),
                Some("vault family not read"),
            ),
            (
                br#"{"schema_version":3}"#.to_vec(),
                Some("newer version of Bonk"),
            ),
            (b"not json".to_vec(), Some("unreadable")),
        ];
        for (manifest, expected) in cases {
            let problems = check_unsigned(&manifest);
            match expected {
                None => assert!(problems.is_empty(), "{problems:?}"),
                Some(text) => assert!(
                    problems.iter().any(|problem| problem.contains(text)),
                    "{text}: {problems:?}"
                ),
            }
        }
    }
}
