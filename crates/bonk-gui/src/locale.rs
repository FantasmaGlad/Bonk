use bonk_hal::Lang;

/// `fr`, `fr-FR`, `fr_CA.UTF-8`: French. Anything else, or nothing: English, the CLI's language.
fn from_locale(locale: Option<&str>) -> Lang {
    let primary = locale
        .and_then(|name| name.split(['-', '_', '.']).next())
        .unwrap_or_default();
    if primary.eq_ignore_ascii_case("fr") {
        Lang::Fr
    } else {
        Lang::En
    }
}

pub(crate) fn detect() -> Lang {
    from_locale(sys_locale::get_locale().as_deref())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn french_recognized_and_english_by_default() {
        for name in ["fr", "fr-FR", "fr_CA.UTF-8", "FR"] {
            assert_eq!(from_locale(Some(name)), Lang::Fr, "{name}");
        }
        for name in ["en-US", "de_DE", "C", "POSIX", "free", ""] {
            assert_eq!(from_locale(Some(name)), Lang::En, "{name}");
        }
        assert_eq!(from_locale(None), Lang::En);
    }
}
