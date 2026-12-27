// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use bonk_ops::job::BurnJob;
use clap::Parser;

use crate::grammar::{Cli, Command};

pub fn check_command_line(command: &str) -> Result<Vec<String>, String> {
    let words = split_words(command)?;
    Cli::try_parse_from(&words).map_err(|error| error.to_string())?;
    Ok(words)
}

pub fn check_args(args: &[String]) -> Result<(), String> {
    parsed(args).map(drop)
}

pub fn burn_job(args: &[String]) -> Result<BurnJob, String> {
    match parsed(args)?.command {
        Some(Command::Burn(burn)) => Ok(burn.job(burn.source.clone().unwrap_or_default())),
        _ => Err(format!("not a burn: {}", args.join(" "))),
    }
}

fn parsed(args: &[String]) -> Result<Cli, String> {
    Cli::try_parse_from(std::iter::once("bonk").chain(args.iter().map(String::as_str)))
        .map_err(|error| error.to_string())
}

pub(crate) fn split_words(line: &str) -> Result<Vec<String>, String> {
    let mut words = Vec::new();
    let mut current = String::new();
    let mut in_word = false;
    let mut quote: Option<char> = None;
    let mut chars = line.chars();
    while let Some(c) = chars.next() {
        match (quote, c) {
            (Some(q), c) if c == q => quote = None,
            (Some(_), c) => current.push(c),
            (None, '\\') => {
                current.push(chars.next().ok_or("trailing backslash")?);
                in_word = true;
            }
            (None, '\'' | '"') => {
                quote = Some(c);
                in_word = true;
            }
            (None, c) if c.is_whitespace() => {
                if in_word {
                    words.push(std::mem::take(&mut current));
                    in_word = false;
                }
            }
            (None, c) => {
                current.push(c);
                in_word = true;
            }
        }
    }
    if quote.is_some() {
        return Err("unclosed quote".to_owned());
    }
    if in_word {
        words.push(current);
    }
    Ok(words)
}
