// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use bonk_core::write::Phase;
use bonk_hal::{Lang, format_size};
use bonk_ui::model::Model;
use bonk_ui::stop::Job;
use bonk_ui::text;
use bonk_ui::vault::{VaultAction, VaultState, VaultWords};
use serde_json::{Value, json};

fn vault_button(label: &str, action: &str, primary: bool) -> Value {
    json!({"label": label, "action": action, "primary": primary, "enabled": true})
}

fn held_button(label: &str, action: &str, primary: bool, allowed: bool) -> Value {
    let mut button = vault_button(label, action, primary);
    button["enabled"] = json!(allowed);
    button
}

type VaultBody = (Vec<String>, Option<f32>, Vec<Value>);

pub(in crate::screen) fn vault_state(model: &Model) -> Value {
    let lang = model.lang;
    let words = VaultWords::new(lang);
    let close = vault_button(lang.pick("Close", "Fermer"), "close", false);
    let mut images = Vec::new();
    let (lines, fraction, buttons): VaultBody = match &model.vault {
        VaultState::Closed => return Value::Null,
        VaultState::Busy {
            action,
            phase,
            done,
            total,
            rate,
            ..
        } => vault_busy(
            model,
            *action,
            phase.map(|phase| (phase, *done, *total, *rate)),
        ),
        VaultState::NotVault { .. } => vault_not_vault(model, &words, close),
        VaultState::Confirming { .. } => vault_confirming(model),
        VaultState::Ready { images: found, .. } => {
            images = image_rows(found, lang);
            vault_ready(model, &words, found.is_empty(), close)
        }
        VaultState::Finished { .. } => (
            model
                .vault_report()
                .map(|report| report.lines())
                .unwrap_or_default(),
            None,
            vec![vault_button("OK", "back", true)],
        ),
    };
    let lines: Vec<String> = model.vault_line().into_iter().chain(lines).collect();
    let asked = model.vault_confirmation();
    json!({
        "disk_id": model.vault.disk_id(),
        "stands": model.vault.stands(),
        "title": words.title,
        "busy": model.vault.is_busy(),
        "lines": lines,
        "warning": asked.and_then(|asked| asked.warning),
        "note": model.vault_note(),
        "fraction": fraction,
        "images": images,
        "buttons": buttons,
    })
}

fn vault_busy(
    model: &Model,
    action: VaultAction,
    progress: Option<(Phase, u64, Option<u64>, f64)>,
) -> VaultBody {
    let lang = model.lang;
    let mut lines = vec![VaultWords::busy(lang, action).to_owned()];
    let mut fraction = None;
    if let Some((phase, done, total, rate)) = progress {
        let (line, part) = text::progress(lang, phase, done, total, rate);
        lines.push(line);
        fraction = Some(part);
    }
    let cancel = (action != VaultAction::List).then(|| {
        let label = model.cancel_label(Job::Vault);
        held_button(label, "cancel", true, !model.stopping(Job::Vault))
    });
    if model.stopping(Job::Vault) {
        lines.push(model.plugged_note(Job::Vault).to_owned());
    }
    (lines, fraction, cancel.into_iter().collect())
}

fn vault_not_vault(model: &Model, words: &VaultWords, close: Value) -> VaultBody {
    let lines = vec![words.not_vault.to_owned(), words.secure_boot.to_owned()];
    if model.network_closed() {
        return (lines, None, vec![close]);
    }
    let allowed = model.vault_allows(VaultAction::Prepare);
    let prepare = held_button(words.prepare, "prepare", true, allowed);
    (lines, None, vec![prepare, close])
}

fn image_rows(found: &[(String, u64)], lang: Lang) -> Vec<Value> {
    found
        .iter()
        .map(|(name, size)| json!({"name": name, "size": format_size(*size, lang)}))
        .collect()
}

fn vault_ready(model: &Model, words: &VaultWords, empty: bool, close: Value) -> VaultBody {
    let lines = empty.then(|| words.empty.to_owned()).into_iter().collect();
    let allowed = |action| model.vault_allows(action);
    let add = held_button(words.add, "browse", true, allowed(VaultAction::Add));
    let mut buttons = vec![add];
    if !model.network_closed() {
        let free = allowed(VaultAction::Update);
        buttons.push(held_button(words.update, "update", false, free));
    }
    buttons.push(close);
    (lines, None, buttons)
}

fn vault_confirming(model: &Model) -> VaultBody {
    let asked = model.vault_confirmation();
    let mut buttons = Vec::new();
    if let Some(asked) = &asked {
        buttons.push(held_button(&asked.button, "confirm", true, asked.allowed));
    }
    let cancel = model.lang.pick("Cancel", "Annuler");
    buttons.push(vault_button(cancel, "back", false));
    let lines = asked.map(|asked| asked.lines).unwrap_or_default();
    (lines, None, buttons)
}
