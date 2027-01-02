// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use bonk_hal::Lang;

use super::*;
use crate::event::{Event, Outcome, VaultDone};
use crate::hold::Hold;
use crate::library::{Kept, LibraryMessage, Listing};
use crate::model::{Effect, Message};
use crate::vault::{VaultAction, VaultMessage};

const DISK: &str = "usb-a";

fn long_ago() -> Instant {
    Instant::now() - WRITE_DELAY
}

fn drafted() -> Model {
    Model {
        lang: Lang::En,
        selected: Some(DISK.to_owned()),
        write: WriteState::Draft {
            disk_id: DISK.to_owned(),
            image: "/x.iso".to_owned(),
            hash: String::new(),
            raw: false,
            mbr: true,
            chosen: long_ago(),
        },
        ..Model::default()
    }
}

#[test]
fn what_brings_the_button_under_the_pointer_starts_the_delay_again() {
    let mut library = drafted();
    library.screen = Screen::Library;
    let mut vault = drafted();
    vault.vault = VaultState::NotVault {
        disk_id: DISK.to_owned(),
    };
    let mut finished = drafted();
    finished.vault = VaultState::Finished {
        disk_id: "usb-gone".to_owned(),
        outcome: Outcome::Vault(VaultDone::Prepared),
    };
    let mut menu = drafted();
    menu.menu_open = true;
    for (mut model, message) in [
        (library, Message::Library(LibraryMessage::Close)),
        (vault, Message::Vault(VaultMessage::Close)),
        (finished, Message::Vault(VaultMessage::Back)),
        (menu, Message::ToggleMenu),
        (drafted(), Message::ToggleDetails),
        (drafted(), Message::ImageSubmitted),
    ] {
        let asked = format!("{message:?}");
        let _ = model.update(message);
        assert_eq!(model.write_hold(), Some(Hold::Delay), "{asked}");
    }
    let mut model = drafted();
    let _ = model.update(Message::Copy);
    assert_eq!(model.write_hold(), None);
}

#[test]
fn a_vault_action_that_ends_above_the_button_starts_the_delay_again() {
    let mut model = drafted();
    model.vault = VaultState::Busy {
        disk_id: "usb-other".to_owned(),
        action: VaultAction::Add,
        pid: Some(8),
        phase: None,
        done: 0,
        total: None,
        rate: 0.0,
    };
    let ended = Event::Finished(Outcome::Failed {
        code: None,
        message: "the drive is full".to_owned(),
    });
    let _ = model.update(Message::Vault(VaultMessage::Event(ended)));
    assert!(matches!(model.vault, VaultState::Finished { .. }));
    assert_eq!(model.write_hold(), Some(Hold::Delay));
}

#[test]
fn a_question_counts_down_even_without_a_draft() {
    let mut model = Model {
        lang: Lang::En,
        ..Model::default()
    };
    assert!(!model.counts_down());
    model.vault = VaultState::Confirming {
        disk_id: DISK.to_owned(),
        action: VaultAction::Prepare,
        iso: None,
        asked: Instant::now(),
    };
    assert!(model.counts_down());
}

fn kept(sha256: &str) -> Kept {
    Kept {
        name: format!("{sha256}.iso"),
        sha256: sha256.to_owned(),
        bytes: 1,
        partial: false,
        modified: None,
        path: "/cache/x.iso".into(),
    }
}

#[test]
fn a_removal_waits_for_the_delay_after_the_one_before() {
    let remove = || Message::Library(LibraryMessage::Remove("bb".to_owned()));
    let mut model = Model::default();
    model.library.listing = Listing::Ready(vec![kept("bb")]);
    model.library.removing = Some("aa".to_owned());
    let _ = model.update(Message::Library(LibraryMessage::Removed(Ok(()))));
    assert!(model.counts_down());
    assert_eq!(model.update(remove()), []);
    model.library.removed = Some(long_ago());
    assert!(!model.counts_down());
    assert_eq!(
        model.update(remove()),
        [Effect::RemoveKept("bb".to_owned())]
    );
}
