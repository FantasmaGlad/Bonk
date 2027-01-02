// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use super::result::writing_in_progress;
use super::*;

#[test]
fn a_disc_being_burned_holds_its_cancel_button_and_says_why()
-> Result<(), Box<dyn std::error::Error>> {
    let mut app = writing_in_progress();
    app.disks.clear();
    let _ = app.update(Message::Burn(BurnMessage::Drives(Ok(vec![
        super::burn::burner(),
    ]))));
    app.write = WriteState::Idle;
    let _ = app.update(Message::Select(super::burn::BURNER.to_owned()));
    let _ = app.update(Message::ImageInput("/tmp/x.iso".to_owned()));
    age_the_choice(&mut app);
    let _ = app.update(Message::StartWrite);
    let _ = app.update(Message::Write(transfer::Event::Progress {
        phase: Phase::Write,
        done: 0,
        total: Some(2),
        rate: 0.0,
        copy: None,
    }));
    assert!(shows(
        &app,
        "Ce disque est en cours de gravure : elle ne s'interrompt pas. Bonk s'arrête à la fin."
    ));
    let mut simulator = Simulator::new(app.view());
    simulator.click("Annuler")?;
    assert_eq!(simulator.into_messages().count(), 0);
    Ok(())
}
