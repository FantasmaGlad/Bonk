// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use super::result::writing_in_progress;
use super::*;

#[test]
fn a_cancelled_write_says_at_once_that_it_stops() -> Result<(), Box<dyn std::error::Error>> {
    let mut app = writing_in_progress();
    let _ = app.update(Message::CancelWrite);
    assert!(shows(&app, "Laissez le disque branché jusqu'au résultat."));
    let mut simulator = Simulator::new(app.view());
    simulator.click("Arrêt en cours...")?;
    assert_eq!(simulator.into_messages().count(), 0);
    Ok(())
}

#[test]
fn closing_asks_over_the_window_and_then_only_waits() -> Result<(), Box<dyn std::error::Error>> {
    let mut app = writing_in_progress();
    app.writing = bonk_ui::writing::Writing::default();
    let _ = app.update(Message::CloseRequested);
    assert!(shows(&app, "UNE ÉCRITURE EST EN COURS"));
    let mut simulator = Simulator::new(app.view());
    simulator.click("Annuler et fermer")?;
    simulator.click("Continuer")?;
    let messages: Vec<Message> = simulator.into_messages().collect();
    assert!(matches!(
        messages[..],
        [Message::CancelAndClose, Message::KeepGoing]
    ));
    let _ = app.update(Message::CancelAndClose);
    assert!(shows(&app, "Arrêt en cours, puis Bonk se ferme..."));
    assert!(!shows(&app, "Continuer") && !shows(&app, "Annuler et fermer"));
    Ok(())
}

#[test]
fn the_window_never_closes_by_itself_and_hears_each_request() {
    let window = crate::startup::window_settings();
    assert!(!window.exit_on_close_request);
    let heard = App::default().subscription().units();
    assert_eq!(heard, 3, "the clock, the keyboard and the close requests");
}
