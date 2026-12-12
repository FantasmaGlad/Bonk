use std::io::Read;

use super::info::DiscInfo;
use super::method::{CLOSE_SESSION, CLOSE_TRACK, Method};
use super::{BLOCK, Mmc};
use crate::error::OpticalError;
use crate::scsi::Scsi;

const CHUNK_BLOCKS: u32 = 32;
const BUFE: u8 = 1 << 6;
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
}

struct Opened {
    start: u32,
    track: u16,
    formatted_now: bool,
}

impl<T: Scsi> Mmc<T> {
    pub fn check(&mut self, bytes: u64, erase: bool) -> Result<Fit, OpticalError> {
        self.prepare(bytes, erase).map(|prepared| prepared.fit)
    }

    fn prepare(&mut self, bytes: u64, erase: bool) -> Result<Prepared, OpticalError> {
        self.wait_ready()?;
        let profile = self.current_profile()?;
        let method = Method::of(profile)?;
        let disc = self.disc_information()?;
        let erases = method.erases(&disc, erase)?;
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
        })
    }

    pub fn burn(
        &mut self,
        image: &mut dyn Read,
        bytes: u64,
        erase: bool,
        progress: &mut dyn FnMut(Phase),
    ) -> Result<Burned, OpticalError> {
        progress(Phase::Preparing);
        let prepared = self.prepare(bytes, erase)?;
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
            prepared = self.prepare(bytes, false)?;
        }
        let Prepared {
            method,
            disc,
            blocks,
            ..
        } = prepared;
        let opened = self.open_track(method, &disc, blocks)?;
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
    ) -> Result<Opened, OpticalError> {
        let mut formatted_now = false;
        match method {
            Method::TrackAtOnce => self.write_parameters(|page| {
                set_page(page, WRITE_TYPE_TAO, TRACK_MODE_CD);
            })?,
            Method::DiscAtOnce => {
                self.write_parameters(|page| set_page(page, WRITE_TYPE_SAO, TRACK_MODE_DVD))?;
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
