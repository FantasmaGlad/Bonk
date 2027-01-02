// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use super::*;
use crate::catalog::{Choice, ChoiceSource};
use crate::event::{Event, Outcome};
use crate::model::{Effect, Message};

pub(crate) fn debian() -> System {
    let download = |id: &str| Choice {
        id: id.to_owned(),
        name: "Debian".to_owned(),
        version: "13".to_owned(),
        channel: bonk_catalog::manifest::Channel::Stable,
        edition: None,
        label: "13".to_owned(),
        end_of_life: false,
        note: None,
        source: ChoiceSource::Download {
            url: format!("https://d/{id}.iso"),
            sha256: "ab".repeat(32),
            size_bytes: 3_000_000_000,
            file_name: None,
            hybrid: false,
        },
        desktop: Some("gnome".to_owned()),
        media: "usb".to_owned(),
        arch: "x86_64".to_owned(),
        boot: None,
        routes: bonk_catalog::search::Routes {
            drive: true,
            vault: true,
            disc: true,
            size_bytes: None,
        },
    };
    let dvd = Choice {
        id: "debian-dvd".to_owned(),
        source: ChoiceSource::OfficialPage("https://www.debian.org/".to_owned()),
        ..download("debian-dvd")
    };
    System {
        id: String::new(),
        name: "Debian".to_owned(),
        uses: vec!["office".to_owned()],
        base: Some("debian".to_owned()),
        icon: None,
        choices: vec![download("debian-live"), dvd],
        not_affiliated_with: None,
    }
}

fn browse(message: BrowseMessage, model: &mut Model) -> Effects {
    model.update(Message::Browse(message))
}

#[test]
fn tab_reads_the_catalog_once_and_never_offline() {
    let mut model = Model::default();
    assert_eq!(
        browse(BrowseMessage::Open, &mut model),
        [Effect::LoadCatalog { proxy: None }]
    );
    assert_eq!(model.screen, Screen::Catalog);
    assert!(browse(BrowseMessage::Open, &mut model).is_empty());
    let mut offline = Model {
        offline: true,
        ..Model::default()
    };
    assert!(browse(BrowseMessage::Open, &mut offline).is_empty());
    assert_eq!(offline.screen, Screen::Main);
}

#[test]
fn writing_a_variant_returns_to_disks_with_the_requested_image() {
    let mut model = Model {
        catalog: CatalogState::Ready(vec![debian()]),
        ..Model::default()
    };
    let _ = browse(BrowseMessage::Open, &mut model);
    let _ = browse(BrowseMessage::OpenSystem("Debian".to_owned()), &mut model);
    assert_eq!(
        model.catalog_focus_order(),
        [
            Focus::CloseCatalog,
            Focus::CloseSystem,
            Focus::Variant("debian-live".to_owned()),
            Focus::Download("debian-live".to_owned())
        ]
    );
    let _ = browse(BrowseMessage::Write("debian-dvd".to_owned()), &mut model);
    assert_eq!(
        model.screen,
        Screen::Catalog,
        "an official page is not written"
    );
    let _ = browse(BrowseMessage::Write("debian-live".to_owned()), &mut model);
    assert_eq!(model.screen, Screen::Main);
    assert_eq!(model.requested.as_deref(), Some("debian-live"));
    assert_eq!(model.browse.opened, None);
}

#[test]
fn closing_a_system_gives_focus_back_to_its_card() {
    let mut model = Model {
        catalog: CatalogState::Ready(vec![debian()]),
        ..Model::default()
    };
    let _ = browse(BrowseMessage::OpenSystem("Debian".to_owned()), &mut model);
    let _ = browse(BrowseMessage::CloseSystem, &mut model);
    assert_eq!(model.focus, Some(Focus::System("Debian".to_owned())));
    assert_eq!(model.opened_system(), None);
}

fn on_debian_page() -> Model {
    let mut model = Model {
        catalog: CatalogState::Ready(vec![debian()]),
        ..Model::default()
    };
    let _ = browse(BrowseMessage::Open, &mut model);
    let _ = browse(BrowseMessage::OpenSystem("Debian".to_owned()), &mut model);
    model
}

#[test]
fn downloading_a_variant_stays_on_its_page_one_at_a_time() {
    let mut model = on_debian_page();
    assert!(browse(BrowseMessage::Download("debian-dvd".to_owned()), &mut model).is_empty());
    assert_eq!(
        browse(
            BrowseMessage::Download("debian-live".to_owned()),
            &mut model
        ),
        [Effect::RunDownload(download_args("debian-live", None))]
    );
    assert_eq!(model.screen, Screen::Catalog);
    assert!(
        browse(
            BrowseMessage::Download("debian-live".to_owned()),
            &mut model
        )
        .is_empty()
    );
    let _ = browse(BrowseMessage::DownloadEvent(Event::Started(7)), &mut model);
    assert_eq!(
        browse(BrowseMessage::CancelDownload, &mut model),
        [Effect::CancelWrite(7)]
    );
    assert!(
        model
            .browse
            .download
            .as_ref()
            .is_some_and(DownloadState::running)
    );
    let _ = browse(BrowseMessage::DismissDownload, &mut model);
    assert!(
        model
            .browse
            .download
            .as_ref()
            .is_some_and(DownloadState::running),
        "a running download does not close"
    );
}

#[test]
fn kept_image_refreshes_the_library() {
    let mut model = on_debian_page();
    let _ = browse(
        BrowseMessage::Download("debian-live".to_owned()),
        &mut model,
    );
    let done = Outcome::Downloaded {
        path: "/c/debian-live.iso".to_owned(),
        bytes: 3,
    };
    assert_eq!(
        browse(
            BrowseMessage::DownloadEvent(Event::Finished(done.clone())),
            &mut model
        ),
        [Effect::ListKept]
    );
    assert_eq!(
        model.browse.download,
        Some(DownloadState::Finished {
            id: "debian-live".to_owned(),
            outcome: done
        })
    );
    let _ = browse(BrowseMessage::DismissDownload, &mut model);
    assert_eq!(model.browse.download, None);
}

#[test]
fn download_goes_through_tor_when_chosen() {
    assert!(
        download_args("x", Some("socks5h://127.0.0.1:9050"))
            .windows(2)
            .any(|pair| pair == ["--proxy", "socks5h://127.0.0.1:9050"])
    );
}

#[test]
fn command_result_reads_as_a_kept_image() {
    let line = r#"{"schema_version":1,"event":"result","download":{"id":"x","path":"/c/x.iso","sha256":"ab","bytes":3,"already_kept":false}}"#;
    assert_eq!(
        crate::event::parse_line(line),
        Some(Event::Finished(Outcome::Downloaded {
            path: "/c/x.iso".to_owned(),
            bytes: 3
        }))
    );
}

#[test]
fn in_incognito_a_download_goes_through_tor() {
    let tor = "socks5h://127.0.0.1:9050";
    let mut model = on_debian_page();
    let _ = model.update(Message::TorDetected(Some(tor.to_owned())));
    let _ = model.update(Message::ToggleTor(true));
    let download = BrowseMessage::Download("debian-live".to_owned());
    let effects = browse(download, &mut model);
    assert!(
        matches!(&effects[..], [Effect::RunDownload(args)] if args.ends_with(
            &["--proxy-is-tor", "--proxy", tor].map(str::to_owned)
        )),
        "{effects:?}"
    );
}

#[test]
fn a_download_asked_to_stop_ends_as_stopped_however_its_process_ends() {
    let mut model = Model {
        catalog: CatalogState::Ready(vec![debian()]),
        ..Model::default()
    };
    let _ = browse(BrowseMessage::OpenSystem("Debian".to_owned()), &mut model);
    let _ = browse(
        BrowseMessage::Download("debian-live".to_owned()),
        &mut model,
    );
    assert!(browse(BrowseMessage::CancelDownload, &mut model).is_empty());
    assert_eq!(
        browse(BrowseMessage::DownloadEvent(Event::Started(9)), &mut model),
        [Effect::CancelWrite(9)]
    );
    let killed = crate::event::parse_failure("", "signal: 15 (SIGTERM)");
    let _ = browse(
        BrowseMessage::DownloadEvent(Event::Finished(killed)),
        &mut model,
    );
    assert!(matches!(
        &model.browse.download,
        Some(DownloadState::Finished { outcome: Outcome::Failed { code: Some(code), .. }, .. }) if code == "E4003"
    ));
}
