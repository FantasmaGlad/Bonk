// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use bonk_core::msc::{BulkError, BulkTransport, Direction};

use super::Sim;
use crate::scsi::{Data, Scsi, Sense};

const CSW_SIGNATURE: u32 = 0x5342_5355;

#[derive(Clone, Copy, PartialEq)]
enum Stage {
    Command,
    DataOut,
    DataIn,
    Status,
}

struct Exchange {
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

impl Exchange {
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
        self.residue = u32::try_from(wanted - kept).unwrap_or(u32::MAX);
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

#[derive(Clone)]
pub struct BulkSim(Arc<Mutex<Exchange>>);

impl BulkSim {
    #[must_use]
    pub fn new(sim: Sim) -> Self {
        Self(Arc::new(Mutex::new(Exchange::new(sim))))
    }

    #[must_use]
    pub fn is_open(&self) -> bool {
        self.exchange().sim.is_open()
    }

    fn exchange(&self) -> MutexGuard<'_, Exchange> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl BulkTransport for BulkSim {
    fn send(&mut self, data: &[u8]) -> Result<(), BulkError> {
        let mut exchange = self.exchange();
        if exchange.stage == Stage::DataOut {
            exchange.run(Some(data));
        } else {
            exchange.command(data);
        }
        Ok(())
    }

    fn receive(&mut self, buf: &mut [u8]) -> Result<usize, BulkError> {
        let mut exchange = self.exchange();
        let answer = if exchange.stage == Stage::DataIn {
            exchange.stage = Stage::Status;
            std::mem::take(&mut exchange.reply)
        } else {
            exchange.stage = Stage::Command;
            exchange.csw()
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
