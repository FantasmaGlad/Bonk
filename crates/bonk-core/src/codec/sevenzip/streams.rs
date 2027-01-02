// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use super::bytes::{Bytes, END, invalid, once};
use crate::codec::CodecError;

const PACK_INFO: u8 = 0x06;
const UNPACK_INFO: u8 = 0x07;
const SUBSTREAMS: u8 = 0x08;
const SIZE: u8 = 0x09;
const CRC: u8 = 0x0A;
const FOLDER: u8 = 0x0B;
const UNPACK_SIZE: u8 = 0x0C;
const UNPACK_STREAMS: u8 = 0x0D;
pub(super) const MAX_ITEMS: u64 = 1 << 20;
const MAX_CODERS: u64 = 32;
const COMPLEX: u8 = 0x10;
const PROPERTIES: u8 = 0x20;
const ALTERNATIVES: u8 = 0x80;
const AES: &[u8] = &[0x06, 0xF1, 0x07, 0x01];

pub(super) struct Coder {
    pub(super) id: Vec<u8>,
    pub(super) properties: Vec<u8>,
}

pub(super) enum Method {
    One(Coder),
    Chain,
    Encrypted,
}

pub(super) struct Folder {
    pub(super) method: Method,
    pub(super) packed: usize,
    outputs: usize,
    main: usize,
    pub(super) size: u64,
    pub(super) crc: Option<u32>,
}

pub(super) struct Item {
    pub(super) folder: usize,
    pub(super) offset: u64,
    pub(super) size: u64,
    pub(super) crc: Option<u32>,
}

#[derive(Default)]
pub(super) struct Streams {
    pub(super) pack_position: u64,
    pub(super) pack_sizes: Vec<u64>,
    pub(super) folders: Vec<Folder>,
    pub(super) items: Vec<Item>,
}

fn coder(bytes: &mut Bytes<'_>) -> Result<(Coder, u64, u64), CodecError> {
    let flags = bytes.byte()?;
    if flags & ALTERNATIVES != 0 {
        return Err(invalid("coder with alternative methods"));
    }
    let id = bytes.take(u64::from(flags & 0x0F))?.to_vec();
    let (inputs, outputs) = if flags & COMPLEX == 0 {
        (1, 1)
    } else {
        (bytes.number()?, bytes.number()?)
    };
    let properties = if flags & PROPERTIES == 0 {
        Vec::new()
    } else {
        let len = bytes.number()?;
        bytes.take(len)?.to_vec()
    };
    Ok((Coder { id, properties }, inputs, outputs))
}

fn folder(bytes: &mut Bytes<'_>) -> Result<Folder, CodecError> {
    let count = bytes.count(MAX_CODERS)?;
    let mut method = Method::Chain;
    let (mut inputs, mut outputs) = (0u64, 0u64);
    for _ in 0..count {
        let (coder, coder_inputs, coder_outputs) = coder(bytes)?;
        inputs = inputs.saturating_add(coder_inputs);
        outputs = outputs.saturating_add(coder_outputs);
        method = match method {
            _ if coder.id == AES => Method::Encrypted,
            Method::Encrypted => Method::Encrypted,
            _ if count == 1 => Method::One(coder),
            _ => Method::Chain,
        };
    }
    if outputs == 0 || inputs > MAX_CODERS || outputs > MAX_CODERS {
        return Err(invalid("folder with a wrong number of streams"));
    }
    let mut bound = Vec::new();
    for _ in 1..outputs {
        bytes.number()?;
        bound.push(bytes.number()?);
    }
    let main = (0..outputs)
        .find(|output| !bound.contains(output))
        .ok_or_else(|| invalid("folder without an unbound output"))?;
    let packed = (inputs + 1)
        .checked_sub(outputs)
        .filter(|packed| *packed > 0)
        .ok_or_else(|| invalid("folder without a packed stream"))?;
    if packed > 1 {
        for _ in 0..packed {
            bytes.number()?;
        }
    }
    Ok(Folder {
        method,
        packed: packed as usize,
        outputs: outputs as usize,
        main: main as usize,
        size: 0,
        crc: None,
    })
}

fn pack_info(bytes: &mut Bytes<'_>, streams: &mut Streams) -> Result<(), CodecError> {
    streams.pack_position = bytes.number()?;
    let count = bytes.count(MAX_ITEMS)?;
    loop {
        match bytes.byte()? {
            END => break,
            SIZE => {
                streams.pack_sizes = (0..count)
                    .map(|_| bytes.number())
                    .collect::<Result<_, _>>()?;
            }
            CRC => {
                bytes.digests(count)?;
            }
            _ => return Err(invalid("unknown property in the packed streams")),
        }
    }
    if streams.pack_sizes.len() == count {
        Ok(())
    } else {
        Err(invalid("packed streams without sizes"))
    }
}

fn folders(bytes: &mut Bytes<'_>) -> Result<Vec<Folder>, CodecError> {
    if bytes.byte()? != FOLDER {
        return Err(invalid("folders missing"));
    }
    let count = bytes.count(MAX_ITEMS)?;
    if bytes.byte()? != 0 {
        return Err(invalid("folders stored outside the header"));
    }
    let mut folders = (0..count)
        .map(|_| folder(bytes))
        .collect::<Result<Vec<_>, _>>()?;
    if bytes.byte()? != UNPACK_SIZE {
        return Err(invalid("folder sizes missing"));
    }
    for folder in &mut folders {
        for output in 0..folder.outputs {
            let size = bytes.number()?;
            if output == folder.main {
                folder.size = size;
            }
        }
    }
    loop {
        match bytes.byte()? {
            END => return Ok(folders),
            CRC => {
                for (folder, crc) in folders.iter_mut().zip(bytes.digests(count)?) {
                    folder.crc = crc;
                }
            }
            _ => return Err(invalid("unknown property in the folders")),
        }
    }
}

fn folder_items(
    bytes: &mut Bytes<'_>,
    index: usize,
    folder: &Folder,
    count: u64,
    sized: bool,
) -> Result<Vec<Item>, CodecError> {
    let size = folder.size;
    let mut offset = 0u64;
    let mut items = Vec::new();
    for item in 0..count {
        let len = if item + 1 == count {
            size.checked_sub(offset)
                .ok_or_else(|| invalid("files larger than their folder"))?
        } else if sized {
            bytes.number()?
        } else {
            return Err(invalid("file sizes missing"));
        };
        items.push(Item {
            folder: index,
            offset,
            size: len,
            crc: (count == 1).then_some(folder.crc).flatten(),
        });
        offset = offset
            .checked_add(len)
            .ok_or_else(|| invalid("files larger than their folder"))?;
    }
    Ok(items)
}

fn unpack_counts(bytes: &mut Bytes<'_>, counts: &mut [u64]) -> Result<(), CodecError> {
    let mut total = 0u64;
    for count in counts {
        *count = bytes.number()?;
        total = total.saturating_add(*count);
    }
    if total > MAX_ITEMS {
        return Err(invalid("more items than Bonk reads"));
    }
    Ok(())
}

fn substreams(bytes: &mut Bytes<'_>, folders: &[Folder]) -> Result<Vec<Item>, CodecError> {
    let mut counts = vec![1u64; folders.len()];
    let mut id = bytes.byte()?;
    if id == UNPACK_STREAMS {
        unpack_counts(bytes, &mut counts)?;
        id = bytes.byte()?;
    }
    let mut items = Vec::new();
    for (index, (folder, count)) in folders.iter().zip(counts).enumerate() {
        items.extend(folder_items(bytes, index, folder, count, id == SIZE)?);
    }
    if id == SIZE {
        id = bytes.byte()?;
    }
    let mut checksums = None;
    loop {
        match id {
            END => return Ok(items),
            CRC => {
                once(&mut checksums, ())?;
                let unknown: Vec<&mut Item> =
                    items.iter_mut().filter(|item| item.crc.is_none()).collect();
                let digests = bytes.digests(unknown.len())?;
                for (item, crc) in unknown.into_iter().zip(digests) {
                    item.crc = crc;
                }
            }
            _ => return Err(invalid("unknown property in the files of a folder")),
        }
        id = bytes.byte()?;
    }
}

pub(super) fn streams(bytes: &mut Bytes<'_>) -> Result<Streams, CodecError> {
    let mut streams = Streams::default();
    let mut id = bytes.byte()?;
    if id == PACK_INFO {
        pack_info(bytes, &mut streams)?;
        id = bytes.byte()?;
    }
    if id == UNPACK_INFO {
        streams.folders = folders(bytes)?;
        id = bytes.byte()?;
    }
    if id == SUBSTREAMS {
        streams.items = substreams(bytes, &streams.folders)?;
        id = bytes.byte()?;
    } else {
        streams.items = streams
            .folders
            .iter()
            .enumerate()
            .map(|(index, folder)| Item {
                folder: index,
                offset: 0,
                size: folder.size,
                crc: folder.crc,
            })
            .collect();
    }
    if id == END {
        Ok(streams)
    } else {
        Err(invalid("unknown property in the streams"))
    }
}
