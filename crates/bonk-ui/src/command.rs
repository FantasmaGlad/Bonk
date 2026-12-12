use bonk_core::format::table::TableKind;
use bonk_ops::config_file::PROXY_PAUSED;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ViewOptions {
    pub show_internal: bool,
    pub allow_virtual: bool,
    pub show_all: bool,
    pub offline: bool,
    pub incognito: bool,
    pub notify: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WriteView<'a> {
    pub image: &'a str,
    /// Hex hash, or path or address of a checksum file; empty: none.
    pub hash: &'a str,
    pub raw: bool,
    /// MBR for a Windows drive, the `bonk write` default; GPT otherwise.
    pub mbr: bool,
    /// An internal disk, confirmed in the window: `bonk write` requires `--force` for it.
    pub force: bool,
    pub file_name: Option<&'a str>,
    pub hybrid: bool,
    pub catalog_id: Option<&'a str>,
    pub anyway: bool,
}

impl Default for WriteView<'_> {
    fn default() -> Self {
        Self {
            image: "",
            hash: "",
            raw: false,
            mbr: TableKind::WINDOWS_DEFAULT == TableKind::Mbr,
            force: false,
            file_name: None,
            hybrid: false,
            catalog_id: None,
            anyway: false,
        }
    }
}

impl<'a> WriteView<'a> {
    #[must_use]
    pub fn image(image: &'a str) -> Self {
        Self {
            image,
            ..Self::default()
        }
    }

    #[must_use]
    pub fn arguments(&self) -> Vec<String> {
        let mut arguments = match self.catalog_id {
            Some(id) => vec!["--image".to_owned(), id.to_owned()],
            None => self.given_source(),
        };
        if self.raw {
            arguments.push("--mode".to_owned());
            arguments.push("raw".to_owned());
        } else if self.hybrid {
            arguments.push("--mode".to_owned());
            arguments.push("hybrid".to_owned());
        }
        if !self.mbr {
            arguments.push("--table".to_owned());
            arguments.push("gpt".to_owned());
        }
        if self.force {
            arguments.push("--force".to_owned());
        }
        if self.anyway && self.catalog_id.is_some() {
            arguments.push("--anyway".to_owned());
        }
        arguments
    }

    fn given_source(&self) -> Vec<String> {
        let mut source = vec![self.image.trim().to_owned()];
        let hash = self.hash.trim();
        if !hash.is_empty() {
            source.push(
                if bonk_catalog::is_sha256(hash) {
                    "--sha256"
                } else {
                    "--sha256-file"
                }
                .to_owned(),
            );
            source.push(hash.to_owned());
        }
        if let Some(name) = self.file_name {
            source.push("--file-name".to_owned());
            source.push(name.to_owned());
        }
        source
    }
}

#[must_use]
pub fn cache_list_args() -> Vec<String> {
    ["cache", "list", "--json"].map(str::to_owned).into()
}

#[must_use]
pub fn info_args(image: &str) -> Vec<String> {
    vec!["info".to_owned(), image.to_owned(), "--json".to_owned()]
}

#[must_use]
pub fn cache_clean_args(sha256: &str) -> Vec<String> {
    ["cache", "clean", sha256, "--json"]
        .map(str::to_owned)
        .into()
}

#[must_use]
pub fn config_set_args(key: &str, value: &str) -> Vec<String> {
    ["config", "set", key, value].map(str::to_owned).into()
}

/// Without a value: `bonk config set` reads it from standard input, never from the arguments other users see.
#[must_use]
pub fn config_set_from_stdin_args(key: &str) -> Vec<String> {
    ["config", "set", key].map(str::to_owned).into()
}

#[must_use]
pub fn proxy_pause_args(paused: bool) -> Vec<String> {
    config_set_args(PROXY_PAUSED, if paused { "true" } else { "false" })
}

/// Saving or removing the proxy from the window means using it: a pause left over must not hide it.
#[must_use]
pub fn proxy_unpause_args() -> Vec<String> {
    config_reset_args(PROXY_PAUSED)
}

#[must_use]
pub fn config_reset_args(key: &str) -> Vec<String> {
    ["config", "reset", key].map(str::to_owned).into()
}

#[must_use]
pub fn network_check_args() -> Vec<String> {
    ["network", "check", "--json"].map(str::to_owned).into()
}

#[must_use]
pub fn equivalent_commands(
    options: ViewOptions,
    selected: Option<&str>,
    write: Option<WriteView<'_>>,
) -> Vec<String> {
    let mut flags = String::new();
    if options.show_internal {
        flags.push_str(" --show-internal");
    }
    if options.allow_virtual {
        flags.push_str(" --allow-virtual");
    }
    let mut list = format!("bonk list{flags}");
    if options.show_all {
        list.push_str(" --all");
    }
    let mut commands = vec![list];
    if let Some(id) = selected {
        commands.push(format!("bonk info {}{flags}", shell_quote(id)));
        if let Some(write) = write.filter(|write| !write.image.trim().is_empty()) {
            let arguments: String = write
                .arguments()
                .iter()
                .map(|argument| format!(" {}", shell_quote(argument)))
                .collect();
            commands.push(format!(
                "bonk write {}{arguments} --yes{flags}",
                shell_quote(id)
            ));
        }
    }
    commands
}

/// Quotes what would not be a safe shell word (POSIX; in PowerShell single quotes do the same).
pub(crate) fn shell_quote(text: &str) -> String {
    let safe = !text.is_empty()
        && text
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "-_.:/=+@,".contains(c));
    if safe {
        text.to_owned()
    } else {
        format!("'{}'", text.replace('\'', "'\\''"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_view() {
        assert_eq!(
            equivalent_commands(ViewOptions::default(), None, None),
            ["bonk list"]
        );
    }

    #[test]
    fn options_and_selection() {
        let options = ViewOptions {
            show_internal: true,
            allow_virtual: true,
            show_all: true,
            offline: false,
            incognito: false,
            notify: false,
        };
        assert_eq!(
            equivalent_commands(options, Some("usb-SanDisk_Cruzer_4C53-0:0"), None),
            [
                "bonk list --show-internal --allow-virtual --all",
                "bonk info usb-SanDisk_Cruzer_4C53-0:0 --show-internal --allow-virtual",
            ]
        );
    }

    #[test]
    fn id_to_protect() {
        assert_eq!(shell_quote("usb drive"), "'usb drive'");
        assert_eq!(shell_quote("it's"), "'it'\\''s'");
        assert_eq!(shell_quote("a;rm -rf"), "'a;rm -rf'");
        assert_eq!(shell_quote(""), "''");
        assert_eq!(shell_quote("nvme-eui.0025"), "nvme-eui.0025");
    }
}

#[cfg(test)]
mod tests_write {
    use super::*;

    #[test]
    fn write_appears_with_an_image_and_a_selection() {
        let options = ViewOptions {
            show_internal: true,
            ..ViewOptions::default()
        };
        assert_eq!(
            equivalent_commands(
                options,
                Some("usb-a"),
                Some(WriteView::image("/home/u/Mes images/debian.iso"))
            ),
            [
                "bonk list --show-internal",
                "bonk info usb-a --show-internal",
                "bonk write usb-a '/home/u/Mes images/debian.iso' --yes --show-internal",
            ]
        );
        assert_eq!(
            equivalent_commands(
                ViewOptions::default(),
                None,
                Some(WriteView::image("x.img"))
            )
            .len(),
            1
        );
        assert_eq!(
            equivalent_commands(
                ViewOptions::default(),
                Some("usb-a"),
                Some(WriteView::image("  "))
            )
            .len(),
            2
        );
    }

    #[test]
    fn hash_and_mode_go_into_the_command() {
        let hex = "a".repeat(64);
        let view = WriteView {
            image: "https://a.org/x.iso",
            hash: &hex,
            raw: true,
            mbr: true,
            force: false,
            file_name: None,
            hybrid: false,
            catalog_id: None,
            anyway: false,
        };
        let commands = equivalent_commands(ViewOptions::default(), Some("usb-a"), Some(view));
        assert_eq!(
            commands[2],
            format!("bonk write usb-a https://a.org/x.iso --sha256 {hex} --mode raw --yes")
        );
        let view = WriteView {
            image: "x.iso",
            hash: "https://a.org/SHA256SUMS",
            raw: false,
            mbr: false,
            force: false,
            file_name: None,
            hybrid: false,
            catalog_id: None,
            anyway: true,
        };
        assert_eq!(
            view.arguments(),
            [
                "x.iso",
                "--sha256-file",
                "https://a.org/SHA256SUMS",
                "--table",
                "gpt"
            ]
        );
    }

    #[test]
    fn a_catalog_image_goes_by_its_id_without_address_hash_or_name() {
        let view = WriteView {
            hash: "aa",
            file_name: Some("GLF-OS-STABLE.iso"),
            hybrid: true,
            catalog_id: Some("glf-os-stable"),
            ..WriteView::image("https://share.example/files/686/download")
        };
        let commands = equivalent_commands(ViewOptions::default(), Some("usb-a"), Some(view));
        assert_eq!(
            commands[2],
            "bonk write usb-a --image glf-os-stable --mode hybrid --yes"
        );
        assert_eq!(
            crate::event::write_args("usb-a", view, ViewOptions::default(), None)[..4],
            ["write", "usb-a", "--image", "glf-os-stable"]
        );
    }

    #[test]
    fn confirmed_internal_disk_carries_force_like_the_launched_command() {
        let view = WriteView {
            force: true,
            ..WriteView::image("x.iso")
        };
        let commands = equivalent_commands(ViewOptions::default(), Some("ata-a"), Some(view));
        assert_eq!(commands[2], "bonk write ata-a x.iso --force --yes");
        assert!(
            crate::event::write_args("ata-a", view, ViewOptions::default(), None)
                .contains(&"--force".to_owned())
        );
    }
}
