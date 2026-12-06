// Microsoft FAT specification, section 6.1: what a short name may hold besides letters and digits.
const SHORT_PUNCTUATION: &[u8] = b"$%'-_@~`!(){}^#&";

pub(super) fn short_name(part: &str) -> Option<[u8; 11]> {
    let (base, extension) = part.rsplit_once('.').unwrap_or((part, ""));
    let plain = |text: &str, max: usize| {
        !text.is_empty()
            && text.len() <= max
            && text
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || SHORT_PUNCTUATION.contains(&b))
    };
    if !plain(base, 8) || !(extension.is_empty() || plain(extension, 3)) {
        return None;
    }
    let mut name = [b' '; 11];
    name[..base.len()].copy_from_slice(base.to_ascii_uppercase().as_bytes());
    name[8..8 + extension.len()].copy_from_slice(extension.to_ascii_uppercase().as_bytes());
    Some(name)
}

// Microsoft FAT specification, section 7: 13 UTF-16 units per entry at these offsets, stored last first, tied
// to their short entry by its checksum.
pub(crate) const LONG_NAME_SLOTS: [usize; 13] = [1, 3, 5, 7, 9, 14, 16, 18, 20, 22, 24, 28, 30];
#[derive(Debug, Default)]
pub(super) struct LongName {
    units: Vec<u16>,
    checksum: Option<u8>,
    next: u8,
}

impl LongName {
    pub(super) fn push(&mut self, raw: &[u8; 32]) {
        let order = raw[0] & 0x1F;
        if raw[0] & 0x40 != 0 {
            *self = Self {
                units: Vec::new(),
                checksum: Some(raw[13]),
                next: order,
            };
        }
        if order == 0 || order != self.next || self.checksum != Some(raw[13]) {
            *self = Self::default();
            return;
        }
        let mut units: Vec<u16> = LONG_NAME_SLOTS
            .iter()
            .map(|&at| u16::from_le_bytes([raw[at], raw[at + 1]]))
            .collect();
        units.append(&mut self.units);
        self.units = units;
        self.next = order - 1;
    }

    pub(super) fn take(&mut self, short: &[u8; 11]) -> Option<String> {
        let done = std::mem::take(self);
        if done.next != 0 || done.checksum != Some(short_checksum(short)) {
            return None;
        }
        let end = done
            .units
            .iter()
            .position(|unit| *unit == 0)
            .unwrap_or(done.units.len());
        String::from_utf16(&done.units[..end]).ok()
    }
}

pub(crate) fn short_checksum(short: &[u8; 11]) -> u8 {
    short
        .iter()
        .fold(0u8, |sum, byte| sum.rotate_right(1).wrapping_add(*byte))
}
