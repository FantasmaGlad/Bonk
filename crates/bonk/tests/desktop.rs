// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

#![cfg(target_os = "linux")]

mod support;

use std::path::PathBuf;
use std::process::Command;

const METAINFO: &str = include_str!("../assets/app.bonk_os.bonk.metainfo.xml");
const DESKTOP: &str = include_str!("../assets/bonk.desktop");
const TOKENS: &str = include_str!("../assets/design/tokens.json");

fn asset(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("assets")
        .join(name)
}

fn accepted_by(tool: &str, args: &[&str], file: &str) {
    if !support::tool_available(tool) {
        return;
    }
    let output = Command::new(tool)
        .args(args)
        .arg(asset(file))
        .env("LC_ALL", "C")
        .output();
    assert!(
        output.as_ref().is_ok_and(|o| o.status.success()),
        "{file}: {output:?}"
    );
}

fn all_between<'a>(text: &'a str, start: &str, end: &str) -> Vec<&'a str> {
    text.split(start)
        .skip(1)
        .filter_map(|rest| rest.split(end).next())
        .collect()
}

fn desktop_values(key: &str) -> Vec<&'static str> {
    DESKTOP
        .lines()
        .filter_map(|line| line.strip_prefix(key)?.strip_prefix('='))
        .flat_map(|values| values.split_terminator(';'))
        .collect()
}

#[test]
fn the_metainfo_passes_the_appstream_validator() {
    accepted_by(
        "appstreamcli",
        &["validate", "--strict", "--no-net"],
        "app.bonk_os.bonk.metainfo.xml",
    );
}

#[test]
fn the_desktop_entries_pass_their_validator() {
    for file in ["bonk.desktop", "bonk-link.desktop"] {
        accepted_by("desktop-file-validate", &[], file);
    }
}

#[test]
fn the_metainfo_and_the_desktop_entry_describe_one_application() {
    assert_eq!(
        all_between(METAINFO, "<launchable type=\"desktop-id\">", "<"),
        ["bonk.desktop"]
    );
    assert_eq!(
        all_between(METAINFO, "<category>", "<"),
        desktop_values("Categories")
    );
    assert_eq!(
        all_between(METAINFO, "<keyword>", "<"),
        desktop_values("Keywords")
    );
    assert_eq!(
        all_between(METAINFO, "<keyword xml:lang=\"fr\">", "<"),
        desktop_values("Keywords[fr]")
    );
    assert_eq!(
        all_between(METAINFO, "<summary>", "<"),
        desktop_values("Comment")
    );
    assert_eq!(
        all_between(METAINFO, "<summary xml:lang=\"fr\">", "<"),
        desktop_values("Comment[fr]")
    );
}

#[test]
fn the_brand_colors_come_from_the_design_tokens() {
    let tokens: serde_json::Value = serde_json::from_str(TOKENS).unwrap_or_default();
    for scheme in ["light", "dark"] {
        let opening = format!("<color type=\"primary\" scheme_preference=\"{scheme}\">");
        assert_eq!(
            all_between(METAINFO, &opening, "<"),
            [tokens[scheme]["accent_soft"].as_str().unwrap_or_default()]
        );
    }
}

#[test]
fn the_metainfo_opens_with_the_version_of_the_workspace() {
    let releases = all_between(METAINFO, "<release version=\"", "\"");
    assert_eq!(releases.first(), Some(&env!("CARGO_PKG_VERSION")));
}

#[test]
fn every_release_links_its_page_and_tells_its_changes_in_both_languages() {
    let releases = all_between(METAINFO, "<release version=\"", "</release>");
    assert!(!releases.is_empty());
    for release in releases {
        let version = release.split('"').next().unwrap_or_default();
        let page = format!(
            "<url type=\"details\">{}/releases/tag/v{version}</url>",
            env!("CARGO_PKG_REPOSITORY")
        );
        assert!(release.contains(&page), "{version}: {page}");
        let english = all_between(release, "<p>", "</p>").len();
        let french = all_between(release, "<p xml:lang=\"fr\">", "</p>").len();
        assert!(english > 0 && english == french, "{version}");
    }
}

#[test]
fn screenshots_come_from_the_website_in_a_light_and_a_dark_version() {
    let images = all_between(METAINFO, "<image type=\"source\"", "</image>");
    let names: Vec<&str> = images
        .iter()
        .filter_map(|image| image.split_once("https://bonk-os.app/screenshots/"))
        .map(|(_, name)| name)
        .collect();
    assert_eq!(names.len(), images.len(), "{images:?}");
    for name in names.iter().filter_map(|n| n.strip_suffix("-light.png")) {
        assert!(
            names.contains(&format!("{name}-dark.png").as_str()),
            "{name}"
        );
    }
}
