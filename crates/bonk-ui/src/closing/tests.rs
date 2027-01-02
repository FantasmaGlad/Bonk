// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use bonk_core::write::Phase;
use bonk_hal::Lang;

use super::*;
use crate::browse::{BrowseMessage, DownloadState};
use crate::event::{Event, Outcome};
use crate::vault::VaultMessage;
use crate::writing::Writing;

fn model(lang: Lang) -> Model {
    Model {
        lang,
        ..Model::default()
    }
}

fn writing(model: &mut Model, pid: Option<u32>, phases: &[Phase], burn: bool) {
    model.write = WriteState::Running {
        disk_id: "usb-a".to_owned(),
        pid,
        phase: Phase::Write,
        done: 0,
        total: None,
        rate: 0.0,
        copy: None,
    };
    model.writing = Writing::default();
    model.writing.name = "Test key".to_owned();
    model.writing.burn = burn;
    for phase in phases {
        model.writing.see(*phase);
    }
}

fn vault(model: &mut Model, action: VaultAction) {
    model.vault = VaultState::Busy {
        disk_id: "Test key".to_owned(),
        action,
        pid: Some(8),
        phase: None,
        done: 0,
        total: None,
        rate: 0.0,
    };
}

fn download(model: &mut Model) {
    model.browse.download = Some(DownloadState::Running {
        id: "debian-13".to_owned(),
        pid: Some(9),
        step: None,
    });
}

fn ended() -> Event {
    Event::Finished(Outcome::Failed {
        code: Some("E4003".to_owned()),
        message: "cancelled".to_owned(),
    })
}

fn asks(start: impl Fn(&mut Model), titles: [&str; 2], texts: [&str; 2]) {
    for (at, lang) in [Lang::En, Lang::Fr].into_iter().enumerate() {
        let mut model = model(lang);
        start(&mut model);
        assert_eq!(model.update(Message::CloseRequested), []);
        let Some(dialog) = model.close_dialog() else {
            panic!("no dialog: {}", texts[at]);
        };
        assert_eq!(
            (dialog.title, dialog.text.as_str()),
            (titles[at], texts[at])
        );
        assert!(dialog.choices.is_some());
        assert_eq!(model.focus, Some(Focus::KeepGoing));
    }
}

const WRITE: [&str; 2] = ["A WRITE IS RUNNING", "UNE ÉCRITURE EST EN COURS"];
const VAULT: [&str; 2] = [
    "A VAULT ACTION IS RUNNING",
    "UNE ACTION SUR LE COFFRE EST EN COURS",
];
const UNUSABLE: [&str; 2] = [
    "Closing cancels it and leaves Test key unusable until it is written again.",
    "Fermer l'annule et laisse Test key inutilisable jusqu'à une nouvelle écriture.",
];

#[test]
fn with_nothing_at_stake_the_window_closes_at_once() {
    assert_eq!(
        model(Lang::En).update(Message::CloseRequested),
        [Effect::Exit]
    );
    let mut reading = model(Lang::En);
    vault(&mut reading, VaultAction::List);
    assert_eq!(reading.update(Message::CloseRequested), [Effect::Exit]);
}

#[test]
fn closing_during_a_write_says_what_becomes_of_the_drive() {
    use Phase::{Authorize, Download, Source, Verify, Write};
    for phases in [&[Download][..], &[Source]] {
        asks(
            |model| writing(model, Some(7), phases, false),
            WRITE,
            [
                "Closing cancels it. The drive has not been changed yet.",
                "Fermer l'annule. Le disque n'a pas encore été modifié.",
            ],
        );
    }
    for phases in [&[][..], &[Source, Authorize], &[Authorize, Write]] {
        asks(
            |model| writing(model, Some(7), phases, false),
            WRITE,
            UNUSABLE,
        );
    }
    for phases in [&[Write, Verify][..], &[Write, Verify, Source]] {
        asks(
            |model| writing(model, Some(7), phases, false),
            WRITE,
            [
                "The image is written; closing stops its check.",
                "L'image est écrite ; fermer arrête son contrôle.",
            ],
        );
    }
    asks(
        |model| writing(model, Some(7), &[Write], true),
        ["A BURN IS RUNNING", "UNE GRAVURE EST EN COURS"],
        [
            "Closing cancels it: a write-once disc is then lost.",
            "Fermer l'annule : un disque inscriptible une seule fois est alors perdu.",
        ],
    );
}

#[test]
fn closing_during_a_vault_action_or_a_download_says_what_is_lost() {
    asks(|model| vault(model, VaultAction::Prepare), VAULT, UNUSABLE);
    asks(
        |model| vault(model, VaultAction::Add),
        VAULT,
        [
            "Closing cancels the copy; the images already on the vault stay.",
            "Fermer annule la copie ; les images déjà sur le coffre restent.",
        ],
    );
    asks(
        |model| vault(model, VaultAction::Update),
        VAULT,
        [
            "This step is not interrupted: Bonk closes when it ends.",
            "Cette étape ne s'interrompt pas : Bonk se fermera à la fin.",
        ],
    );
    asks(
        download,
        ["A DOWNLOAD IS RUNNING", "UN TÉLÉCHARGEMENT EST EN COURS"],
        [
            "Closing cancels it. What is received is kept: the next one resumes there.",
            "Fermer l'annule. Ce qui est reçu est gardé : le prochain reprendra là.",
        ],
    );
}

fn asked(start: impl Fn(&mut Model)) -> Model {
    let mut model = model(Lang::En);
    start(&mut model);
    let _ = model.update(Message::CloseRequested);
    model
}

#[test]
fn a_write_and_a_download_are_both_stopped_and_both_awaited() {
    let mut model = asked(|model| {
        writing(model, Some(7), &[Phase::Write], false);
        download(model);
    });
    assert_eq!(
        model.close_dialog().map(|dialog| dialog.title),
        Some(WRITE[0])
    );
    assert_eq!(
        model.update(Message::CancelAndClose),
        [Effect::CancelWrite(7), Effect::CancelWrite(9)]
    );
    let dialog = model.close_dialog();
    assert!(dialog.is_some_and(
        |dialog| dialog.choices.is_none() && dialog.text == "Stopping, then Bonk closes..."
    ));
    assert_eq!(model.update(Message::Write(ended())), []);
    let last = Message::Browse(BrowseMessage::DownloadEvent(ended()));
    assert_eq!(model.update(last), [Effect::Exit]);
}

#[test]
fn a_write_whose_process_is_not_known_yet_is_stopped_before_the_window_closes() {
    let mut model = asked(|model| writing(model, None, &[], false));
    assert_eq!(model.update(Message::CancelAndClose), []);
    wait(&mut model);
    assert_eq!(model.update(Message::CloseRequested), []);
    assert_eq!(
        model.update(Message::Write(Event::Started(7))),
        [Effect::CancelWrite(7)]
    );
    assert_eq!(model.update(Message::CloseRequested), [], "not sent yet");
    let _ = model.update(Message::StopSent(7));
    assert_eq!(model.update(Message::CloseRequested), [Effect::Exit]);
}

fn wait(model: &mut Model) {
    if let Closing::Stopping { since } = &mut model.closing {
        *since = since.checked_sub(PATIENCE).unwrap_or(*since);
    }
}

#[test]
fn a_second_request_leaves_only_after_the_screen_said_it() {
    let mut model = asked(|model| writing(model, Some(7), &[Phase::Write], false));
    let _ = model.update(Message::CancelAndClose);
    let _ = model.update(Message::StopSent(7));
    assert_eq!(model.update(Message::CloseRequested), []);
    wait(&mut model);
    assert!(model.close_dialog().is_some_and(|dialog| dialog.text
        == "The drive does not answer. Close again to quit now; the stop goes on in the background."));
    assert_eq!(model.update(Message::CloseRequested), [Effect::Exit]);
}

#[test]
fn an_update_of_grub_is_always_awaited() {
    let mut model = asked(|model| vault(model, VaultAction::Update));
    let _ = model.update(Message::CancelAndClose);
    let _ = model.update(Message::StopSent(8));
    wait(&mut model);
    assert!(model.close_dialog().is_some_and(
        |dialog| dialog.text == "This step is not interrupted: Bonk closes when it ends."
    ));
    assert_eq!(model.update(Message::CloseRequested), []);
    let end = Message::Vault(VaultMessage::Event(ended()));
    assert_eq!(model.update(end), [Effect::Exit]);
}

#[test]
fn work_that_ends_under_the_dialog_keeps_its_result_and_the_window() {
    let mut model = asked(|model| writing(model, Some(7), &[Phase::Write], false));
    assert_eq!(model.update(Message::Write(ended())), []);
    assert_eq!(model.close_dialog(), None);
    assert!(matches!(model.write, WriteState::Finished { .. }));
    assert_eq!(model.update(Message::CancelAndClose), []);
}

#[test]
fn the_dialog_keeps_the_keyboard_and_its_safe_button() {
    let fresh = || asked(|model| writing(model, Some(7), &[Phase::Write], false));
    for keys in [
        &[Nav::Activate][..],
        &[Nav::Escape],
        &[Nav::Next, Nav::Escape],
    ] {
        let mut model = fresh();
        for key in keys {
            assert_eq!(model.update(Message::Nav(*key)), []);
        }
        assert_eq!(model.close_dialog(), None, "{keys:?}");
        assert!(!model.stopping(Job::Write), "{keys:?}");
    }
    let mut model = fresh();
    let _ = model.update(Message::Loaded(Ok(Vec::new())));
    assert_eq!(model.focus, Some(Focus::KeepGoing));
    let _ = model.update(Message::Nav(Nav::Next));
    assert_eq!(
        model.update(Message::Nav(Nav::Activate)),
        [Effect::CancelWrite(7)]
    );
    assert_eq!(model.update(Message::Nav(Nav::Activate)), []);
}
