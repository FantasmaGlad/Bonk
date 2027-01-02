// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use bonk_ops::job::Optical;
use bonk_optical::sim::{BulkSim, Sim};

use super::*;
use crate::burner::{Options, Request, burn};

const CD_R: u16 = 0x09;
const DEVICE: &str = "/dev/bus/usb/001/004";
const BURNER: &str = "usb-001-004";

#[test]
fn a_test_burn_ends_on_the_screen_as_nothing_written() -> Result<(), Box<dyn std::error::Error>> {
    let image = std::env::temp_dir().join(format!("bonk-app-trial-{}", std::process::id()));
    std::fs::write(&image, vec![7_u8; 5000])?;
    let plugged = super::burn::chosen();
    lock(&MODEL).burn.drives.clone_from(&plugged.burn.drives);
    let sim = BulkSim::new(Sim::blank(CD_R, 1000));
    let opened = sim.clone();
    let optical = Optical::usb(
        move || Ok(opened.clone()),
        BURNER.to_owned(),
        DEVICE.to_owned(),
    );
    let request = Request {
        drive_id: BURNER,
        device: DEVICE,
        serial: "",
        source: &image.display().to_string(),
        sha256: None,
        options: Options {
            erase: false,
            test: true,
            speed: Some(8),
            copies: 1,
            verify: true,
        },
    };
    burn(&request, &optical);
    std::fs::remove_file(&image)?;

    let mut model = plugged;
    model.lang = Lang::En;
    model.notify = true;
    let _ = model.update(Message::StartWrite);
    for event in lock(&EVENTS).drain(..) {
        let _ = model.update(Message::Write(event));
    }
    assert_eq!(
        state(&model)["panel"]["report"]["title"],
        "TEST BURN FINISHED: the drive ran the burn of 5.0 KB with the laser off. Nothing was written to the disc."
    );
    assert_eq!(model.notice(), None);
    assert!(!sim.is_open());
    Ok(())
}
