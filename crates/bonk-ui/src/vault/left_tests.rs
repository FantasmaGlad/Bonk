// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use bonk_hal::Lang;

use super::*;
use crate::model::Message;
use crate::report::Report;

fn running(lang: Lang, action: VaultAction) -> Model {
    Model {
        lang,
        vault: VaultState::Busy {
            disk_id: "usb-a".to_owned(),
            action,
            pid: None,
            phase: None,
            done: 0,
            total: None,
            rate: 0.0,
        },
        ..Model::default()
    }
}

fn tell(model: &mut Model, event: Event) -> Effects {
    model.update(Message::Vault(VaultMessage::Event(event)))
}

fn seen(phase: Phase) -> Event {
    Event::Progress {
        phase,
        done: 0,
        total: None,
        rate: 0.0,
        copy: None,
    }
}

fn failed(code: Option<&str>, message: &str) -> Event {
    Event::Finished(Outcome::Failed {
        code: code.map(str::to_owned),
        message: message.to_owned(),
    })
}

fn killed() -> Event {
    failed(
        Some("E4001"),
        "the write process stopped (signal: 15 (SIGTERM))",
    )
}

fn report(model: &Model) -> Report {
    model.vault_report().unwrap_or_else(|| panic!("no report"))
}

const UNCHANGED: [&str; 2] = [
    "The drive was not changed.",
    "Le disque n'a pas été modifié.",
];

#[test]
fn a_killed_process_says_the_state_of_the_vault() {
    use Phase::{Authorize, Download, Verify, Write};
    let cases: [(VaultAction, &[Phase], [&str; 2]); 6] = [
        (VaultAction::Prepare, &[Download], UNCHANGED),
        (
            VaultAction::Prepare,
            &[Download, Authorize],
            [
                "The vault is incomplete and will not start. Prepare it again before using it.",
                "Le coffre est incomplet et ne démarrera pas. Préparez-le de nouveau avant de l'utiliser.",
            ],
        ),
        (
            VaultAction::Add,
            &[Authorize, Write],
            [
                "The image was not added in full: add it again. The images already on the vault stay.",
                "L'image n'a pas été ajoutée en entier : ajoutez-la de nouveau. Les images déjà sur le coffre restent.",
            ],
        ),
        (
            VaultAction::Add,
            &[Authorize, Write, Verify],
            [
                "The image is on the vault but was not checked.",
                "L'image est sur le coffre, mais n'a pas été contrôlée.",
            ],
        ),
        (VaultAction::Update, &[Download], UNCHANGED),
        (
            VaultAction::Update,
            &[Download, Authorize],
            [
                "GRUB may be incomplete: update it again before starting from this vault.",
                "GRUB est peut-être incomplet : mettez-le à jour de nouveau avant de démarrer sur ce coffre.",
            ],
        ),
    ];
    for (action, phases, lines) in cases {
        for (lang, line) in [Lang::En, Lang::Fr].into_iter().zip(lines) {
            let mut model = running(lang, action);
            let _ = tell(&mut model, Event::Started(7));
            for phase in phases {
                let _ = tell(&mut model, seen(*phase));
            }
            let _ = tell(&mut model, killed());
            let report = report(&model);
            assert_eq!(report.state.as_deref(), Some(line), "{action:?} {phases:?}");
            assert_eq!(
                report.details,
                ["The write process stopped (signal: 15 (SIGTERM)) [E4001]"]
            );
        }
    }
}

#[test]
fn a_drive_unplugged_during_an_action_says_what_to_do_again() {
    for (action, line) in [
        (VaultAction::Prepare, "Prepare it again before using it."),
        (VaultAction::Add, "add it again."),
        (VaultAction::Update, "update it again before starting"),
    ] {
        let mut model = running(Lang::En, action);
        let _ = tell(&mut model, Event::Started(7));
        let _ = tell(&mut model, seen(Phase::Write));
        let _ = tell(&mut model, failed(Some("E4001"), "the drive disappeared"));
        let report = report(&model);
        let state = report.state.unwrap_or_default();
        assert!(state.contains(line), "{state}");
        assert_eq!(report.details, ["The drive disappeared [E4001]"]);
    }
}

#[test]
fn a_vault_whose_process_never_started_was_not_changed() {
    let mut model = running(Lang::En, VaultAction::Prepare);
    let _ = tell(&mut model, failed(None, "bonk: cannot start"));
    assert_eq!(report(&model).state.as_deref(), Some(UNCHANGED[0]));
}

#[test]
fn a_vault_stopped_before_it_could_listen_was_not_changed() {
    for (lang, title, line) in [
        (Lang::En, "STOPPED at your request.", UNCHANGED[0]),
        (Lang::Fr, "ARRÊTÉ à votre demande.", UNCHANGED[1]),
    ] {
        let mut model = running(lang, VaultAction::Prepare);
        assert_eq!(model.update(Message::Vault(VaultMessage::Cancel)), []);
        assert_eq!(
            tell(&mut model, Event::Started(7)),
            [Effect::CancelWrite(7)]
        );
        let _ = tell(&mut model, killed());
        let report = report(&model);
        assert_eq!(
            (report.title.as_str(), report.state.as_deref()),
            (title, Some(line))
        );
    }
}

#[test]
fn the_sentence_of_the_engine_is_kept_when_it_speaks() {
    let mut model = running(Lang::En, VaultAction::Prepare);
    let _ = tell(&mut model, Event::Started(7));
    let _ = tell(&mut model, seen(Phase::Authorize));
    let sentence = "cancelled after writing the table: the drive must be prepared again";
    let _ = tell(&mut model, failed(Some("E4003"), sentence));
    assert_eq!(
        report(&model).state.as_deref(),
        Some("Cancelled after writing the table: the drive must be prepared again")
    );
}

#[test]
fn a_stop_ends_with_its_vault_action() {
    let mut model = running(Lang::En, VaultAction::Add);
    let _ = tell(&mut model, Event::Started(7));
    let _ = model.update(Message::Vault(VaultMessage::Cancel));
    assert!(model.stopping(Job::Vault));
    let _ = tell(&mut model, failed(Some("E4003"), "cancelled"));
    assert!(!model.stopping(Job::Vault));
}

#[test]
fn an_action_that_writes_is_the_last_job_and_a_listing_is_not() {
    let started = |action| {
        let mut model = Model::default();
        let _ = model.run_vault("usb-a".to_owned(), action, None);
        model.last_job
    };
    assert_eq!(started(VaultAction::List), None);
    for action in [VaultAction::Prepare, VaultAction::Add, VaultAction::Update] {
        assert_eq!(started(action), Some(Job::Vault), "{action:?}");
    }
}
