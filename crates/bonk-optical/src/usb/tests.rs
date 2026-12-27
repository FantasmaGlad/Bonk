// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

#![allow(clippy::unwrap_used)]

use std::time::Duration;

use super::*;
use crate::mmc::BurnOptions;
use crate::sim::{BulkSim, Sim};

const CD_R: u16 = 0x09;

fn image(bytes: usize) -> Vec<u8> {
    (0..bytes).map(|i| (i % 251) as u8 + 1).collect()
}

fn described(sim: Sim) -> Option<Drive> {
    let id = "usb-SER1-001-004".to_owned();
    usb_drive(BulkSim::new(sim), id, "/dev/bus/usb/001/004".to_owned()).unwrap()
}

#[test]
fn a_disc_is_burned_and_read_back_through_the_bulk_only_transport() {
    let data = image(3 * BLOCK);
    let mut mmc = Mmc::new(BulkScsi::new(BulkSim::new(Sim::blank(CD_R, 1000))));
    let burned = mmc
        .burn(
            &mut &data[..],
            data.len() as u64,
            BurnOptions::default(),
            &mut |_| {},
        )
        .unwrap();
    assert_eq!((burned.start, burned.blocks), (0, 3));
    let mut back = vec![0u8; data.len()];
    mmc.read(burned.start, &mut back).unwrap();
    assert_eq!(back, data);
}

#[test]
fn a_refusal_carries_its_sense_and_its_progress_through_the_bulk_only_transport() {
    let ready = [0u8; 6];
    let mut empty = BulkScsi::new(BulkSim::new(Sim::blank(0, 0)));
    let refusal = empty.execute(&ready, Data::None, Duration::ZERO).err();
    let sense = refusal.and_then(|error| error.sense());
    assert_eq!(
        sense.map(|s| (s.key, s.code, s.qualifier)),
        Some((0x02, 0x3A, 0))
    );
    let sim = Sim::blank(CD_R, 1000).closing_through(vec![Some(0x4000)]);
    let mut closing = BulkScsi::new(BulkSim::new(sim));
    let close = [0x5B, 0x01, 0x02, 0, 0, 0, 0, 0, 0, 0];
    closing.execute(&close, Data::None, Duration::ZERO).unwrap();
    let busy = closing.execute(&ready, Data::None, Duration::ZERO).err();
    assert_eq!(
        busy.and_then(|error| error.sense())
            .and_then(|s| s.progress),
        Some(0x4000)
    );
    assert_eq!(
        closing.execute(&ready, Data::None, Duration::ZERO).ok(),
        Some(0)
    );
}

#[test]
fn a_burner_is_described_from_its_own_answers() {
    let blank = described(Sim::blank(CD_R, 1000)).unwrap();
    assert_eq!(
        (blank.id.as_str(), blank.path.as_str(), blank.model.as_str()),
        (
            "usb-SER1-001-004",
            "/dev/bus/usb/001/004",
            "Bonk Sim Burner"
        )
    );
    assert_eq!(blank.bus, Bus::Usb);
    let labels: Vec<_> = blank.records.iter().map(|kind| kind.label).collect();
    assert_eq!(
        labels,
        [
            "CD-R", "CD-RW", "DVD-R", "DVD-RW", "DVD-R DL", "DVD+R", "DVD+RW", "DVD+R DL"
        ]
    );
    let disc = blank.disc.unwrap();
    assert_eq!(disc.kind.map(|kind| kind.label), Some("CD-R"));
    assert_eq!(
        (disc.state, disc.size_bytes),
        (Some(DiscState::Blank), None)
    );

    let written = Sim::blank(CD_R, 1000).holding(image(3 * BLOCK));
    let disc = described(written).and_then(|drive| drive.disc).unwrap();
    assert_eq!(disc.state, Some(DiscState::Complete));
    assert_eq!(disc.size_bytes, Some(3 * BLOCK as u64));

    let empty = described(Sim::blank(0, 0)).unwrap();
    assert!(empty.disc.is_none());
    assert_eq!(empty.records.len(), labels.len());
}
