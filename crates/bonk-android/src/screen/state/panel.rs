// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use bonk_core::write::Phase;
use bonk_ui::burn::text::copy_line;
use bonk_ui::model::{Model, WriteState};
use bonk_ui::report::Report;
use bonk_ui::stop::Job;
use bonk_ui::text;
use bonk_ui::vault::VaultWords;
use serde_json::{Value, json};

use super::burn::burn_draft_state;
use super::menu::menu_state;

pub(in crate::screen) fn panel_state(model: &Model) -> Value {
    let lang = model.lang;
    match &model.write {
        WriteState::Idle => Value::Null,
        WriteState::Draft { .. } if !model.draft_shown() => Value::Null,
        WriteState::Draft { disk_id, .. } => match model.drive(disk_id) {
            Some(drive) => burn_draft_state(model, drive),
            None => draft_state(model),
        },
        WriteState::Running {
            phase,
            done,
            total,
            rate,
            copy,
            ..
        } => {
            let (line, fraction) = text::progress(lang, *phase, *done, *total, *rate);
            json!({
                "kind": "running",
                "image": model.writing.image,
                "target": model.writing.target,
                "note": model.plugged_note(Job::Write),
                "disc": copy.map(|copy| copy_line(lang, copy)),
                "awaits_disc": *phase == Phase::Insert,
                "line": line,
                "fraction": fraction,
                "cancel": model.cancel_label(Job::Write),
                "cancel_enabled": !model.stopping(Job::Write),
            })
        }
        WriteState::Finished { outcome, .. } => json!({
            "kind": "finished",
            "report": report_state(&Report::of_write(lang, outcome, &model.writing)),
            "close": lang.pick("Close", "Fermer"),
        }),
    }
}

fn report_state(report: &Report) -> Value {
    json!({
        "title": report.title,
        "state": report.state,
        "next": report.next,
        "details": report.details,
    })
}

pub(super) fn pick_label(lang: bonk_hal::Lang) -> &'static str {
    lang.pick("Choose the image...", "Choisir l'image...")
}

pub(super) fn advanced_button(model: &Model) -> &'static str {
    if model.advanced {
        model.lang.pick(
            "Hide the manual image and options",
            "Masquer l'image manuelle et les options",
        )
    } else {
        model
            .lang
            .pick("Other image or options...", "Autre image ou options...")
    }
}

fn draft_state(model: &Model) -> Value {
    let lang = model.lang;
    let WriteState::Draft {
        disk_id,
        image,
        hash,
        raw,
        mbr,
        chosen,
    } = &model.write
    else {
        return Value::Null;
    };
    let elapsed = chosen.elapsed();
    let empty = image.trim().is_empty();
    let disk = model.disks.iter().find(|disk| &disk.id == disk_id);
    json!({
        "kind": "draft",
        "title": lang.pick("WRITE AN IMAGE TO THIS DISK", "ÉCRIRE UNE IMAGE SUR CE DISQUE"),
        "summary": disk.map(|disk| bonk_ui::recap::disk_line(lang, disk)),
        "image_line": model.image_line(image),
        "boot_line": model.boot_line(),
        "warning": bonk_ui::recap::warning(lang),
        "anyway": model.anyway_warning(),
        "menu": menu_state(model),
        "advanced": model.advanced,
        "advanced_button": advanced_button(model),
        "image": if model.chosen_on_device(image).is_some() { "" } else { image.as_str() },
        "image_hint": lang.pick("https:// address of the image", "Adresse https:// de l'image"),
        "pick": pick_label(lang),
        "hash": hash,
        "hash_hint": lang.pick("SHA-256 hash (required for an address)", "Empreinte SHA-256 (exigée pour une adresse)"),
        "raw": raw,
        "raw_label": lang.pick(
            "Write the bytes as they are, without refusing a non-bootable image",
            "Écrire les octets tels quels, sans refuser une image non amorçable",
        ),
        "mbr": mbr,
        "mbr_label": lang.pick(
            "Windows drive: MBR table, boots in BIOS and UEFI up to 2 TiB (unchecked: GPT, UEFI only)",
            "Clé Windows : table MBR, démarre en BIOS et en UEFI jusqu'à 2 Tio (décochée : GPT, UEFI seul)",
        ),
        "button": text::write_button(lang, elapsed, empty),
        "enabled": model.write_ready(),
        "refusal": model.write_refusal(),
        "vault_button": VaultWords::new(lang).open,
        "vault_enabled": model.vault_hold().is_none(),
    })
}
