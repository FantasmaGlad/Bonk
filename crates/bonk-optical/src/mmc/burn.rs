// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use std::fmt;
use std::io::Read;

use super::info::DiscInfo;
use super::method::{CLOSE_SESSION, CLOSE_TRACK, Method};
use super::{BLOCK, Mmc};
use crate::error::OpticalError;
use crate::scsi::Scsi;

const CHUNK_BLOCKS: u32 = 32;
const BUFE: u8 = 1 << 6;
const TEST_WRITE: u8 = 1 << 4;
const WRITE_TYPE_TAO: u8 = 1;
const WRITE_TYPE_SAO: u8 = 2;
const TRACK_MODE_CD: u8 = 4;
const TRACK_MODE_DVD: u8 = 5;
const DATA_BLOCK_MODE_1: u8 = 8;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    Preparing,
    Erasing { progress: Option<u16> },
    Writing { done: u64, total: u64 },
    Closing { progress: Option<u16> },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Burned {
    pub start: u32,
    pub blocks: u32,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct BurnOptions {
    pub erase: bool,
    pub test: bool,
    pub speed: Option<u16>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OptionRefusal {
    TestErase,
    NoSpeed,
}

impl fmt::Display for OptionRefusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::TestErase => "a test burn writes nothing, so it erases nothing",
            Self::NoSpeed => "a burn speed is a multiple of 1x, from 1",
        })
    }
}

impl BurnOptions {
    #[must_use]
    pub fn refusal(self) -> Option<OptionRefusal> {
        if self.test && self.erase {
            Some(OptionRefusal::TestErase)
        } else if self.speed == Some(0) {
            Some(OptionRefusal::NoSpeed)
        } else {
            None
        }
    }

    pub fn valid(self) -> Result<Self, OpticalError> {
        self.refusal()
            .map_or(Ok(self), |refusal| Err(OpticalError::Options(refusal)))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Fit {
    pub profile: u16,
    pub free_blocks: u32,
    pub erases: bool,
}

struct Prepared {
    method: Method,
    disc: DiscInfo,
    blocks: u32,
    fit: Fit,
    options: BurnOptions,
}

struct Opened {
    start: u32,
    track: u16,
    formatted_now: bool,
}

impl<T: Scsi> Mmc<T> {
    pub fn check(&mut self, bytes: u64, options: BurnOptions) -> Result<Fit, OpticalError> {
        self.prepare(bytes, options).map(|prepared| prepared.fit)
    }

    fn prepare(&mut self, bytes: u64, options: BurnOptions) -> Result<Prepared, OpticalError> {
        let options = options.valid()?;
        self.wait_ready()?;
        let profile = self.current_profile()?;
        let method = Method::of(profile)?;
        let disc = self.disc_information()?;
        if options.test {
            Method::tested(profile, &disc)?;
        }
        let erases = method.erases(&disc, options.erase)?;
        let room = if erases {
            self.erased_room(method)?
        } else {
            self.room(method, &disc)?
        };
        let blocks = u32::try_from(bytes.div_ceil(BLOCK as u64))
            .ok()
            .filter(|blocks| *blocks <= room)
            .ok_or(OpticalError::TooSmall {
                needed: bytes,
                available: u64::from(room) * BLOCK as u64,
            })?;
        Ok(Prepared {
            method,
            disc,
            blocks,
            fit: Fit {
                profile,
                free_blocks: room,
                erases,
            },
            options,
        })
    }

    pub fn burn(
        &mut self,
        image: &mut dyn Read,
        bytes: u64,
        options: BurnOptions,
        progress: &mut dyn FnMut(Phase),
    ) -> Result<Burned, OpticalError> {
        progress(Phase::Preparing);
        let prepared = self.prepare(bytes, options)?;
        self.lock(true)?;
        let burned = self.burn_locked(prepared, image, bytes, progress);
        let unlocked = self.lock(false);
        let burned = burned?;
        unlocked?;
        Ok(burned)
    }

    fn burn_locked(
        &mut self,
        mut prepared: Prepared,
        image: &mut dyn Read,
        bytes: u64,
        progress: &mut dyn FnMut(Phase),
    ) -> Result<Burned, OpticalError> {
        if prepared.fit.erases {
            let mut erasing = |fraction| progress(Phase::Erasing { progress: fraction });
            erasing(None);
            self.blank(&mut erasing)?;
            let options = BurnOptions {
                erase: false,
                ..prepared.options
            };
            prepared = self.prepare(bytes, options)?;
        }
        let Prepared {
            method,
            disc,
            blocks,
            fit,
            options,
        } = prepared;
        if let Some(multiple) = options.speed {
            self.write_speed(fit.profile, multiple, fit.free_blocks)?;
        }
        let opened = self.open_track(method, &disc, blocks, options.test)?;
        self.write_image(image, opened.start, bytes, progress)?;
        let mut closing = |fraction| progress(Phase::Closing { progress: fraction });
        closing(None);
        self.synchronize_cache(&mut closing)?;
        self.close_disc(method, &opened, &mut closing)?;
        Ok(Burned {
            start: opened.start,
            blocks,
        })
    }

    fn open_track(
        &mut self,
        method: Method,
        disc: &DiscInfo,
        blocks: u32,
        test: bool,
    ) -> Result<Opened, OpticalError> {
        let mut formatted_now = false;
        let tested = if test { TEST_WRITE } else { 0 };
        match method {
            Method::TrackAtOnce => self.write_mode(WRITE_TYPE_TAO | tested, TRACK_MODE_CD)?,
            Method::DiscAtOnce => {
                self.write_mode(WRITE_TYPE_SAO | tested, TRACK_MODE_DVD)?;
                self.reserve_track(blocks)?;
            }
            Method::PlusRw if disc.background < 2 => {
                self.format_plus_rw()?;
                formatted_now = true;
            }
            _ => {}
        }
        if method.in_place() {
            return Ok(Opened {
                start: 0,
                track: 1,
                formatted_now,
            });
        }
        let track = self.track_information(disc.last_track)?;
        let start = track
            .next_writable
            .ok_or(OpticalError::Reply("READ TRACK INFORMATION"))?;
        Ok(Opened {
            start,
            track: track.number,
            formatted_now,
        })
    }

    fn write_mode(&mut self, write_type: u8, track_mode: u8) -> Result<(), OpticalError> {
        self.write_parameters(|page| set_page(page, write_type, track_mode))?;
        if write_type & TEST_WRITE == 0 {
            return Ok(());
        }
        let mut reply = [0u8; 8 + 60];
        let page = self.mode_page(0x05, &mut reply)?;
        match reply[page].get(2) {
            Some(byte) if byte & TEST_WRITE != 0 => Ok(()),
            _ => Err(OpticalError::TestIgnored),
        }
    }

    fn write_image(
        &mut self,
        image: &mut dyn Read,
        start: u32,
        bytes: u64,
        progress: &mut dyn FnMut(Phase),
    ) -> Result<(), OpticalError> {
        let mut buffer = vec![0u8; CHUNK_BLOCKS as usize * BLOCK];
        let mut done: u64 = 0;
        let mut lba = start;
        while done < bytes {
            let wanted =
                usize::try_from(bytes - done).map_or(buffer.len(), |left| left.min(buffer.len()));
            let chunk = &mut buffer[..wanted.next_multiple_of(BLOCK)];
            image
                .read_exact(&mut chunk[..wanted])
                .map_err(OpticalError::Image)?;
            chunk[wanted..].fill(0);
            self.write(lba, chunk)?;
            done += wanted as u64;
            lba += u32::try_from(chunk.len() / BLOCK).unwrap_or(CHUNK_BLOCKS);
            progress(Phase::Writing { done, total: bytes });
        }
        Ok(())
    }

    fn close_disc(
        &mut self,
        method: Method,
        opened: &Opened,
        report: &mut dyn FnMut(Option<u16>),
    ) -> Result<(), OpticalError> {
        match method {
            Method::TrackAtOnce => {
                self.close(CLOSE_TRACK, opened.track, report)?;
                self.close(CLOSE_SESSION, 0, report)
            }
            Method::Sequential { finalize } => {
                self.close(CLOSE_TRACK, opened.track, report)?;
                self.close(finalize, 0, report)
            }
            Method::PlusRw if opened.formatted_now => self.close(CLOSE_SESSION, 0, report),
            Method::RestrictedOverwrite => self.close(CLOSE_SESSION, 0, report),
            Method::DiscAtOnce | Method::PlusRw | Method::InPlace => Ok(()),
        }
    }
}

fn set_page(page: &mut [u8], write_type: u8, track_mode: u8) {
    page[2] = BUFE | write_type;
    page[3] = track_mode;
    page[4] = DATA_BLOCK_MODE_1;
    page[5] = 0;
    page[8] = 0;
}
