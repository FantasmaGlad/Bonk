// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use bonk_core::write::Phase;

use super::*;

const UNCHANGED: [&str; 2] = [
    "The drive was not changed.",
    "Le disque n'a pas été modifié.",
];
const INCOMPLETE: [&str; 2] = [
    "The drive is incomplete and will not start. Write it again in full before using it.",
    "Le disque est incomplet et ne démarrera pas. Réécrivez-le en entier avant de l'utiliser.",
];
const UNCHECKED: [&str; 2] = [
    "The image is written but was not checked.",
    "L'image est écrite, mais n'a pas été contrôlée.",
];
const DIFFERENT: [&str; 2] = [
    "What was read back differs from the image: do not use this drive. Write it again; after two failures, change the USB port, then the drive.",
    "La relecture diffère de l'image : n'utilisez pas ce disque. Réécrivez-le ; après deux échecs, changez de port USB, puis de disque.",
];

fn after(phases: &[Phase]) -> Writing {
    let mut writing = Writing::waiting();
    writing.start();
    for phase in phases {
        writing.see(*phase);
    }
    writing
}

fn failed(code: Option<&str>) -> Outcome {
    Outcome::Failed {
        code: code.map(str::to_owned),
        message: "cancelled after 1300000000 bytes written".to_owned(),
    }
}

fn shows(writing: &Writing, code: Option<&str>, [en, fr]: [&str; 2]) {
    for (lang, expected) in [(Lang::En, en), (Lang::Fr, fr)] {
        let report = Report::of_write(lang, &failed(code), writing);
        assert_eq!(
            report.state.as_deref(),
            Some(expected),
            "{writing:?} {code:?}"
        );
        assert!(!report.title.contains("1300000000"), "{}", report.title);
        assert!(report.details[0].contains("1300000000"));
    }
}

#[test]
fn a_cancel_says_what_became_of_the_drive() {
    use Phase::{Authorize, Download, Flush, Source, Verify, Write};
    let cancelled = Some(CANCELLED);
    for (lang, title) in [
        (Lang::En, "STOPPED at your request."),
        (Lang::Fr, "ARRÊTÉ à votre demande."),
    ] {
        let report = Report::of_write(lang, &failed(cancelled), &after(&[Write]));
        assert_eq!(report.title, title);
        let plain = report.clone().explained(lang, &failed(cancelled));
        assert_eq!(plain, report, "nothing to explain");
    }
    for before in [
        &[Download][..],
        &[Download, Source],
        &[Source, Authorize],
        &[],
    ] {
        shows(&after(before), cancelled, UNCHANGED);
    }
    for during in [&[Authorize, Write][..], &[Write, Flush]] {
        shows(&after(during), cancelled, INCOMPLETE);
    }
    for reading in [&[Write, Flush, Verify][..], &[Write, Verify, Source]] {
        shows(&after(reading), cancelled, UNCHECKED);
    }
}

#[test]
fn a_different_read_back_forbids_the_drive() {
    shows(
        &after(&[Phase::Write, Phase::Verify]),
        Some("E4002"),
        DIFFERENT,
    );
}

#[test]
fn unchanged_is_said_only_when_proved() {
    use Phase::{Authorize, Source, Verify, Write};
    for code in ["E1003", "E2002", "E3001", "E4003", "E4004"] {
        shows(&after(&[Authorize]), Some(code), UNCHANGED);
        shows(&after(&[]), Some(code), UNCHANGED);
    }
    for (phases, code) in [
        (&[Authorize][..], Some("E4001")),
        (&[Authorize], None),
        (&[], Some("E4001")),
        (&[], None),
        (&[Authorize, Write], Some("E2002")),
        (&[Authorize, Write], Some("E3001")),
        (&[Write, Verify, Source], Some("E3005")),
        (&[Write, Verify], Some("E4001")),
        (&[Phase::Erase], Some("E4001")),
    ] {
        shows(&after(phases), code, INCOMPLETE);
    }
    shows(&Writing::waiting(), None, UNCHANGED);
    shows(&Writing::default(), Some("E4001"), INCOMPLETE);
}

#[test]
fn a_burn_speaks_of_its_disc() {
    let mut writing = after(&[Phase::Write]);
    writing.burn = true;
    let state =
        |writing: &Writing, code| Report::of_write(Lang::En, &failed(Some(code)), writing).state;
    assert!(
        state(&writing, CANCELLED).is_some_and(|state| state.starts_with("The disc is incomplete"))
    );
    assert!(state(&writing, "E4002").is_some_and(|state| state.contains("Burn another one")));
    writing.see(Phase::Insert);
    assert_eq!(
        state(&writing, CANCELLED),
        None,
        "the discs burned before stay good"
    );
}

#[test]
fn a_burn_that_ended_is_never_said_lost() {
    use Phase::{Close, Source, Verify, Write};
    for (phases, code) in [
        (&[Write, Close, Verify][..], CANCELLED),
        (&[Write, Close, Source], CANCELLED),
    ] {
        let mut writing = after(phases);
        writing.burn = true;
        shows(
            &writing,
            Some(code),
            [
                "The image is burned but was not checked.",
                "L'image est gravée, mais n'a pas été contrôlée.",
            ],
        );
    }
}

#[test]
fn a_disc_the_drive_cannot_read_back_is_not_to_be_used() {
    let mut writing = after(&[Phase::Write, Phase::Close, Phase::Verify]);
    writing.burn = true;
    shows(
        &writing,
        Some("E4001"),
        [
            "The disc is burned but the drive cannot read it back: do not use it. Burn another one.",
            "Le disque est gravé, mais le graveur ne peut pas le relire : ne l'utilisez pas. Gravez-en un autre.",
        ],
    );
    let killed = Outcome::Failed {
        code: Some("E4001".to_owned()),
        message: "the write process stopped (signal: 9)".to_owned(),
    };
    let report = Report::of_write(Lang::En, &killed, &writing);
    let unchecked = "The image is burned but was not checked.";
    assert_eq!(report.state.as_deref(), Some(unchecked));
}

#[test]
fn a_burn_that_failed_before_the_laser_lost_nothing() {
    for phases in [&[][..], &[Phase::Source]] {
        let mut writing = after(phases);
        writing.burn = true;
        for code in [None, Some("E4001"), Some(CANCELLED)] {
            shows(
                &writing,
                code,
                [
                    "The disc was not changed.",
                    "Le disque n'a pas été modifié.",
                ],
            );
        }
    }
}

#[test]
fn a_test_burn_says_that_nothing_was_burned() {
    for phases in [&[][..], &[Phase::Source], &[Phase::Write]] {
        let mut trial = after(phases);
        (trial.burn, trial.test) = (true, true);
        for code in [CANCELLED, "E4001"] {
            shows(
                &trial,
                Some(code),
                [
                    "This was a test burn: nothing was burned on the disc.",
                    "C'était une gravure d'essai : rien n'a été gravé sur le disque.",
                ],
            );
        }
    }
}

#[test]
fn only_an_image_known_to_start_gives_the_way_to_start() {
    let next = |fields: &str| {
        let line = format!(
            r#"{{"event":"result","write":{{"bytes":1}},"verify":{{"bytes":1}},"gpt_repair":null{fields}}}"#
        );
        let Some(crate::event::Event::Finished(done)) = crate::event::parse_line(&line) else {
            panic!("{line}");
        };
        Report::of_write(Lang::En, &done, &after(&[])).next
    };
    for boots in [
        r#","extraction":{"firmware":["uefi"],"signer":"unsigned"}"#,
        r#","image":{"bios":true,"uefi":false}"#,
        r#","image":{"bios":false,"uefi":true}"#,
    ] {
        assert!(next(boots).is_some(), "{boots}");
    }
    for unknown in [
        "",
        r#","extraction":{"firmware":[],"signer":"unsigned"}"#,
        r#","image":{"bios":false,"uefi":false}"#,
    ] {
        assert!(next(unknown).is_none(), "{unknown}");
    }
}

fn written(boots: bool) -> Outcome {
    Outcome::Done {
        bytes: 4_000_000,
        verified: true,
        cache_kept: false,
        gpt_repaired: true,
        secure_boot: Some(bonk_core::pe::Signer::Unsigned),
        bios_boot: false,
        boots,
    }
}

#[test]
fn a_success_says_how_to_start_from_a_drive_that_boots() {
    let report = Report::of_write(Lang::En, &written(true), &after(&[]));
    assert_eq!(
        report.title,
        "WRITE FINISHED: 4.0 MB written, read back and verified."
    );
    assert!(
        report
            .next
            .is_some_and(|next| next.contains("F12, F11, F8 or Esc"))
    );
    assert_eq!(report.details[0], "Backup GPT repaired.");
    assert!(report.details[1].starts_with("Secure Boot:"));
    let fr = Report::of_write(Lang::Fr, &written(true), &after(&[]));
    assert!(
        fr.next
            .is_some_and(|next| next.starts_with("Éjectez le disque"))
    );
    assert_eq!(
        Report::of_write(Lang::En, &written(false), &after(&[])).next,
        None
    );
}

#[test]
fn a_failure_names_its_kind_then_its_code_and_its_help_on_a_computer() {
    let outcome = Outcome::Failed {
        code: Some("E4004".to_owned()),
        message: "open refused".to_owned(),
    };
    let report = Report::of_write(Lang::Fr, &outcome, &after(&[Phase::Authorize]));
    assert_eq!(report.title, "ÉCHEC : Ouverture du disque refusée.");
    assert_eq!(report.details, ["Open refused [E4004]"]);
    let computer = report.explained(Lang::Fr, &outcome);
    assert_eq!(computer.details[1], "Voir « bonk explain E4004 ».");
}

#[test]
fn a_vault_keeps_the_sentence_of_the_engine() {
    let outcome = |code: &str| Outcome::Failed {
        code: Some(code.to_owned()),
        message: "cancelled after writing the table: the drive must be prepared again".to_owned(),
    };
    let report = Report::of_vault(Lang::En, &outcome(CANCELLED));
    assert_eq!(report.title, "STOPPED at your request.");
    assert!(
        report
            .state
            .is_some_and(|state| state.ends_with("must be prepared again"))
    );
    assert!(report.details.is_empty());
    assert_eq!(
        Report::of_vault(Lang::En, &outcome("E7001")).details,
        ["[E7001]"]
    );
}
