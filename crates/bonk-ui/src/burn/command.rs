// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use crate::command::shell_quote;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BurnView<'a> {
    pub image: &'a str,
    pub hash: &'a str,
    pub catalog_id: Option<&'a str>,
    pub erase: bool,
    pub test: bool,
    pub speed: Option<u16>,
    pub copies: u16,
    pub verify: bool,
    pub anyway: bool,
}

impl BurnView<'_> {
    #[must_use]
    pub fn arguments(&self) -> Vec<String> {
        let mut arguments = match self.catalog_id {
            Some(id) => vec!["--image".to_owned(), id.to_owned()],
            None => self.given_file(),
        };
        if self.anyway && self.catalog_id.is_some() {
            arguments.push("--anyway".to_owned());
        }
        arguments.extend(self.options());
        arguments
    }

    fn options(&self) -> Vec<String> {
        let mut options = Vec::new();
        if self.erase {
            options.push("--erase".to_owned());
        }
        if self.test {
            options.push("--test".to_owned());
        }
        if let Some(speed) = self.speed {
            options.extend(["--speed".to_owned(), speed.to_string()]);
        }
        if self.copies != 1 {
            options.extend(["--copies".to_owned(), self.copies.to_string()]);
        }
        if !self.verify {
            options.push("--no-verify".to_owned());
        }
        options
    }

    fn given_file(&self) -> Vec<String> {
        let mut file = vec![self.image.trim().to_owned()];
        let hash = self.hash.trim();
        if !hash.is_empty() {
            file.extend(["--sha256".to_owned(), hash.to_owned()]);
        }
        file
    }
}

#[must_use]
pub fn burn_args(drive_id: &str, view: BurnView<'_>, proxy: Option<&str>) -> Vec<String> {
    let mut args = vec!["burn".to_owned(), drive_id.to_owned()];
    args.extend(view.arguments());
    args.extend(["--yes", "--progress", "json"].map(str::to_owned));
    if let Some(proxy) = proxy {
        args.extend(["--proxy".to_owned(), proxy.to_owned()]);
    }
    args
}

#[must_use]
pub fn equivalent_command(drive_id: &str, view: BurnView<'_>) -> String {
    let arguments: String = view
        .arguments()
        .iter()
        .map(|argument| format!(" {}", shell_quote(argument)))
        .collect();
    format!("bonk burn {}{arguments} --yes", shell_quote(drive_id))
}
