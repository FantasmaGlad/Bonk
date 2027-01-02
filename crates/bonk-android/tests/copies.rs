// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

#![cfg(any(target_os = "linux", target_os = "android"))]

use std::error::Error;
use std::thread;
use std::time::Duration;

use bonk_android::burner::{Options, Request, burn};
use bonk_android::screen::dispatch;
use bonk_ops::job::Optical;
use bonk_optical::sim::{BulkSim, Sim};
use serde_json::{Value, json};

const CD_R: u16 = 0x09;
const DEVICE: &str = "/dev/bus/usb/001/004";
const BURNER: &str = "usb-S7-001-004";
const POLL: Duration = Duration::from_millis(10);
const POLLS: u32 = 6000;

fn send(message: &Value) -> Result<Value, Box<dyn Error>> {
    Ok(serde_json::from_str(&dispatch(&message.to_string()))?)
}

fn panel_when(seen: impl Fn(&Value) -> bool) -> Result<Value, Box<dyn Error>> {
    for _ in 0..POLLS {
        let panel = send(&json!({"type": "clock"}))?["state"]["panel"].take();
        if seen(&panel) {
            return Ok(panel);
        }
        thread::sleep(POLL);
    }
    Err("the screen never showed the panel awaited".into())
}

fn drafted(image: &str) -> Result<Options, Box<dyn Error>> {
    for message in [
        json!({"type": "burners", "burners": [{
            "device": DEVICE, "serial": "S7", "model": "Bonk Sim Burner", "records": [CD_R],
            "disc": {"profile": CD_R, "state": "blank"},
        }]}),
        json!({"type": "select", "id": BURNER}),
        json!({"type": "image", "value": image}),
        json!({"type": "copies", "value": "3"}),
    ] {
        send(&message)?;
    }
    panel_when(|panel| panel["enabled"] == true)?;
    let started = send(&json!({"type": "start"}))?;
    let effect = &started["effects"][0];
    assert_eq!(effect["do"], "burn", "{started}");
    Ok(serde_json::from_value(effect["options"].clone())?)
}

fn launched(sim: &BulkSim, source: &str, options: Options) -> thread::JoinHandle<()> {
    let (sim, source) = (sim.clone(), source.to_owned());
    thread::spawn(move || {
        let optical = Optical::usb(
            move || Ok(sim.clone()),
            BURNER.to_owned(),
            DEVICE.to_owned(),
        );
        let request = Request {
            drive_id: BURNER,
            device: DEVICE,
            serial: "S7",
            source: &source,
            sha256: None,
            options,
        };
        burn(&request, &optical);
    })
}

#[test]
fn a_burn_in_copies_asks_for_each_disc_and_a_cancel_ends_the_wait() -> Result<(), Box<dyn Error>> {
    let image = std::env::temp_dir().join(format!("bonk-app-copies-{}", std::process::id()));
    std::fs::write(&image, vec![7_u8; 5000])?;
    let source = image.display().to_string();
    let options = drafted(&source)?;
    let sim = BulkSim::new(Sim::blank(CD_R, 1000).inserting(&[true]));
    let burning = launched(&sim, &source, options);

    let awaiting =
        panel_when(|panel| panel["disc"] == "Disc 3 of 3" || panel["kind"] == "finished")?;
    assert_eq!(awaiting["line"], "Insert the next blank disc...");
    assert_eq!(awaiting["awaits_disc"], true);
    assert!(sim.is_open());

    let cancelled = send(&json!({"type": "cancel"}))?;
    assert_eq!(cancelled["state"]["running"], true);
    let ended = panel_when(|panel| panel["kind"] == "finished")?;
    assert!(burning.join().is_ok());
    std::fs::remove_file(&image)?;
    assert_eq!(
        ended["report"],
        json!({
            "title": "STOPPED at your request.",
            "state": null,
            "next": null,
            "details": ["Cancelled while waiting for a blank disc: 2 of 3 copies burned [E4003]"],
        })
    );
    assert!(sim.is_open());
    let closed = send(&json!({"type": "dismiss"}))?;
    assert_eq!(closed["state"]["running"], false);
    Ok(())
}
