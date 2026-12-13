#![allow(clippy::unwrap_used)]

use std::time::Duration;

use bonk_core::msc::{BulkError, BulkTransport, Direction};

use super::*;
use crate::mmc::BurnOptions;
use crate::sim::Sim;

const CD_R: u16 = 0x09;
const CSW_SIGNATURE: u32 = 0x5342_5355;

#[derive(Clone, Copy, PartialEq)]
enum Stage {
    Command,
    DataOut,
    DataIn,
    Status,
}

struct Bot {
    sim: Sim,
    cdb: Vec<u8>,
    length: usize,
    tag: u32,
    reply: Vec<u8>,
    status: u8,
    residue: u32,
    sense: Option<Sense>,
    stage: Stage,
}

impl Bot {
    fn new(sim: Sim) -> Self {
        Self {
            sim,
            cdb: Vec::new(),
            length: 0,
            tag: 0,
            reply: Vec::new(),
            status: 0,
            residue: 0,
            sense: None,
            stage: Stage::Command,
        }
    }

    fn command(&mut self, cbw: &[u8]) {
        self.tag = u32::from_le_bytes([cbw[4], cbw[5], cbw[6], cbw[7]]);
        self.length = u32::from_le_bytes([cbw[8], cbw[9], cbw[10], cbw[11]]) as usize;
        self.cdb = cbw[15..15 + usize::from(cbw[14])].to_vec();
        if cbw[12] & 0x80 == 0 && self.length > 0 {
            self.stage = Stage::DataOut;
        } else {
            self.run(None);
        }
    }

    fn run(&mut self, out: Option<&[u8]>) {
        let cdb = self.cdb.clone();
        let mut buf = vec![0u8; if out.is_some() { 0 } else { self.length }];
        let result = match out {
            _ if cdb[0] == 0x03 => {
                let raw = fixed(self.sense.take());
                let n = buf.len().min(raw.len());
                buf[..n].copy_from_slice(&raw[..n]);
                Ok(n)
            }
            Some(list) => self.sim.execute(&cdb, Data::Out(list), Duration::ZERO),
            None if self.length > 0 => self.sim.execute(&cdb, Data::In(&mut buf), Duration::ZERO),
            None => self.sim.execute(&cdb, Data::None, Duration::ZERO),
        };
        self.status = u8::from(result.is_err());
        let done = result.unwrap_or_else(|error| {
            self.sense = error.sense();
            0
        });
        let wanted = buf.len();
        let kept = done.min(wanted);
        buf.truncate(kept);
        self.residue = u32::try_from(wanted - kept).unwrap();
        self.reply = buf;
        self.stage = if out.is_none() && self.length > 0 {
            Stage::DataIn
        } else {
            Stage::Status
        };
    }

    fn csw(&self) -> Vec<u8> {
        let mut csw = CSW_SIGNATURE.to_le_bytes().to_vec();
        csw.extend(self.tag.to_le_bytes());
        csw.extend(self.residue.to_le_bytes());
        csw.push(self.status);
        csw
    }
}

fn fixed(sense: Option<Sense>) -> Vec<u8> {
    let mut raw = vec![0u8; 18];
    raw[0] = 0x70;
    raw[7] = 10;
    if let Some(sense) = sense {
        raw[2] = sense.key;
        raw[12] = sense.code;
        raw[13] = sense.qualifier;
        if let Some(progress) = sense.progress {
            raw[15] = 0x80;
            raw[16..18].copy_from_slice(&progress.to_be_bytes());
        }
    }
    raw
}

impl BulkTransport for Bot {
    fn send(&mut self, data: &[u8]) -> Result<(), BulkError> {
        if self.stage == Stage::DataOut {
            self.run(Some(data));
        } else {
            self.command(data);
        }
        Ok(())
    }

    fn receive(&mut self, buf: &mut [u8]) -> Result<usize, BulkError> {
        let answer = if self.stage == Stage::DataIn {
            self.stage = Stage::Status;
            std::mem::take(&mut self.reply)
        } else {
            self.stage = Stage::Command;
            self.csw()
        };
        let n = buf.len().min(answer.len());
        buf[..n].copy_from_slice(&answer[..n]);
        Ok(n)
    }

    fn clear_halt(&mut self, _direction: Direction) -> Result<(), BulkError> {
        Ok(())
    }

    fn reset(&mut self) -> Result<(), BulkError> {
        Ok(())
    }
}

fn image(bytes: usize) -> Vec<u8> {
    (0..bytes).map(|i| (i % 251) as u8 + 1).collect()
}

fn place() -> Place {
    Place {
        id: "usb-SER1-001-004".to_owned(),
        path: "/dev/bus/usb/001/004".to_owned(),
    }
}

#[test]
fn a_disc_is_burned_and_read_back_through_the_bulk_only_transport() {
    let data = image(3 * BLOCK);
    let mut mmc = Mmc::new(BulkScsi::new(Bot::new(Sim::blank(CD_R, 1000))));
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
    let mut empty = BulkScsi::new(Bot::new(Sim::blank(0, 0)));
    let refusal = empty.execute(&ready, Data::None, Duration::ZERO).err();
    let sense = refusal.and_then(|error| error.sense());
    assert_eq!(
        sense.map(|s| (s.key, s.code, s.qualifier)),
        Some((0x02, 0x3A, 0))
    );
    let sim = Sim::blank(CD_R, 1000).closing_through(vec![Some(0x4000)]);
    let mut closing = BulkScsi::new(Bot::new(sim));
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
    let blank = burner(BulkScsi::new(Bot::new(Sim::blank(CD_R, 1000))), place())
        .unwrap()
        .unwrap();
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
    let disc = burner(BulkScsi::new(Bot::new(written)), place())
        .unwrap()
        .and_then(|drive| drive.disc)
        .unwrap();
    assert_eq!(disc.state, Some(DiscState::Complete));
    assert_eq!(disc.size_bytes, Some(3 * BLOCK as u64));

    let empty = burner(BulkScsi::new(Bot::new(Sim::blank(0, 0))), place())
        .unwrap()
        .unwrap();
    assert!(empty.disc.is_none());
    assert_eq!(empty.records.len(), labels.len());
}
