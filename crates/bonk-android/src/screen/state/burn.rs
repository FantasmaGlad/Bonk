use bonk_ops::job::DriveInfo;
use bonk_ui::burn::text as words;
use bonk_ui::model::{Model, WriteState};
use serde_json::{Value, json};

use super::menu::menu_state;
use super::panel::{advanced_button, pick_label};

pub(super) fn burn_draft_state(model: &Model, drive: &DriveInfo) -> Value {
    let WriteState::Draft {
        image,
        hash,
        chosen,
        ..
    } = &model.write
    else {
        return Value::Null;
    };
    let lang = model.lang;
    let elapsed = chosen.elapsed();
    let refusal = model.burn_refusal(image, hash);
    json!({
        "kind": "burn_draft",
        "title": words::title(lang),
        "image_line": bonk_ui::recap::image_line(lang, &model.catalog, image),
        "drive_line": words::drive_line(lang, drive),
        "disc_line": words::disc_line(lang, drive),
        "warning": words::warning(lang, model.burn.erase),
        "menu": menu_state(model),
        "advanced": model.advanced,
        "advanced_button": advanced_button(model),
        "pick": pick_label(lang),
        "hash": hash,
        "hash_hint": words::hash_hint(lang),
        "erase": model.burn.erase,
        "erase_label": words::erase_label(lang),
        "button": words::button(lang, elapsed, image.trim().is_empty()),
        "enabled": model.write_ready(image, elapsed) && refusal.is_none(),
        "refusal": refusal,
    })
}
