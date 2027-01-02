// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use bonk_hal::{Lang, format_size};

use crate::errors::technical;
use crate::event::{Outcome, VaultDone};

#[must_use]
pub fn message(lang: Lang, outcome: &Outcome) -> String {
    match outcome {
        Outcome::Done {
            bytes,
            verified,
            cache_kept,
            bios_boot,
            ..
        } => format!(
            "{} {} {}{}{}.",
            lang.pick("WRITE FINISHED:", "ÉCRITURE TERMINÉE :"),
            format_size(*bytes, lang),
            lang.pick("written", "écrits"),
            match (*verified, *cache_kept) {
                (false, _) => "",
                (true, false) => lang.pick(", read back and verified", ", relus et vérifiés"),
                (true, true) => lang.pick(
                    ", read back and verified (warning: system cache not dropped, the read-back may have read memory and not the drive)",
                    ", relus et vérifiés (avertissement : cache du système non vidé, la relecture a pu lire la mémoire et non le disque)",
                ),
            },
            if *bios_boot {
                lang.pick(", boots in BIOS and UEFI", ", démarre en BIOS et en UEFI")
            } else {
                ""
            },
        ),
        Outcome::Failed { message, .. } => technical(message),
        Outcome::Vault(done) => vault_message(lang, done),
        Outcome::Burned(done) => crate::burn::message(lang, done),
        Outcome::Downloaded { bytes, .. } => format!(
            "{} ({}).",
            lang.pick(
                "Image downloaded and checked, kept in the library",
                "Image téléchargée et contrôlée, gardée dans la bibliothèque"
            ),
            format_size(*bytes, lang)
        ),
    }
}

#[must_use]
pub fn vault_message(lang: Lang, done: &VaultDone) -> String {
    match done {
        VaultDone::Listed(images) => format!(
            "{} {}",
            images.len(),
            lang.pick("ISO image(s) on the vault.", "image(s) ISO sur le coffre.")
        ),
        VaultDone::Prepared => lang
            .pick(
                "VAULT READY: copy ISO images to it, or add them here.",
                "COFFRE PRÊT : copiez-y des images ISO, ou ajoutez-les ici.",
            )
            .to_owned(),
        VaultDone::Added { name, bytes } => format!(
            "{} {name} ({}), {}",
            lang.pick("ADDED:", "AJOUTÉE :"),
            format_size(*bytes, lang),
            lang.pick("read back and verified.", "relue et vérifiée.")
        ),
        VaultDone::Updated { changed: true } => lang
            .pick(
                "VAULT UPDATED: GRUB and the menu of the catalog, read back.",
                "COFFRE MIS À JOUR : GRUB et le menu du catalogue, relus.",
            )
            .to_owned(),
        VaultDone::Updated { changed: false } => lang
            .pick(
                "The vault is already up to date.",
                "Le coffre est déjà à jour.",
            )
            .to_owned(),
    }
}

pub(crate) fn done_details(lang: Lang, outcome: &Outcome) -> Vec<String> {
    let Outcome::Done {
        gpt_repaired,
        secure_boot,
        ..
    } = outcome
    else {
        return Vec::new();
    };
    let gpt = gpt_repaired.then(|| {
        lang.pick("Backup GPT repaired.", "GPT de secours réparé.")
            .to_owned()
    });
    let signer = secure_boot
        .as_ref()
        .map(|signer| secure_boot_sentence(lang, signer));
    gpt.into_iter().chain(signer).collect()
}

pub(crate) fn secure_boot_sentence(lang: Lang, signer: &bonk_core::pe::Signer) -> String {
    use bonk_core::pe::{PCA_2011, Signer, UEFI_CA_2023};
    let sentence = match (signer, lang) {
        (Signer::WindowsProductionPca2011, Lang::En) => format!(
            "loader with a certificate of {PCA_2011}: with Secure Boot, refused by a PC that revoked this certificate"
        ),
        (Signer::WindowsProductionPca2011, Lang::Fr) => format!(
            "chargeur portant un certificat de {PCA_2011} : avec Secure Boot, refusé par un PC qui a révoqué ce certificat"
        ),
        (Signer::WindowsUefiCa2023, Lang::En) => format!(
            "loader with a certificate of {UEFI_CA_2023}: with Secure Boot, refused by a PC whose firmware does not know this certificate"
        ),
        (Signer::WindowsUefiCa2023, Lang::Fr) => format!(
            "chargeur portant un certificat de {UEFI_CA_2023} : avec Secure Boot, refusé par un PC dont le micrologiciel ne connaît pas ce certificat"
        ),
        (Signer::MicrosoftUefiCa(names), Lang::En) => format!(
            "loader with a certificate of {}, Microsoft's third-party authority: with Secure Boot, accepted by a PC that trusts it, which some PCs turn off by default",
            names.join(" and ")
        ),
        (Signer::MicrosoftUefiCa(names), Lang::Fr) => format!(
            "chargeur portant un certificat de {}, l'autorité tierce de Microsoft : avec Secure Boot, accepté par un PC qui lui fait confiance, ce que certains PC désactivent par défaut",
            names.join(" et ")
        ),
        (Signer::Other(name), Lang::En) => {
            let name = Signer::shown(name);
            format!(
                "loader with a certificate of {name}: with Secure Boot, depends on what the PC accepts"
            )
        }
        (Signer::Other(name), Lang::Fr) => {
            let name = Signer::shown(name);
            format!(
                "chargeur portant un certificat de {name} : avec Secure Boot, dépend de ce que le PC accepte"
            )
        }
        (Signer::Unsigned, Lang::En) => {
            "unsigned loader: refused with Secure Boot active".to_owned()
        }
        (Signer::Unsigned, Lang::Fr) => {
            "chargeur non signé : refusé quand Secure Boot est actif".to_owned()
        }
    };
    match lang {
        Lang::En => format!("Secure Boot: {sentence}."),
        Lang::Fr => format!("Secure Boot : {sentence}."),
    }
}

#[cfg(test)]
mod tests {
    use bonk_core::pe::Signer;

    use super::*;

    fn shown(lang: Lang, outcome: &Outcome) -> String {
        let details = done_details(lang, outcome).join(" ");
        format!("{} {details}", message(lang, outcome))
    }

    fn windows(signer: Signer) -> Outcome {
        Outcome::Done {
            bytes: 7 << 30,
            verified: true,
            cache_kept: false,
            gpt_repaired: false,
            secure_boot: Some(signer),
            bios_boot: false,
            boots: false,
        }
    }

    #[test]
    fn secure_boot_sentence_follows_the_language() {
        let fr = shown(Lang::Fr, &windows(Signer::WindowsProductionPca2011));
        assert!(
            fr.contains("Secure Boot : chargeur portant un certificat de Microsoft Windows Production PCA 2011"),
            "{fr}"
        );
        let en = shown(Lang::En, &windows(Signer::WindowsProductionPca2011));
        assert!(
            en.contains(
                "Secure Boot: loader with a certificate of Microsoft Windows Production PCA 2011"
            ),
            "{en}"
        );
        assert!(!en.contains(" :"), "{en}");
        let unsigned = shown(Lang::Fr, &windows(Signer::Unsigned));
        assert!(unsigned.contains("chargeur non signé"), "{unsigned}");
    }

    #[test]
    fn key_that_also_boots_in_bios_says_so() {
        let line = serde_json::json!({
            "event": "result",
            "write": {"bytes": 1},
            "verify": {"bytes": 1},
            "gpt_repair": null,
            "extraction": {"signer": "unsigned", "firmware": ["uefi", "bios"]},
        })
        .to_string();
        let Some(crate::event::Event::Finished(done)) = crate::event::parse_line(&line) else {
            panic!("result not read");
        };
        assert!(matches!(
            done,
            Outcome::Done {
                bios_boot: true,
                ..
            }
        ));
        assert!(message(Lang::Fr, &done).contains("démarre en BIOS et en UEFI"));
        assert!(!message(Lang::En, &windows(Signer::Unsigned)).contains("BIOS"));
    }

    #[test]
    fn a_read_back_that_may_have_read_memory_says_so() {
        let done = |cache_dropped: bool| {
            let line = serde_json::json!({
                "event": "result",
                "write": {"bytes": 1},
                "verify": {"bytes": 1, "cache_dropped": cache_dropped},
                "gpt_repair": null,
            })
            .to_string();
            match crate::event::parse_line(&line) {
                Some(crate::event::Event::Finished(done)) => done,
                other => panic!("{other:?}"),
            }
        };
        let en = message(Lang::En, &done(false));
        assert!(
            en.contains("read back and verified (warning: system cache not dropped, the read-back may have read memory and not the drive)"),
            "{en}"
        );
        for lang in [Lang::En, Lang::Fr] {
            let dropped = message(lang, &done(true));
            assert!(!dropped.contains('('), "{dropped}");
        }
    }

    #[test]
    fn signer_reads_from_the_bonk_write_result() {
        for signer in [
            Signer::WindowsUefiCa2023,
            Signer::Other("Debian".to_owned()),
            Signer::Unsigned,
        ] {
            let line = serde_json::json!({
                "event": "result",
                "write": {"bytes": 1},
                "verify": {"bytes": 1},
                "gpt_repair": null,
                "extraction": {"signer": signer, "secure_boot": "english"},
            })
            .to_string();
            let parsed = crate::event::parse_line(&line);
            assert!(
                matches!(parsed, Some(crate::event::Event::Finished(Outcome::Done { secure_boot: Some(ref s), .. })) if *s == signer),
                "{line}"
            );
        }
    }

    #[test]
    fn signer_of_an_image_written_as_is_follows_the_language() {
        let shim = Signer::MicrosoftUefiCa(vec!["CA 2011".to_owned(), "CA 2023".to_owned()]);
        let line = serde_json::json!({
            "event": "result",
            "write": {"bytes": 1},
            "verify": null,
            "gpt_repair": null,
            "efi_loaders": [{"machine": "x86_64", "signer": shim}],
        })
        .to_string();
        let Some(crate::event::Event::Finished(done)) = crate::event::parse_line(&line) else {
            panic!("{line}");
        };
        assert!(shown(Lang::En, &done).contains("CA 2011 and CA 2023, Microsoft's third-party"));
        assert!(shown(Lang::Fr, &done).contains("CA 2011 et CA 2023, l'autorité tierce"));
    }

    #[test]
    fn a_name_of_the_certificate_cannot_drive_the_screen() {
        let signer = Signer::Other("Evil\u{1b}[2J\u{202e}CA".to_owned());
        for lang in [Lang::En, Lang::Fr] {
            let sentence = secure_boot_sentence(lang, &signer);
            assert!(sentence.contains(" Evil[2JCA"), "{sentence:?}");
        }
    }
}
