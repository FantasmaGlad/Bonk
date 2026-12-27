// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

#![allow(clippy::expect_used, clippy::panic)]

use bonk_hal::Lang;
use bonk_ops::job::{BurnRefusal, OptionRefusal};

use super::tests::{BURNER, chosen, launched, listed};
use super::*;
use crate::model::{Focus, Message, Nav};

fn burn(model: &mut Model, messages: Vec<BurnMessage>) {
    for message in messages {
        let _ = model.update(Message::Burn(message));
    }
}

#[test]
fn each_option_reaches_the_burn_and_its_command() {
    let mut model = chosen("/tmp/x.iso", "");
    burn(
        &mut model,
        vec![
            BurnMessage::Speed(" 8 ".to_owned()),
            BurnMessage::Copies("3".to_owned()),
            BurnMessage::ToggleVerify(false),
        ],
    );
    assert_eq!(
        model.equivalents()[1],
        format!("bonk burn {BURNER} /tmp/x.iso --speed 8 --copies 3 --no-verify --yes")
    );
    assert_eq!(
        launched(&mut model)[2..9],
        [
            "/tmp/x.iso",
            "--speed",
            "8",
            "--copies",
            "3",
            "--no-verify",
            "--yes"
        ]
    );
    let mut trial = chosen("/tmp/x.iso", "");
    burn(
        &mut trial,
        vec![
            BurnMessage::ToggleTest(true),
            BurnMessage::Copies("1".to_owned()),
        ],
    );
    assert_eq!(
        launched(&mut trial)[2..5],
        ["/tmp/x.iso", "--test", "--yes"]
    );
}

#[test]
fn a_draft_reads_the_disc_back_and_starts_with_the_default_options() {
    let mut model = listed();
    assert!(model.burn.verify);
    let _ = model.update(Message::Select(BURNER.to_owned()));
    burn(
        &mut model,
        vec![
            BurnMessage::ToggleTest(true),
            BurnMessage::Speed("4".to_owned()),
            BurnMessage::Copies("2".to_owned()),
            BurnMessage::ToggleVerify(false),
        ],
    );
    let _ = model.update(Message::Select(BURNER.to_owned()));
    let _ = model.update(Message::Select(BURNER.to_owned()));
    let fresh = &model.burn;
    assert!(!fresh.test && fresh.verify && fresh.speed.is_empty() && fresh.copies.is_empty());
    assert_eq!(fresh.drives.len(), 2);
    let choice = fresh.choice().expect("the default options");
    assert_eq!((choice.options.speed, choice.copies), (None, 1));
}

#[test]
fn each_forbidden_option_is_refused_on_screen_and_starts_nothing() {
    use BurnMessage::{Copies, Speed, ToggleErase, ToggleTest};
    for (messages, refusal) in [
        (
            vec![Copies("0".to_owned())],
            "A burn makes one copy or more.",
        ),
        (
            vec![ToggleTest(true), Copies("2".to_owned())],
            "A test burn writes nothing, so it makes no copies.",
        ),
        (
            vec![ToggleTest(true), ToggleErase(true)],
            "A test burn writes nothing, so it erases nothing.",
        ),
        (
            vec![Speed("0".to_owned())],
            "A burn speed is a multiple of 1x, from 1.",
        ),
        (
            vec![Speed("fast".to_owned())],
            "The speed is a whole number, 4 for 4x.",
        ),
        (
            vec![Speed("70000".to_owned())],
            "The speed goes up to 65535.",
        ),
        (
            vec![Copies("65536".to_owned())],
            "The number of copies goes up to 65535.",
        ),
        (
            vec![Speed("8.5".to_owned())],
            "The speed is a whole number, 4 for 4x.",
        ),
        (
            vec![Copies("-1".to_owned())],
            "The number of copies is a whole number.",
        ),
    ] {
        let mut model = chosen("/tmp/x.iso", "");
        burn(&mut model, messages);
        assert_eq!(
            model.burn_refusal("/tmp/x.iso", "").as_deref(),
            Some(refusal)
        );
        assert!(model.update(Message::StartWrite).is_empty(), "{refusal}");
        assert!(matches!(model.write, WriteState::Draft { .. }));
    }
}

#[test]
fn a_test_burn_is_refused_for_a_disc_that_takes_none() {
    let mut model = chosen("/tmp/x.iso", "");
    burn(&mut model, vec![BurnMessage::ToggleTest(true)]);
    assert_eq!(model.burn_refusal("/tmp/x.iso", ""), None);
    for drive in &mut model.burn.drives {
        if let Some(disc) = &mut drive.disc {
            disc.kind = Some("DVD+RW");
        }
    }
    assert_eq!(
        model.burn_refusal("/tmp/x.iso", "").as_deref(),
        Some(
            "A DVD+RW disc cannot be burned in test mode: a test burn takes a blank CD-R, CD-RW or DVD-R."
        )
    );
    model.lang = Lang::Fr;
    assert_eq!(
        model.burn_refusal("/tmp/x.iso", "").as_deref(),
        Some(
            "Un disque DVD+RW ne se grave pas en mode essai : une gravure d'essai prend un disque vierge CD-R, CD-RW ou DVD-R."
        )
    );
    assert!(model.update(Message::StartWrite).is_empty());
    burn(&mut model, vec![BurnMessage::ToggleTest(false)]);
    assert_eq!(model.burn_refusal("/tmp/x.iso", ""), None);
}

#[test]
fn the_english_refusal_shown_is_the_sentence_of_the_rule() {
    let test = bonk_ops::job::BurnOptions {
        erase: false,
        test: true,
        speed: None,
    };
    let disc = BurnRefusal::of(test, 1, Some("BD-R")).expect("a disc without a test mode");
    for refused in [
        BurnRefusal::NoCopy,
        BurnRefusal::TestCopies,
        BurnRefusal::Options(OptionRefusal::TestErase),
        BurnRefusal::Options(OptionRefusal::NoSpeed),
        disc,
    ] {
        let rule = refused.to_string();
        let (first, rest) = rule.split_at(1);
        assert_eq!(
            text::refusal(Lang::En, Refusal::Burn(refused)),
            format!("{}{rest}.", first.to_uppercase())
        );
        let french = text::refusal(Lang::Fr, Refusal::Burn(refused));
        assert!(french.ends_with('.') && french != rule, "{french}");
    }
}

#[test]
fn the_warning_names_each_option_that_changes_what_the_burn_does() {
    let mut burn = BurnState::default();
    assert_eq!(
        text::warnings(Lang::En, &burn),
        [text::warning(Lang::En, false)]
    );
    burn.speed = "8".to_owned();
    burn.copies = "3".to_owned();
    burn.verify = false;
    assert_eq!(
        text::warnings(Lang::En, &burn)[1..],
        [
            "Speed asked of the drive: 8x.",
            "3 discs will be burned one after the other: insert a blank disc each time the tray opens.",
            "The disc will not be read back or compared with the image: a faulty burn will go unnoticed.",
        ]
    );
    assert_eq!(
        text::warnings(Lang::Fr, &burn)[1..],
        [
            "Vitesse demandée au graveur : 8x.",
            "3 disques seront gravés l'un après l'autre : insérez un disque vierge à chaque ouverture du tiroir.",
            "Le disque ne sera ni relu ni comparé à l'image : une gravure défectueuse passera inaperçue.",
        ]
    );
    burn.test = true;
    burn.speed.clear();
    assert_eq!(
        text::warnings(Lang::En, &burn),
        [
            "Test burn: nothing will be written to the disc.",
            "The disc will not be read back or compared with the image: a faulty burn will go unnoticed.",
        ]
    );
    burn.copies = "1".to_owned();
    burn.erase = true;
    assert_eq!(text::warnings(Lang::En, &burn).len(), 2);
    burn.erase = false;
    burn.copies = "many".to_owned();
    burn.test = false;
    assert_eq!(text::warnings(Lang::En, &burn).len(), 2);
}

#[test]
fn the_keyboard_reaches_the_burn_options_of_the_advanced_section() {
    let mut model = listed();
    let _ = model.update(Message::Select(BURNER.to_owned()));
    let options = [Focus::Test, Focus::Speed, Focus::Copies, Focus::Verify];
    assert!(
        !options
            .iter()
            .any(|focus| model.focus_order().contains(focus))
    );
    model.advanced = true;
    let order = model.focus_order();
    let at = |focus: &Focus| order.iter().position(|item| item == focus);
    let erase = at(&Focus::Erase).expect("the erase box");
    let positions: Vec<Option<usize>> = options.iter().map(at).collect();
    assert_eq!(
        positions,
        (erase + 1..erase + 5).map(Some).collect::<Vec<_>>()
    );
    for focus in [Focus::Test, Focus::Verify] {
        model.focus = Some(focus);
        let _ = model.update(Message::Nav(Nav::Activate));
    }
    assert!(model.burn.test && !model.burn.verify);
    model.focus = Some(Focus::Speed);
    assert!(model.update(Message::Nav(Nav::Activate)).is_empty());
}
