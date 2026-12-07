/// A name from the network or the catalog must not escape the cache directory: one path segment, not
/// encoded. On Windows a colon names a drive (`C:x.iso`) or a stream of another file.
#[must_use]
pub fn is_plain_file_name(name: &str) -> bool {
    !name.is_empty()
        && name != "."
        && name != ".."
        && !name.contains(['/', '%', '\\', '\0', ':'])
        && !name.chars().any(char::is_control)
}

#[must_use]
pub fn file_name(url: &str) -> Option<&str> {
    let path = url.split(['?', '#']).next()?;
    let (_, after_scheme) = path.split_once("://")?;
    let (_, path) = after_scheme.split_once('/')?;
    path.rsplit('/')
        .next()
        .filter(|name| is_plain_file_name(name))
}

#[must_use]
pub fn download_name<'a>(url: &'a str, given: Option<&'a str>) -> Option<&'a str> {
    match given {
        Some(name) => is_plain_file_name(name).then_some(name),
        None => file_name(url),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn url_file_name_stays_inside_the_folder() {
        assert_eq!(
            file_name("https://a.org/x/debian.iso?y=1#z"),
            Some("debian.iso")
        );
        for url in [
            "https://a.org/",
            "https://a.org",
            "https://a.org/x/..",
            "https://a.org/x/%2e%2e%2fetc",
            "https://a.org/a\\b",
            "https://a.org/C:x.iso",
        ] {
            assert_eq!(file_name(url), None, "{url}");
        }
    }

    #[test]
    fn catalog_name_wins_over_the_url_name() {
        let share = "https://kdrive.example/share/files/686/download";
        assert_eq!(download_name(share, None), Some("download"));
        assert_eq!(
            download_name(share, Some("GLF-OS-STABLE.iso")),
            Some("GLF-OS-STABLE.iso")
        );
        for refused in [
            "", ".", "..", "a/b", "a\\b", "%2e", "a\u{0}b", "a\nb", "C:x.iso", "a.iso:s",
        ] {
            assert_eq!(download_name(share, Some(refused)), None, "{refused:?}");
        }
    }
}
