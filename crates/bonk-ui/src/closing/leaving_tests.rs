// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use std::time::Duration;

use bonk_core::write::Phase;
use bonk_hal::Lang;

use super::tests::{asked, asks, download, ended, model, vault, writing};
use super::*;
use crate::event::Event;
use crate::model::Nav;
use crate::vault::VaultMessage;

fn aged(model: &mut Model, age: Duration) {
    if let Closing::Stopping { since } = &mut model.closing {
        *since = Instant::now().checked_sub(age).unwrap_or(*since);
    }
}

fn says(model: &Model) -> String {
    model
        .close_dialog()
        .map_or_else(String::new, |dialog| dialog.text)
}

const BURN: [&str; 2] = ["A BURN IS RUNNING", "UNE GRAVURE EST EN COURS"];
const BURNING: [&str; 2] = [
    "This disc is being burned: it is not interrupted. Bonk stops when it ends.",
    "Ce disque est en cours de gravure : elle ne s'interrompt pas. Bonk s'arrête à la fin.",
];

#[test]
fn closing_during_a_burn_says_what_becomes_of_the_disc() {
    use Phase::{Close, Erase, Insert, Source, Verify, Write};
    let burning = |phases: &'static [Phase], texts| {
        asks(|model| writing(model, Some(7), phases, true), BURN, texts);
    };
    burning(
        &[Source],
        [
            "Closing cancels it. The disc has not been changed yet.",
            "Fermer l'annule. Le disque n'a pas encore été modifié.",
        ],
    );
    for phases in [&[Source, Write][..], &[Source, Erase], &[Write, Close]] {
        burning(phases, BURNING);
    }
    burning(
        &[Write, Close, Verify],
        [
            "The image is burned; closing stops its check.",
            "L'image est gravée ; fermer arrête son contrôle.",
        ],
    );
    burning(
        &[Write, Verify, Insert],
        [
            "Closing cancels the copies left. The discs already burned stay as they are.",
            "Fermer annule les copies restantes. Les disques déjà gravés restent tels quels.",
        ],
    );
    asks(
        |model| {
            writing(model, Some(7), &[Source, Write], true);
            model.writing.test = true;
        },
        BURN,
        [
            "This is a test burn: nothing is burned on the disc. It is not interrupted: Bonk stops when it ends.",
            "C'est une gravure d'essai : rien n'est gravé sur le disque. Elle ne s'interrompt pas : Bonk s'arrête à la fin.",
        ],
    );
}

#[test]
fn a_burn_is_awaited_whatever_the_number_of_requests() {
    let mut model = asked(|model| writing(model, Some(7), &[Phase::Write], true));
    assert_eq!(
        model.update(Message::CancelAndClose),
        [Effect::CancelWrite(7)]
    );
    let _ = model.update(Message::StopSent(7));
    for age in [PATIENCE, SILENCE, SILENCE * 30] {
        aged(&mut model, age);
        assert_eq!(model.update(Message::CloseRequested), []);
        assert_eq!(says(&model), BURNING[0]);
    }
    assert_eq!(model.update(Message::Write(ended())), [Effect::Exit]);
}

#[test]
fn the_button_of_a_burn_is_held_with_its_reason() {
    for (lang, label, line) in [
        (Lang::En, "Cancel", BURNING[0]),
        (Lang::Fr, "Annuler", BURNING[1]),
    ] {
        let mut model = model(lang);
        writing(&mut model, Some(7), &[Phase::Source, Phase::Write], true);
        assert_eq!(model.plugged_note(Job::Write), line);
        assert_eq!(model.cancel_label(Job::Write), label);
        model.focus = Some(Focus::Action);
        assert_eq!(model.update(Message::Nav(Nav::Activate)), [], "held");
        assert!(!model.stopping(Job::Write));
        model.writing.see(Phase::Verify);
        assert_ne!(model.plugged_note(Job::Write), line);
        assert_eq!(
            model.update(Message::Nav(Nav::Activate)),
            [Effect::CancelWrite(7)],
            "the read-back stops"
        );
    }
}

#[test]
fn a_work_born_while_closing_never_starts() {
    let mut model = asked(download);
    model.vault = VaultState::Ready {
        disk_id: "usb-a".to_owned(),
        images: Vec::new(),
    };
    model.selected = Some("usb-a".to_owned());
    let _ = model.update(Message::CancelAndClose);
    let picked = VaultMessage::Picked(Some("/isos/arch.iso".into()));
    assert_eq!(model.update(Message::Vault(picked)), []);
    assert!(!model.vault.is_busy());
    assert!(model.write_hold().is_some() && model.vault_hold().is_some());
    assert!(model.download_hold().is_some());
}

#[test]
fn every_running_work_must_have_received_its_stop() {
    let mut model = asked(|model| {
        writing(model, Some(7), &[Phase::Write], false);
        download(model);
    });
    let _ = model.update(Message::CancelAndClose);
    aged(&mut model, PATIENCE);
    let _ = model.update(Message::StopSent(7));
    assert_eq!(model.update(Message::CloseRequested), [], "one is not told");
    let _ = model.update(Message::StopSent(42));
    assert_eq!(model.update(Message::CloseRequested), [], "not its process");
    let _ = model.update(Message::StopSent(9));
    assert_eq!(model.update(Message::CloseRequested), [Effect::Exit]);

    let mut untold = asked(|model| vault(model, VaultAction::Add));
    let _ = untold.update(Message::CancelAndClose);
    untold.stops.clear();
    aged(&mut untold, PATIENCE);
    assert_eq!(untold.update(Message::CloseRequested), [], "never asked");
}

#[test]
fn closing_stops_the_vault() {
    let mut model = asked(|model| vault(model, VaultAction::Add));
    assert_eq!(
        model.update(Message::CancelAndClose),
        [Effect::CancelWrite(8)]
    );
}

#[test]
fn after_two_minutes_without_an_answer_a_second_request_quits() {
    use VaultAction::{Add, Prepare, Update};
    for (lang, action, left) in [
        (Lang::En, Update, "GRUB will then have to be updated again."),
        (
            Lang::Fr,
            Update,
            "GRUB sera alors à mettre à jour de nouveau.",
        ),
        (Lang::En, Add, "the image will then have to be added again."),
        (Lang::Fr, Add, "l'image sera alors à ajouter de nouveau."),
        (
            Lang::En,
            Prepare,
            "this drive will then have to be done again in full.",
        ),
        (
            Lang::Fr,
            Prepare,
            "ce support sera alors à refaire en entier.",
        ),
    ] {
        for told in [true, false] {
            let mut stuck = model(lang);
            vault(&mut stuck, action);
            let _ = stuck.update(Message::CloseRequested);
            let _ = stuck.update(Message::CancelAndClose);
            if told {
                let _ = stuck.update(Message::StopSent(8));
            }
            if action == Update {
                aged(&mut stuck, SILENCE - Duration::from_secs(5));
                assert_eq!(stuck.update(Message::CloseRequested), []);
            }
            if told && action != Update {
                continue;
            }
            aged(&mut stuck, SILENCE);
            assert!(says(&stuck).ends_with(left), "{}", says(&stuck));
            assert_eq!(stuck.update(Message::CloseRequested), [Effect::Exit]);
        }
    }
    let mut untold = asked(|model| writing(model, Some(7), &[Phase::Write], false));
    let _ = untold.update(Message::CancelAndClose);
    aged(&mut untold, SILENCE);
    assert!(says(&untold).ends_with("this drive will then have to be done again in full."));
    assert_eq!(untold.update(Message::CloseRequested), [Effect::Exit]);
}

#[test]
fn a_silent_stop_names_what_does_not_answer() {
    use Phase::{Authorize, Download, Source, Write};
    let drive = [
        "The drive does not answer. Close again to quit now; the stop goes on in the background.",
        "Le disque ne répond pas. Fermez de nouveau pour quitter maintenant ; l'arrêt continue en arrière-plan.",
    ];
    let window = [
        "The authorization window of the system is waiting: answer it or close it. Close Bonk again to quit now; the stop goes on in the background.",
        "La fenêtre d'autorisation du système attend : répondez-y ou fermez-la. Fermez de nouveau Bonk pour quitter maintenant ; l'arrêt continue en arrière-plan.",
    ];
    let network = [
        "The network does not answer. Close again to quit now; the stop goes on in the background.",
        "Le réseau ne répond pas. Fermez de nouveau pour quitter maintenant ; l'arrêt continue en arrière-plan.",
    ];
    let cases: [(&[Phase], [&str; 2]); 3] = [
        (&[Authorize, Write], drive),
        (&[Source, Authorize], window),
        (&[Download], network),
    ];
    for (phases, lines) in cases {
        for (lang, line) in [Lang::En, Lang::Fr].into_iter().zip(lines) {
            let mut model = model(lang);
            writing(&mut model, Some(7), phases, false);
            let _ = model.update(Message::CloseRequested);
            let _ = model.update(Message::CancelAndClose);
            let _ = model.update(Message::StopSent(7));
            aged(&mut model, PATIENCE);
            assert_eq!(says(&model), line);
        }
    }
    let mut fetching = asked(download);
    let _ = fetching.update(Message::CancelAndClose);
    let _ = fetching.update(Message::StopSent(9));
    aged(&mut fetching, PATIENCE);
    assert_eq!(says(&fetching), network[0]);
}

#[test]
fn a_vault_that_only_downloads_grub_has_changed_nothing() {
    for action in [VaultAction::Prepare, VaultAction::Update] {
        let fetching = |model: &mut Model| {
            vault(model, action);
            let step = Event::Progress {
                phase: Phase::Download,
                done: 0,
                total: None,
                rate: 0.0,
                copy: None,
            };
            let _ = model.update(Message::Vault(VaultMessage::Event(step)));
        };
        asks(
            fetching,
            [
                "A VAULT ACTION IS RUNNING",
                "UNE ACTION SUR LE COFFRE EST EN COURS",
            ],
            [
                "Closing cancels it. The drive has not been changed yet.",
                "Fermer l'annule. Le disque n'a pas encore été modifié.",
            ],
        );
        let mut model = asked(fetching);
        let _ = model.update(Message::CancelAndClose);
        let _ = model.update(Message::StopSent(8));
        aged(&mut model, PATIENCE);
        assert_eq!(model.update(Message::CloseRequested), [Effect::Exit]);
    }
}

#[test]
fn an_update_awaiting_the_authorization_has_changed_nothing() {
    let waiting = |model: &mut Model| {
        vault(model, VaultAction::Update);
        let step = Event::Progress {
            phase: Phase::Authorize,
            done: 0,
            total: None,
            rate: 0.0,
            copy: None,
        };
        let _ = model.update(Message::Vault(VaultMessage::Event(step)));
    };
    let mut model = asked(waiting);
    assert_eq!(
        says(&model),
        "Closing cancels it. The drive has not been changed yet."
    );
    let _ = model.update(Message::CancelAndClose);
    let _ = model.update(Message::StopSent(8));
    aged(&mut model, PATIENCE);
    assert!(says(&model).starts_with("The authorization window of the system is waiting"));
    assert_eq!(model.update(Message::CloseRequested), [Effect::Exit]);
}

#[test]
fn the_focus_of_before_comes_back_with_the_window() {
    let mut model = model(Lang::En);
    writing(&mut model, Some(7), &[Phase::Write], false);
    model.focus = Some(Focus::Action);
    let _ = model.update(Message::CloseRequested);
    assert_eq!(model.focus, Some(Focus::KeepGoing));
    let _ = model.update(Message::KeepGoing);
    assert_eq!(model.focus, Some(Focus::Action));
}
