// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use crate::mmc::BLOCK;

use super::{EMPTY, INCOMPLETE, RECORDS, Sim};

impl Sim {
    pub(super) fn inquiry() -> Vec<u8> {
        let mut reply = vec![b' '; 36];
        reply[..5].copy_from_slice(&[0x05, 0x80, 0x05, 0x32, 31]);
        reply[8..12].copy_from_slice(b"Bonk");
        reply[16..26].copy_from_slice(b"Sim Burner");
        reply
    }

    pub(super) fn configuration(&self, cdb: &[u8]) -> Vec<u8> {
        let mut reply = vec![0u8; 8];
        reply[6..8].copy_from_slice(&self.profile.to_be_bytes());
        if cdb[1] & 0x03 == 0x02 && cdb[2..4] == [0, 0] {
            let mut profiles = RECORDS.to_vec();
            if self.profile != 0 && !profiles.contains(&self.profile) {
                profiles.push(self.profile);
            }
            reply.extend([0, 0, 0x03, u8::try_from(4 * profiles.len()).unwrap_or(0)]);
            for profile in profiles {
                let [high, low] = profile.to_be_bytes();
                reply.extend([high, low, u8::from(profile == self.profile), 0]);
            }
        }
        let length = u32::try_from(reply.len() - 4).unwrap_or(0);
        reply[..4].copy_from_slice(&length.to_be_bytes());
        reply
    }

    pub(super) fn disc_info(&self) -> Vec<u8> {
        let mut reply = vec![0u8; 34];
        reply[1] = 32;
        reply[2] = (u8::from(self.erasable) << 4) | self.status;
        reply[3] = 1;
        reply[4] = 1;
        reply[5] = 1;
        reply[6] = 1;
        reply[7] = self.background;
        reply
    }

    pub(super) fn track_info(&self) -> Vec<u8> {
        let mut reply = vec![0u8; 36];
        reply[1] = 34;
        reply[2] = 1;
        reply[3] = 1;
        reply[7] = u8::from(matches!(self.status, EMPTY | INCOMPLETE));
        reply[12..16].copy_from_slice(&self.written_blocks().to_be_bytes());
        let free = self.capacity.saturating_sub(self.written_blocks());
        reply[16..20].copy_from_slice(&free.to_be_bytes());
        reply
    }

    pub(super) fn format_capacities(&self) -> Vec<u8> {
        let mut reply = vec![0, 0, 0, 8];
        reply.extend_from_slice(&self.capacity.to_be_bytes());
        reply.extend_from_slice(&[if self.background == 3 { 2 } else { 1 }, 0, 0x08, 0]);
        if self.profile == 0x14 {
            reply[3] = 16;
            reply.extend_from_slice(&self.capacity.to_be_bytes());
            reply.extend_from_slice(&[0, 0, 0x08, 0]);
        }
        reply
    }

    pub(super) fn capacity_reply(&self) -> Vec<u8> {
        let mut reply = (self.written_blocks() + self.run_out_blocks())
            .saturating_sub(1)
            .to_be_bytes()
            .to_vec();
        reply.extend_from_slice(&(BLOCK as u32).to_be_bytes());
        reply
    }

    pub(super) fn atip(&self) -> Vec<u8> {
        let frames = self.capacity + self.atip_excess + 150;
        let mut reply = vec![0u8; 28];
        reply[1] = 26;
        for (at, value) in [
            (12, frames / 75 / 60),
            (13, frames / 75 % 60),
            (14, frames % 75),
        ] {
            reply[at] = u8::try_from(value).unwrap_or(u8::MAX);
        }
        reply
    }

    pub(super) fn mode_sense(&self, cdb: &[u8]) -> Vec<u8> {
        let page = if cdb[2] & 0x3F == 0x2A {
            let mut capabilities = vec![0u8; 32];
            capabilities[0] = 0x2A;
            capabilities[1] = 30;
            capabilities[6] = self.loading;
            capabilities
        } else {
            self.page.clone()
        };
        let mut reply = vec![0u8; 8];
        reply[1] = u8::try_from(6 + page.len()).unwrap_or(u8::MAX);
        reply.extend_from_slice(&page);
        reply[8] |= 0x80;
        reply
    }
}
