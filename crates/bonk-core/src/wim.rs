use std::fmt;

const HEADER_LEN: usize = 208;
const MAGIC: &[u8; 8] = b"MSWIM\0\0\0";
const ENTRY_LEN: usize = 50;
const RESOURCE_METADATA: u8 = 0x02;
/// Files compressed together (LZMS, `install.esd`): splitting would mean recompressing.
const RESOURCE_SOLID: u8 = 0x10;
const FLAG_SPANNED: u32 = 0x08;

const AT_FLAGS: usize = 16;
const AT_PART: usize = 40;
const AT_TOTAL_PARTS: usize = 42;
const AT_LOOKUP: usize = 48;
const AT_XML: usize = 72;
const AT_BOOT: usize = 96;
const AT_INTEGRITY: usize = 124;
const RESOURCE_LEN: usize = 24;
/// Five million resources: the table is read in one piece, and no install image comes close.
const MAX_LOOKUP_BYTES: u64 = 256 << 20;

#[derive(Debug, PartialEq, Eq)]
pub enum WimError {
    NotWim,
    Malformed(&'static str),
    Solid,
    ResourceTooLarge(u64),
}

impl fmt::Display for WimError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotWim => f.write_str("not a WIM file"),
            Self::Malformed(what) => write!(f, "WIM unreadable: {what}"),
            Self::Solid => f.write_str(
                "WIM with solid resources (install.esd) over 4 GiB: FAT32 cannot hold it and it cannot be split without recompressing it; use Microsoft's ISO of this Windows, or an image whose install.esd is under 4 GiB",
            ),
            Self::ResourceTooLarge(len) => {
                write!(f, "a resource of {len} bytes fits in no part")
            }
        }
    }
}

impl std::error::Error for WimError {}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Segment {
    Bytes(Vec<u8>),
    Source { offset: u64, len: u64 },
}

impl Segment {
    #[must_use]
    pub fn len(&self) -> u64 {
        match self {
            Self::Bytes(bytes) => bytes.len() as u64,
            Self::Source { len, .. } => *len,
        }
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Resource {
    stored: u64,
    flags: u8,
    offset: u64,
    original: u64,
}

impl Resource {
    fn read(bytes: &[u8]) -> Self {
        let word = |at: usize| {
            let mut field = [0; 8];
            field.copy_from_slice(&bytes[at..at + 8]);
            u64::from_le_bytes(field)
        };
        let first = word(0);
        Self {
            stored: first & 0x00FF_FFFF_FFFF_FFFF,
            flags: bytes[7],
            offset: word(8),
            original: word(16),
        }
    }

    fn encode(self) -> [u8; RESOURCE_LEN] {
        let mut out = [0; RESOURCE_LEN];
        out[..8].copy_from_slice(&self.stored.to_le_bytes());
        out[7] = self.flags;
        out[8..16].copy_from_slice(&self.offset.to_le_bytes());
        out[16..24].copy_from_slice(&self.original.to_le_bytes());
        out
    }

    const NONE: Self = Self {
        stored: 0,
        flags: 0,
        offset: 0,
        original: 0,
    };
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Header {
    pub lookup_offset: u64,
    pub lookup_len: u64,
}

/// # Errors
/// [`WimError::NotWim`] without a signature; a compressed table, an already split WIM or a table outside
/// the file of `file_size` bytes is refused.
pub fn read_header(header: &[u8], file_size: u64) -> Result<Header, WimError> {
    if header.len() < HEADER_LEN || &header[..8] != MAGIC {
        return Err(WimError::NotWim);
    }
    let total = u16::from_le_bytes([header[AT_TOTAL_PARTS], header[AT_TOTAL_PARTS + 1]]);
    if total > 1 {
        return Err(WimError::Malformed("WIM already split"));
    }
    let lookup = Resource::read(&header[AT_LOOKUP..AT_LOOKUP + RESOURCE_LEN]);
    if lookup.flags & 0x04 != 0 {
        return Err(WimError::Malformed("compressed resource table"));
    }
    if lookup
        .offset
        .checked_add(lookup.stored)
        .is_none_or(|end| end > file_size)
    {
        return Err(WimError::Malformed("resource table outside the file"));
    }
    if lookup.stored > MAX_LOOKUP_BYTES {
        return Err(WimError::Malformed("resource table too large"));
    }
    Ok(Header {
        lookup_offset: lookup.offset,
        lookup_len: lookup.stored,
    })
}

/// # Errors
/// Malformed table.
pub(crate) fn has_solid_resources(lookup: &[u8]) -> Result<bool, WimError> {
    if !lookup.len().is_multiple_of(ENTRY_LEN) {
        return Err(WimError::Malformed("resource table"));
    }
    Ok(lookup
        .as_chunks::<ENTRY_LEN>()
        .0
        .iter()
        .any(|entry| Resource::read(entry).flags & RESOURCE_SOLID != 0))
}

#[derive(Default)]
struct Part {
    entries: Vec<Entry>,
    resources_len: u64,
}

impl Part {
    fn table_len(&self) -> u64 {
        (self.entries.len() * ENTRY_LEN) as u64
    }
}

/// Each item lists the segments of one file, in order (`install.swm`, `install2.swm`...). All metadata goes
/// to the first part, which the installer reads first. No part exceeds `part_limit` bytes.
///
/// # Errors
/// [`WimError::Solid`], [`WimError::ResourceTooLarge`], or an inconsistent structure.
pub fn split(
    header: &[u8],
    lookup: &[u8],
    file_size: u64,
    part_limit: u64,
) -> Result<Vec<Vec<Segment>>, WimError> {
    read_header(header, file_size)?;
    if has_solid_resources(lookup)? {
        return Err(WimError::Solid);
    }
    let xml = Resource::read(&header[AT_XML..AT_XML + RESOURCE_LEN]);
    let boot = Resource::read(&header[AT_BOOT..AT_BOOT + RESOURCE_LEN]);
    let items = metadata_first(lookup, file_size)?;
    if xml
        .offset
        .checked_add(xml.stored)
        .is_none_or(|end| end > file_size)
    {
        return Err(WimError::Malformed("XML outside the file"));
    }
    let parts = pack(items, HEADER_LEN as u64 + xml.stored, part_limit)?;
    let total = u16::try_from(parts.len()).map_err(|_| WimError::Malformed("too many parts"))?;
    let mut files = Vec::with_capacity(parts.len());
    for (index, part) in parts.iter().enumerate() {
        let number = u16::try_from(index + 1).map_err(|_| WimError::Malformed("too many parts"))?;
        files.push(part_file(header, part, number, total, xml, boot));
    }
    Ok(files)
}

type Entry = (Resource, [u8; ENTRY_LEN - RESOURCE_LEN]);

fn metadata_first(lookup: &[u8], file_size: u64) -> Result<Vec<Entry>, WimError> {
    let mut metadata = Vec::new();
    let mut streams = Vec::new();
    for raw in lookup.as_chunks::<ENTRY_LEN>().0 {
        let resource = Resource::read(raw);
        if resource
            .offset
            .checked_add(resource.stored)
            .is_none_or(|end| end > file_size)
        {
            return Err(WimError::Malformed("resource outside the file"));
        }
        let mut rest = [0; ENTRY_LEN - RESOURCE_LEN];
        rest.copy_from_slice(&raw[RESOURCE_LEN..]);
        if resource.flags & RESOURCE_METADATA != 0 {
            metadata.push((resource, rest));
        } else {
            streams.push((resource, rest));
        }
    }
    metadata.extend(streams);
    Ok(metadata)
}

/// `fixed` is what every part carries besides its resources and table: header and XML.
fn pack(items: Vec<Entry>, fixed: u64, part_limit: u64) -> Result<Vec<Part>, WimError> {
    let mut parts = vec![Part::default()];
    for item in items {
        let need = |part: &Part| {
            fixed + part.resources_len + item.0.stored + part.table_len() + ENTRY_LEN as u64
        };
        if fixed + item.0.stored + ENTRY_LEN as u64 > part_limit {
            return Err(WimError::ResourceTooLarge(item.0.stored));
        }
        if parts.last().is_some_and(|part| need(part) > part_limit) {
            parts.push(Part::default());
        }
        if let Some(part) = parts.last_mut() {
            part.resources_len += item.0.stored;
            part.entries.push(item);
        }
    }
    Ok(parts)
}

struct Placed {
    sources: Vec<Segment>,
    table: Vec<u8>,
    end: u64,
    boot: Resource,
}

fn place_entries(part: &Part, number: u16, boot: Resource) -> Placed {
    let mut position = HEADER_LEN as u64;
    let mut sources = Vec::new();
    let mut table = Vec::with_capacity(part.entries.len() * ENTRY_LEN);
    let mut new_boot = Resource::NONE;
    for (resource, rest) in &part.entries {
        let placed = Resource {
            offset: position,
            ..*resource
        };
        if resource.offset == boot.offset
            && boot.stored != 0
            && resource.flags & RESOURCE_METADATA != 0
        {
            new_boot = placed;
        }
        table.extend_from_slice(&placed.encode());
        table.extend_from_slice(rest);
        let at = table.len() - (ENTRY_LEN - RESOURCE_LEN);
        table[at..at + 2].copy_from_slice(&number.to_le_bytes());
        sources.push(Segment::Source {
            offset: resource.offset,
            len: resource.stored,
        });
        position += resource.stored;
    }
    Placed {
        sources,
        table,
        end: position,
        boot: new_boot,
    }
}

fn part_file(
    header: &[u8],
    part: &Part,
    number: u16,
    total: u16,
    xml: Resource,
    boot: Resource,
) -> Vec<Segment> {
    let placed = place_entries(part, number, boot);
    let lookup = Resource {
        stored: placed.table.len() as u64,
        flags: 0,
        offset: placed.end,
        original: placed.table.len() as u64,
    };
    let xml_placed = Resource {
        offset: placed.end + placed.table.len() as u64,
        ..xml
    };
    let head = part_header(header, number, total, lookup, xml_placed, placed.boot);
    let mut segments = vec![Segment::Bytes(head)];
    segments.extend(placed.sources);
    segments.push(Segment::Bytes(placed.table));
    segments.push(Segment::Source {
        offset: xml.offset,
        len: xml.stored,
    });
    segments
}

fn part_header(
    header: &[u8],
    number: u16,
    total: u16,
    lookup: Resource,
    xml: Resource,
    boot: Resource,
) -> Vec<u8> {
    let mut head = header[..HEADER_LEN].to_vec();
    let flags = u32::from_le_bytes([
        head[AT_FLAGS],
        head[AT_FLAGS + 1],
        head[AT_FLAGS + 2],
        head[AT_FLAGS + 3],
    ]);
    head[AT_FLAGS..AT_FLAGS + 4].copy_from_slice(&(flags | FLAG_SPANNED).to_le_bytes());
    head[AT_PART..AT_PART + 2].copy_from_slice(&number.to_le_bytes());
    head[AT_TOTAL_PARTS..AT_TOTAL_PARTS + 2].copy_from_slice(&total.to_le_bytes());
    head[AT_LOOKUP..AT_LOOKUP + RESOURCE_LEN].copy_from_slice(&lookup.encode());
    head[AT_XML..AT_XML + RESOURCE_LEN].copy_from_slice(&xml.encode());
    head[AT_BOOT..AT_BOOT + RESOURCE_LEN].copy_from_slice(&boot.encode());
    // Integrity hashes cover the source file: a part has none.
    head[AT_INTEGRITY..AT_INTEGRITY + RESOURCE_LEN].fill(0);
    head
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    fn wim(streams: usize, each: u64, solid: bool) -> (Vec<u8>, Vec<u8>, u64) {
        let mut table = Vec::new();
        let mut position = HEADER_LEN as u64;
        let mut entry = |flags: u8, len: u64, tag: u8, position: &mut u64| {
            let resource = Resource {
                stored: len,
                flags,
                offset: *position,
                original: len,
            };
            table.extend_from_slice(&resource.encode());
            table.extend_from_slice(&1u16.to_le_bytes());
            table.extend_from_slice(&1u32.to_le_bytes());
            table.extend_from_slice(&[tag; 20]);
            *position += len;
        };
        entry(RESOURCE_METADATA, 100, 0xAA, &mut position);
        for n in 0..streams {
            entry(
                if solid { RESOURCE_SOLID } else { 0 },
                each,
                n as u8,
                &mut position,
            );
        }
        let mut header = vec![0; HEADER_LEN];
        header[..8].copy_from_slice(MAGIC);
        header[AT_PART] = 1;
        header[AT_TOTAL_PARTS] = 1;
        let lookup = Resource {
            stored: table.len() as u64,
            flags: 0,
            offset: position,
            original: table.len() as u64,
        };
        header[AT_LOOKUP..AT_LOOKUP + RESOURCE_LEN].copy_from_slice(&lookup.encode());
        let xml = Resource {
            stored: 50,
            flags: 0,
            offset: position + table.len() as u64,
            original: 50,
        };
        header[AT_XML..AT_XML + RESOURCE_LEN].copy_from_slice(&xml.encode());
        let meta = Resource {
            stored: 100,
            flags: RESOURCE_METADATA,
            offset: HEADER_LEN as u64,
            original: 100,
        };
        header[AT_BOOT..AT_BOOT + RESOURCE_LEN].copy_from_slice(&meta.encode());
        header[AT_INTEGRITY] = 9;
        let size = xml.offset + 50;
        (header, table, size)
    }

    fn total(segments: &[Segment]) -> u64 {
        segments.iter().map(Segment::len).sum()
    }

    fn sources(segments: &[Segment]) -> Vec<(u64, u64)> {
        segments
            .iter()
            .filter_map(|s| match s {
                Segment::Source { offset, len } => Some((*offset, *len)),
                Segment::Bytes(_) => None,
            })
            .collect()
    }

    fn assert_part(part: &[Segment], index: usize, limit: u64) {
        assert!(total(part) <= limit, "{}", total(part));
        let Segment::Bytes(head) = &part[0] else {
            panic!()
        };
        assert_eq!(head.len(), HEADER_LEN);
        assert_eq!(
            u16::from_le_bytes([head[AT_PART], head[AT_PART + 1]]),
            index as u16 + 1
        );
        assert_eq!(head[AT_TOTAL_PARTS], 3);
        assert_eq!(head[AT_FLAGS] & FLAG_SPANNED as u8, FLAG_SPANNED as u8);
        assert_eq!(head[AT_INTEGRITY], 0);
        let lookup = Resource::read(&head[AT_LOOKUP..AT_LOOKUP + RESOURCE_LEN]);
        let Segment::Bytes(table) = &part[part.len() - 2] else {
            panic!()
        };
        assert_eq!(lookup.stored, table.len() as u64);
        let mut position = HEADER_LEN as u64;
        for entry in table.as_chunks::<ENTRY_LEN>().0 {
            let resource = Resource::read(entry);
            assert_eq!(resource.offset, position);
            assert_eq!(u16::from_le_bytes([entry[24], entry[25]]), index as u16 + 1);
            position += resource.stored;
        }
        assert_eq!(lookup.offset, position);
        let xml = Resource::read(&head[AT_XML..AT_XML + RESOURCE_LEN]);
        assert_eq!(xml.offset, position + lookup.stored);
        assert_eq!(xml.offset + xml.stored, total(part));
    }

    #[test]
    fn each_chunk_has_its_resources_table_and_header() {
        let (header, table, size) = wim(5, 1000, false);
        let limit = 2500;
        let parts = split(&header, &table, size, limit).unwrap();
        assert_eq!(parts.len(), 3);
        let mut seen = Vec::new();
        for (index, part) in parts.iter().enumerate() {
            assert_part(part, index, limit);
            seen.extend(sources(part));
        }
        let (xml_offset, xml_len) = (size - 50, 50);
        let resources: Vec<_> = seen.iter().filter(|s| s.0 != xml_offset).collect();
        assert_eq!(resources.len(), 6);
        assert_eq!(
            seen.iter().filter(|s| **s == (xml_offset, xml_len)).count(),
            3
        );
    }

    #[test]
    fn boot_resource_stays_in_the_first_chunk() {
        let (header, table, size) = wim(5, 1000, false);
        let parts = split(&header, &table, size, 2500).unwrap();
        let Segment::Bytes(first) = &parts[0][0] else {
            panic!()
        };
        let boot = Resource::read(&first[AT_BOOT..AT_BOOT + RESOURCE_LEN]);
        assert_eq!(boot.offset, HEADER_LEN as u64);
        let Segment::Bytes(second) = &parts[1][0] else {
            panic!()
        };
        assert_eq!(
            Resource::read(&second[AT_BOOT..AT_BOOT + RESOURCE_LEN]),
            Resource::NONE
        );
    }

    #[test]
    fn refusals_are_reported() {
        let (header, table, size) = wim(2, 1000, true);
        assert_eq!(split(&header, &table, size, 1 << 20), Err(WimError::Solid));
        let (header, table, size) = wim(1, 10_000, false);
        assert_eq!(
            split(&header, &table, size, 2000),
            Err(WimError::ResourceTooLarge(10_000))
        );
        assert_eq!(read_header(&[0; 208], 208), Err(WimError::NotWim));
        assert_eq!(read_header(b"MSWIM", 5), Err(WimError::NotWim));
        let (mut header, table, size) = wim(1, 10, false);
        header[AT_TOTAL_PARTS] = 2;
        assert!(split(&header, &table, size, 1 << 20).is_err());
        let (header, table, _) = wim(1, 10, false);
        assert!(split(&header, &table, 5, 1 << 20).is_err());
    }

    #[test]
    fn table_announced_outside_the_file_is_refused_before_reading() {
        let (mut header, _, size) = wim(1, 10, false);
        assert!(read_header(&header, size).is_ok());
        let at = AT_LOOKUP;
        header[at..at + 7].copy_from_slice(&[0xff; 7]);
        assert_eq!(
            read_header(&header, size),
            Err(WimError::Malformed("resource table outside the file"))
        );
    }

    #[test]
    fn oversized_table_is_refused_before_reading() {
        let (mut header, _, _) = wim(1, 10, false);
        let stored = MAX_LOOKUP_BYTES + 1;
        header[AT_LOOKUP..AT_LOOKUP + 7].copy_from_slice(&stored.to_le_bytes()[..7]);
        assert_eq!(
            read_header(&header, u64::MAX),
            Err(WimError::Malformed("resource table too large"))
        );
    }
}
