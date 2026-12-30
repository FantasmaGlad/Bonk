// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use super::session::{Data, MassStorage};
use super::transport::{BulkTransport, MscError, Sense};
use super::{ASC_INVALID_FIELD, ASC_INVALID_OPCODE, SENSE_ILLEGAL_REQUEST};

const ALL_PAGES: u8 = 0x3F;
const CACHING_PAGE: u8 = 0x08;
const SUBPAGE_FORMAT: u8 = 0x40;
const WRITE_CACHE_ENABLED: u8 = 0x04;
const MODE_REPLY_LEN: u8 = 192;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum WriteCache {
    Enabled,
    Disabled,
    Unreported,
}

impl WriteCache {
    pub(super) fn from_mode_reply(reply: &[u8]) -> Self {
        let Some(descriptors) = reply.get(3) else {
            return Self::Unreported;
        };
        let mut pages = reply
            .get(4 + usize::from(*descriptors)..)
            .unwrap_or_default();
        while let [code, length, rest @ ..] = pages {
            if *code & !0x80 == CACHING_PAGE {
                return match rest.first() {
                    Some(flags) if flags & WRITE_CACHE_ENABLED != 0 => Self::Enabled,
                    Some(_) => Self::Disabled,
                    None => Self::Unreported,
                };
            }
            let page = match rest {
                [high, low, ..] if code & SUBPAGE_FORMAT != 0 => {
                    4 + usize::from(u16::from_be_bytes([*high, *low]))
                }
                _ => 2 + usize::from(*length),
            };
            pages = pages.get(page..).unwrap_or_default();
        }
        Self::Unreported
    }
}

const fn command_refused(error: &MscError) -> bool {
    matches!(
        error,
        MscError::Check(Some(Sense {
            key: SENSE_ILLEGAL_REQUEST,
            code: ASC_INVALID_OPCODE | ASC_INVALID_FIELD,
            ..
        }))
    )
}

impl<T: BulkTransport> MassStorage<T> {
    pub(super) fn synchronize(&mut self) -> Result<(), MscError> {
        if self.nothing_to_flush {
            return Ok(());
        }
        let refusal = match self.command(&[0x35, 0, 0, 0, 0, 0, 0, 0, 0, 0], Data::None) {
            Err(error) if command_refused(&error) => error,
            result => return result.map(|_| ()),
        };
        let cache = self.write_cache()?;
        log::warn!(
            target: "bonk::write",
            refusal = refusal.to_string().as_str(), write_cache = format!("{cache:?}").as_str();
            "drive refuses to flush its cache"
        );
        if cache == WriteCache::Enabled {
            return Err(refusal);
        }
        self.nothing_to_flush = true;
        Ok(())
    }

    fn write_cache(&mut self) -> Result<WriteCache, MscError> {
        let (cache, whole) = self.caching_page(ALL_PAGES)?;
        if whole || cache != WriteCache::Unreported {
            return Ok(cache);
        }
        self.caching_page(CACHING_PAGE).map(|(cache, _)| cache)
    }

    fn caching_page(&mut self, pages: u8) -> Result<(WriteCache, bool), MscError> {
        let mut reply = [0u8; MODE_REPLY_LEN as usize];
        let cdb = [0x1A, 0, pages, 0, MODE_REPLY_LEN, 0];
        match self.command(&cdb, Data::In(&mut reply)) {
            Ok(done) => {
                let announced = usize::from(reply[0]) + 1;
                let expected = reply.len().min(announced);
                if done < expected {
                    return Err(MscError::Short { expected, done });
                }
                Ok((
                    WriteCache::from_mode_reply(&reply[..done]),
                    announced <= reply.len(),
                ))
            }
            Err(error) if command_refused(&error) => Ok((WriteCache::Unreported, true)),
            Err(error) => Err(error),
        }
    }
}
