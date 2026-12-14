use std::fs::File;
use std::io;
use std::os::fd::{FromRawFd, RawFd};
use std::path::Path;
use std::sync::OnceLock;

use bonk_core::format::Filesystem;
use bonk_core::msc::{MassStorage, UsbDisk};
use bonk_core::{BlockDevice, BlockError};

use super::{Capability, Elevation, Missing, OpenedDisk, Platform, writing_capabilities};
use crate::disk::{Bus, Disk, DiskKind};
use crate::enumerate::{EnumerateError, SourceRead};
use crate::image::Access;
use crate::target::OpenTargetError;
use crate::usbfs::UsbfsTransport;

const FD_VARIABLE: &str = "TERMUX_USB_FD";

/// The one drive `termux-usb -E -e` handed over: Android grants it to Termux:API, which passes an open usbfs
/// node in `TERMUX_USB_FD`. Without root there is no other way to a drive.
pub(crate) struct Termux {
    fd: RawFd,
    node: String,
}

fn parse_fd(text: &str) -> Option<RawFd> {
    text.trim().parse().ok().filter(|fd: &RawFd| *fd >= 0)
}

/// Read once: the descriptor lives as long as the process.
pub(crate) fn from_env() -> Option<&'static Termux> {
    static TERMUX: OnceLock<Option<Termux>> = OnceLock::new();
    TERMUX
        .get_or_init(|| {
            let fd = parse_fd(&std::env::var(FD_VARIABLE).ok()?)?;
            let node = std::fs::read_link(format!("/proc/self/fd/{fd}"))
                .ok()
                .map_or_else(|| format!("fd-{fd}"), |path| path.display().to_string());
            Some(Termux { fd, node })
        })
        .as_ref()
}

#[must_use]
pub fn usb_port(node: &str) -> String {
    node.strip_prefix("/dev/bus/usb/")
        .unwrap_or(node)
        .replace('/', "-")
}

#[must_use]
pub fn usb_id(node: &str, serial: Option<&str>) -> String {
    let port = usb_port(node);
    match serial {
        Some(serial) => format!("usb-{serial}-{port}"),
        None => format!("usb-{port}"),
    }
}

pub struct HandedOver {
    pub transport: UsbfsTransport,
    pub id: String,
    pub node: String,
    pub serial: Option<String>,
}

pub fn handed_over() -> Option<io::Result<HandedOver>> {
    from_env().map(Termux::hand_over)
}

impl Termux {
    fn hand_over(&self) -> io::Result<HandedOver> {
        let mut transport = self.transport()?;
        let serial = transport.serial();
        Ok(HandedOver {
            id: usb_id(&self.node, serial.as_deref()),
            node: self.node.clone(),
            serial,
            transport,
        })
    }

    /// On a copy of the descriptor: each opening claims and releases the drive on its own.
    fn transport(&self) -> io::Result<UsbfsTransport> {
        // SAFETY: `dup` only reads the given descriptor; a failure is checked right after.
        let copy = unsafe { libc::dup(self.fd) };
        if copy < 0 {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: `copy` was just created by `dup` and has no other owner.
        UsbfsTransport::from_device(unsafe { File::from_raw_fd(copy) })
    }

    fn open_described(&self) -> Result<(UsbDisk<UsbfsTransport>, Disk), BlockError> {
        let handed = self.hand_over().map_err(BlockError::Io)?;
        let drive = UsbDisk::open(handed.transport)?;
        let model = drive
            .inquiry()
            .map(|found| {
                format!("{} {}", found.vendor, found.product)
                    .trim()
                    .to_owned()
            })
            .unwrap_or_default();
        let disk = Disk {
            id: handed.id,
            path: handed.node,
            model,
            serial: handed.serial,
            size_bytes: drive.size(),
            bus: Bus::Usb,
            kind: DiskKind::Physical,
            removable_flag: true,
            logical_block_size: Some(drive.block_size()),
            location: None,
            fs_type: None,
            holders: Vec::new(),
            partitions: Vec::new(),
        };
        Ok((drive, disk))
    }

    fn not_this_drive(&self, path: &Path) -> BlockError {
        BlockError::Io(io::Error::new(
            io::ErrorKind::NotFound,
            format!(
                "{}: only {} was handed over by termux-usb",
                path.display(),
                self.node
            ),
        ))
    }
}

impl Platform for Termux {
    fn enumerate(&self) -> Result<Vec<Disk>, EnumerateError> {
        let io_error = |source: io::Error| EnumerateError::Io {
            what: self.node.clone(),
            source,
        };
        let handed = self.hand_over().map_err(io_error)?;
        if MassStorage::new(handed.transport)
            .inquiry()
            .is_ok_and(|found| found.is_optical())
        {
            return Ok(Vec::new());
        }
        let (_, disk) = self
            .open_described()
            .map_err(|e| io_error(io::Error::other(e.to_string())))?;
        Ok(vec![disk])
    }

    fn enumerate_recorded(&self) -> (Result<Vec<Disk>, EnumerateError>, Vec<SourceRead>) {
        (self.enumerate(), Vec::new())
    }

    fn enumerate_from_capture(&self, _reads: &[SourceRead]) -> Result<Vec<Disk>, EnumerateError> {
        Err(EnumerateError::Unsupported { os: "termux" })
    }

    /// Claiming the interface detached the system's driver: nothing stays mounted.
    fn unmount(&self, _disk: &Disk, _elevation: Elevation) -> Result<Vec<String>, OpenTargetError> {
        Ok(Vec::new())
    }

    fn prepare_access(
        &self,
        _path: &Path,
        _access: Access,
        _elevation: Elevation,
        _cancelled: &dyn Fn() -> bool,
    ) -> Result<(), BlockError> {
        Ok(())
    }

    fn open_disk(
        &self,
        path: &Path,
        _access: Access,
        _elevation: Elevation,
        _cancelled: &dyn Fn() -> bool,
    ) -> Result<OpenedDisk, BlockError> {
        if path != Path::new(&self.node) {
            return Err(self.not_this_drive(path));
        }
        let (drive, disk) = self.open_described()?;
        Ok(OpenedDisk {
            device: Box::new(drive),
            disk,
        })
    }

    fn capabilities(&self) -> Vec<Capability> {
        let granted = Capability::no(
            "elevate",
            Missing::OsUnsupported,
            "termux-usb grants access to the drive, nothing else is needed",
        );
        writing_capabilities(granted, |_, name| {
            Capability::no(
                name,
                Missing::OsUnsupported,
                "no system formatting tool reaches the drive in Termux",
            )
        })
    }

    fn format_partition(
        &self,
        partition: &Path,
        _fs: Filesystem,
        _label: Option<&str>,
        _elevation: Elevation,
    ) -> Result<(), BlockError> {
        Err(BlockError::Io(io::Error::new(
            io::ErrorKind::Unsupported,
            format!(
                "{}: no system formatting tool reaches the drive in Termux",
                partition.display()
            ),
        )))
    }

    /// No kernel table to reread: the drive is driven over USB, not through a block device.
    fn rescan(&self, _disk: &Path, _elevation: Elevation) -> Result<(), BlockError> {
        Ok(())
    }

    fn is_privileged(&self) -> bool {
        false
    }

    fn kernel_release(&self) -> Option<String> {
        super::proc_kernel_release()
    }

    fn awake_advice(&self) -> Option<&'static str> {
        Some(
            "Termux does not keep the phone awake: run termux-wake-lock before the operation and termux-wake-unlock after it",
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn descriptor_read_from_the_variable() {
        assert_eq!(parse_fd("7"), Some(7));
        assert_eq!(parse_fd(" 12\n"), Some(12));
        assert_eq!(parse_fd("-1"), None);
        assert_eq!(parse_fd("seven"), None);
        assert_eq!(parse_fd(""), None);
    }

    #[test]
    fn termux_advises_its_own_wake_lock() {
        let termux = Termux {
            fd: 7,
            node: "/dev/bus/usb/001/004".to_owned(),
        };
        let advice = termux.awake_advice().unwrap_or_default();
        assert!(advice.contains("termux-wake-lock"), "{advice}");
    }

    #[test]
    fn id_like_the_app_one() {
        assert_eq!(
            usb_id("/dev/bus/usb/001/004", Some("AA00112233")),
            "usb-AA00112233-001-004"
        );
        assert_eq!(usb_id("/dev/bus/usb/002/009", None), "usb-002-009");
        assert_eq!(usb_id("fd-5", None), "usb-fd-5");
    }
}
