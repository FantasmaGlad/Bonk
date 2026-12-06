pub(super) const BLOCK: usize = 64;

/// Cuts a stream into the 64-byte blocks MD5 and SHA-1 compress, and pads the last one.
pub(super) struct Blocks {
    pending: [u8; BLOCK],
    filled: usize,
    length: u64,
}

impl Default for Blocks {
    fn default() -> Self {
        Self {
            pending: [0; BLOCK],
            filled: 0,
            length: 0,
        }
    }
}

impl Blocks {
    pub(super) fn update(&mut self, mut data: &[u8], mut compress: impl FnMut(&[u8; BLOCK])) {
        self.length = self.length.wrapping_add(data.len() as u64);
        while !data.is_empty() {
            let take = (BLOCK - self.filled).min(data.len());
            self.pending[self.filled..self.filled + take].copy_from_slice(&data[..take]);
            self.filled += take;
            data = &data[take..];
            if self.filled == BLOCK {
                compress(&self.pending);
                self.filled = 0;
            }
        }
    }

    // Padding of RFC 1321 and RFC 3174: one 1 bit, zeros, then the bit length on 8 bytes.
    pub(super) fn finish(
        mut self,
        length_bytes: fn(u64) -> [u8; 8],
        mut compress: impl FnMut(&[u8; BLOCK]),
    ) {
        let bits = self.length.wrapping_mul(8);
        self.pending[self.filled] = 0x80;
        self.pending[self.filled + 1..].fill(0);
        if self.filled + 1 > BLOCK - 8 {
            compress(&self.pending);
            self.pending.fill(0);
        }
        self.pending[BLOCK - 8..].copy_from_slice(&length_bytes(bits));
        compress(&self.pending);
    }
}

pub(super) fn words(block: &[u8; BLOCK], read: fn([u8; 4]) -> u32) -> [u32; 16] {
    let mut words = [0; 16];
    for (word, bytes) in words.iter_mut().zip(block.as_chunks::<4>().0) {
        *word = read(*bytes);
    }
    words
}
