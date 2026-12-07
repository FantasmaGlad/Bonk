use bonk_hal::Lang;
use bonk_ops::errors::lookup;

#[must_use]
pub fn technical(message: &str) -> String {
    let mut letters = message.chars();
    letters.next().map_or_else(String::new, |first| {
        first.to_uppercase().chain(letters).collect()
    })
}

/// In French the code follows the translated title and the engine's message closes the line; in English it
/// follows the message.
#[must_use]
pub fn failure_text(lang: Lang, code: Option<&str>, message: &str) -> String {
    let tag = code.map_or_else(String::new, |c| format!(" [{c}]"));
    match (lang, code.and_then(lookup).map(|entry| entry.title_fr)) {
        (Lang::En, _) => format!("FAILED: {message}{tag}"),
        (Lang::Fr, Some(title)) => format!("ÉCHEC : {title}{tag}. {}", technical(message)),
        (Lang::Fr, None) => format!("ÉCHEC{tag}. {}", technical(message)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn engine_message_follows_the_sentence_without_a_note_on_its_language() {
        assert_eq!(
            failure_text(Lang::Fr, Some("E3005"), "bad hash"),
            "ÉCHEC : L'empreinte de l'image ne correspond pas [E3005]. Bad hash"
        );
        assert_eq!(
            failure_text(Lang::En, Some("E3005"), "bad hash"),
            "FAILED: bad hash [E3005]"
        );
        assert_eq!(failure_text(Lang::Fr, None, "bad"), "ÉCHEC. Bad");
    }
}
