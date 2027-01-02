// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use super::*;

struct CutPower {
    inner: MemoryDevice,
    sectors_left: usize,
}

impl BlockDevice for CutPower {
    fn size(&self) -> u64 {
        self.inner.size()
    }
    fn block_size(&self) -> u32 {
        self.inner.block_size()
    }
    fn read_at(&self, offset: u64, buf: &mut [u8]) -> Result<(), BlockError> {
        self.inner.read_at(offset, buf)
    }
    fn write_at(&mut self, offset: u64, data: &[u8]) -> Result<(), BlockError> {
        let kept = data.len().min(self.sectors_left * 512);
        self.inner.write_at(offset, &data[..kept])?;
        self.sectors_left -= kept / 512;
        if kept < data.len() {
            return Err(std::io::Error::other("power lost").into());
        }
        Ok(())
    }
    fn flush(&mut self) -> Result<(), BlockError> {
        self.inner.flush()
    }
}

fn damaged_primary_and_backup_table_at(lba: u64) -> Vec<u8> {
    let mut disk = image();
    let (from, to) = ((4096 - 33) * 512, lba as usize * 512);
    disk.copy_within(from..from + 32 * 512, to);
    put_u64(&mut disk, 4095 * 512 + 72, lba);
    reseal(&mut disk, 4095);
    disk[512 + 40] ^= 0xFF;
    disk
}

#[test]
fn power_lost_at_any_sector_leaves_a_table_to_repair_from() -> Result<(), Box<dyn std::error::Error>>
{
    let whole = 32 + 1 + 32 + 1;
    for table in [4096 - 33, 4096 - 36, 4096 - 64] {
        for sectors_left in 0..=whole {
            let mut dev = CutPower {
                inner: MemoryDevice::from_bytes(damaged_primary_and_backup_table_at(table), 512)?,
                sectors_left,
            };
            let cut = repair_gpt(&mut dev);
            assert_eq!(cut.is_ok(), sectors_left == whole, "{table} {sectors_left}");
            let mut dev = dev.inner;
            if needs_repair(&inspect(&dev)?) {
                repair_gpt(&mut dev).map_err(|e| format!("{table} {sectors_left}: {e}"))?;
            }
            let after = inspect(&dev)?;
            assert!(!needs_repair(&after), "{table} {sectors_left}");
            assert_eq!(after.gpt.map(|gpt| gpt.entries.len()), Some(2));
        }
    }
    Ok(())
}
