use std::error::Error;
use std::fs;
use std::os::unix::fs::symlink;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};

use bonk_hal::Bus;

use super::*;
use crate::disc::{Family, Recording};

const WRITER: &str = include_str!("captures/udev-dvd-writer-blank-cd-r.txt");
const USB: &str =
    "devices/pci0000:00/0000:00:08.1/0000:03:00.3/usb1/1-1/1-1:1.0/host0/target0:0:0/0:0:0:0";
const SATA: &str = "devices/pci0000:00/0000:00:17.0/ata1/host1/target1:0:0/1:0:0:0";

struct Fake {
    base: PathBuf,
}

impl Fake {
    fn new() -> Result<Self, Box<dyn Error>> {
        static COUNTER: AtomicU32 = AtomicU32::new(0);
        let n = COUNTER.fetch_add(1, Ordering::Relaxed);
        let base = std::env::temp_dir().join(format!("bonk-optical-{}-{n}", std::process::id()));
        let fake = Self { base };
        fake.put("proc/self/mountinfo", "")?;
        fs::create_dir_all(fake.base.join("run/udev/data"))?;
        fs::create_dir_all(fake.base.join("sys/block"))?;
        fs::create_dir_all(fake.base.join("dev"))?;
        Ok(fake)
    }

    fn put(&self, rel: &str, content: &str) -> Result<(), Box<dyn Error>> {
        let path = self.base.join(rel);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(path, content)?;
        Ok(())
    }

    fn block(
        &self,
        name: &str,
        device: &str,
        devnum: &str,
        udev: &str,
    ) -> Result<(), Box<dyn Error>> {
        let dir = format!("sys/{device}/block/{name}");
        self.put(&format!("{dir}/dev"), &format!("{devnum}\n"))?;
        symlink(self.base.join(&dir), self.base.join("sys/block").join(name))?;
        self.put(&format!("run/udev/data/b{devnum}"), udev)
    }

    fn drives(&self) -> Result<Vec<Drive>, OpticalError> {
        drives(&LinuxRoots::under(&self.base))
    }
}

impl Drop for Fake {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.base);
    }
}

#[test]
fn blank_cd_r_in_a_usb_writer() -> Result<(), Box<dyn Error>> {
    let fake = Fake::new()?;
    fake.block("sr0", USB, "11:0", WRITER)?;
    fake.put(&format!("sys/{USB}/block/sr0/device/vendor"), "Slimtype\n")?;
    fake.put(
        &format!("sys/{USB}/block/sr0/device/model"),
        "DVD A  DS8A5SH  \n",
    )?;
    fake.block("sda", SATA, "8:0", "E:ID_TYPE=disk\n")?;
    let drives = fake.drives()?;
    assert_eq!(drives.len(), 1, "{drives:?}");
    let drive = &drives[0];
    assert_eq!(
        drive.id,
        "usb-Slimtype_DVD_A_DS8A5SH_000000000000000000000001-0:0"
    );
    assert_eq!(drive.path, "/dev/sr0");
    assert_eq!(drive.model, "Slimtype DVD A DS8A5SH");
    assert_eq!(drive.bus, Bus::Usb);
    assert!(drive.mount_points.is_empty());
    let labels: Vec<&str> = drive.records.iter().map(|kind| kind.label).collect();
    assert_eq!(
        labels,
        [
            "CD-R", "CD-RW", "DVD-R", "DVD-RAM", "DVD-RW", "DVD-R DL", "DVD+R", "DVD+RW",
            "DVD+R DL"
        ]
    );
    let disc = drive.disc.as_ref().ok_or("no disc read")?;
    let kind = disc.kind.ok_or("disc kind not read")?;
    assert_eq!(
        (kind.label, kind.family, kind.recording),
        ("CD-R", Family::Cd, Recording::Once)
    );
    assert_eq!(disc.state, Some(DiscState::Blank));
    Ok(())
}

#[test]
fn mounted_dvd_keeps_its_reader_busy_and_names_its_volume_and_size() -> Result<(), Box<dyn Error>> {
    let fake = Fake::new()?;
    fake.block(
        "sr0",
        SATA,
        "11:0",
        "E:ID_CDROM=1\nE:ID_CDROM_DVD=1\nE:ID_CDROM_MEDIA=1\nE:ID_CDROM_MEDIA_DVD=1\nE:ID_CDROM_MEDIA_STATE=complete\nE:ID_FS_TYPE=iso9660\nE:ID_FS_LABEL=Debian_13.2.0_amd64_n\n",
    )?;
    fake.put(&format!("sys/{SATA}/block/sr0/size"), "33888\n")?;
    fake.put(
        "proc/self/mountinfo",
        "36 25 11:0 / /media/disc ro,relatime - iso9660 /dev/sr0 ro\n",
    )?;
    let drives = fake.drives()?;
    let drive = drives.first().ok_or("no drive")?;
    assert_eq!(drive.mount_points, ["/media/disc"]);
    assert_eq!(drive.bus, Bus::Sata);
    assert!(drive.records.is_empty(), "a reader records nothing");
    let disc = drive.disc.as_ref().ok_or("no disc read")?;
    assert_eq!(disc.kind.map(|kind| kind.label), Some("DVD-ROM"));
    assert_eq!(disc.state, Some(DiscState::Complete));
    assert_eq!(disc.volume.as_deref(), Some("Debian_13.2.0_amd64_n"));
    assert_eq!(disc.size_bytes, Some(17_350_656));
    Ok(())
}

#[test]
fn empty_drive_and_disc_of_a_kind_left_out() -> Result<(), Box<dyn Error>> {
    let fake = Fake::new()?;
    fake.block("sr0", USB, "11:0", "E:ID_CDROM=1\nE:ID_CDROM_CD_R=1\n")?;
    fake.block(
        "sr1",
        SATA,
        "11:1",
        "E:ID_CDROM=1\nE:ID_CDROM_MEDIA=1\nE:ID_CDROM_MEDIA_HDDVD=1\nE:ID_CDROM_MEDIA_STATE=complete\n",
    )?;
    let drives = fake.drives()?;
    let paths: Vec<&str> = drives.iter().map(|drive| drive.path.as_str()).collect();
    assert_eq!(paths, ["/dev/sr0", "/dev/sr1"]);
    assert_eq!(drives[0].disc, None);
    assert_eq!(
        drives[1].disc,
        Some(Disc {
            kind: None,
            state: Some(DiscState::Complete),
            volume: None,
            size_bytes: None,
        })
    );
    Ok(())
}
