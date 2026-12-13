use std::time::{SystemTime, UNIX_EPOCH};

use bonk_core::format::Ids;
use std::fs;
use std::path::{Path, PathBuf};

use bonk_core::trace::TracedDevice;
use bonk_core::{BlockDevice, BlockError, DEFAULT_BLOCK_SIZE};
use bonk_hal::awake::Awake;
use bonk_hal::{
    Access, Disk, Elevation, FileDevice, FilterOptions, OpenTargetError, OpenedDisk,
    TargetIdentity, mount_points, reverify,
};

use super::types::{Deps, JobError, Target, TargetInfo, TargetKind, TraceIo, fail};
use crate::errors::Code;

pub(super) type OpenedTarget = (Box<dyn BlockDevice>, TargetInfo, Vec<String>);

/// Its identity is fixed once, at choice time: that is what is re-checked before opening, never a later
/// enumeration's (a disk swapped meanwhile would pass unnoticed).
pub(super) struct Chosen {
    pub(super) info: TargetInfo,
    pub(super) place: Place,
    pub(super) mounts: Vec<String>,
}

pub(super) enum Place {
    Disk(Disk),
    Image { path: PathBuf, size: Option<u64> },
}

fn size_unknown() -> JobError {
    fail(
        Code::InvalidArgument,
        "target image size unknown: give it with --size",
    )
}

impl Chosen {
    pub(super) fn known_size(&self) -> Result<u64, JobError> {
        self.info.size_bytes.ok_or_else(size_unknown)
    }

    /// What the plan must use before opening; 512 when the system does not say, or for an image file.
    pub(super) fn block_size(&self) -> u32 {
        self.disk()
            .and_then(|disk| disk.logical_block_size)
            .unwrap_or(DEFAULT_BLOCK_SIZE)
    }

    pub(super) fn disk(&self) -> Option<&Disk> {
        match &self.place {
            Place::Disk(disk) => Some(disk),
            Place::Image { .. } => None,
        }
    }
}

pub(super) fn keep_awake(target: &TargetInfo, deps: &Deps<'_>, why: &str) -> Awake {
    match target.kind {
        TargetKind::Disk => (deps.io.awake)(why),
        TargetKind::Image => Awake::none(),
    }
}

pub(super) fn map_open_target(err: OpenTargetError) -> JobError {
    let code = match &err {
        OpenTargetError::NotFound(_) => Code::DiskNotFound,
        OpenTargetError::Refused(_) => Code::TargetRefused,
        OpenTargetError::IdentityChanged { .. } => Code::IdentityChanged,
        OpenTargetError::Unmount(_) => Code::UnmountFailed,
    };
    fail(code, err)
}

pub(super) fn enumerate(deps: &Deps<'_>) -> Result<Vec<Disk>, JobError> {
    (deps.enumerate)().map_err(|e| fail(Code::of_enumeration(&e), e))
}

pub(super) fn choose(
    target: &Target,
    options: FilterOptions,
    deps: &Deps<'_>,
) -> Result<Chosen, JobError> {
    match target {
        Target::Disk(id) => choose_disk(id, options, deps),
        Target::Image { path, size } => choose_image(path, *size),
    }
}

fn choose_disk(id: &str, options: FilterOptions, deps: &Deps<'_>) -> Result<Chosen, JobError> {
    let disks = enumerate(deps)?;
    let found = disks
        .iter()
        .find(|d| d.id == id)
        .ok_or_else(|| map_open_target(OpenTargetError::NotFound(id.to_owned())))?;
    let identity = TargetIdentity::from(found);
    let disk = reverify(&identity, &disks, options).map_err(map_open_target)?;
    Ok(Chosen {
        info: TargetInfo {
            kind: TargetKind::Disk,
            id: Some(disk.id.clone()),
            path: disk.path.clone(),
            size_bytes: Some(disk.size_bytes),
        },
        mounts: mount_points(disk),
        place: Place::Disk(disk.clone()),
    })
}

fn choose_image(path: &Path, size: Option<u64>) -> Result<Chosen, JobError> {
    let size_bytes = match fs::metadata(path) {
        Ok(m) if m.is_file() => Some(m.len()),
        Ok(_) => {
            return Err(fail(
                Code::SourceUnreadable,
                format!("{} is not a regular image file", path.display()),
            ));
        }
        Err(_) => size,
    };
    Ok(Chosen {
        info: TargetInfo {
            kind: TargetKind::Image,
            id: None,
            path: path.display().to_string(),
            size_bytes,
        },
        place: Place::Image {
            path: path.to_owned(),
            size,
        },
        mounts: Vec::new(),
    })
}

fn open_error(err: BlockError) -> JobError {
    match &err {
        BlockError::Io(io) if io.kind() == std::io::ErrorKind::PermissionDenied => {
            fail(Code::DeviceOpenDenied, err)
        }
        _ => fail(Code::WriteFailed, err),
    }
}

/// Only once closed: the service skips disks opened exclusively, and a stale table lasts until replug.
pub(super) fn reread_table(disk: &Path, elevation: Elevation, deps: &Deps<'_>) {
    if let Err(error) = (deps.io.rescan)(disk, elevation) {
        log::warn!(
            target: "bonk::write",
            error = error.to_string().as_str();
            "partition table not reread: unplug and replug the disk"
        );
    }
}

pub(super) struct OpenRequest {
    pub(super) options: FilterOptions,
    pub(super) access: Access,
    pub(super) elevation: Elevation,
    pub(super) size_hint: Option<u64>,
    pub(super) trace_io: Option<TraceIo>,
}

impl OpenRequest {
    pub(super) fn read_write(
        options: FilterOptions,
        elevation: Elevation,
        trace_io: Option<TraceIo>,
        size_hint: Option<u64>,
    ) -> Self {
        Self {
            options,
            access: Access::ReadWrite,
            elevation,
            size_hint,
            trace_io,
        }
    }
}

pub(super) struct OpenedForWriting {
    pub(super) device: Box<dyn BlockDevice>,
    pub(super) info: TargetInfo,
    pub(super) unmounted: Vec<String>,
    pub(super) ids: Ids,
    pub(super) identity: Option<TargetIdentity>,
}

pub(super) fn open_for_writing(
    chosen: Chosen,
    request: &OpenRequest,
    deps: &Deps<'_>,
    before: &str,
) -> Result<OpenedForWriting, JobError> {
    let seed = fresh_seed(&chosen.info.path);
    let identity = chosen.disk().map(TargetIdentity::from);
    let (device, info, unmounted) = open_target(chosen, request, deps)?;
    if (deps.io.cancelled)() {
        return Err(fail(Code::Cancelled, format!("cancelled before {before}")));
    }
    Ok(OpenedForWriting {
        device,
        info,
        unmounted,
        ids: Ids::from_seed(&seed),
        identity,
    })
}

/// Two formats must not give the same GUIDs. The only clock and randomness of formatting: `bonk-core` has
/// none, so its tests stay deterministic.
pub(super) fn fresh_seed(target: &str) -> Vec<u8> {
    use std::hash::{BuildHasher, RandomState};

    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_nanos());
    let random = RandomState::new().hash_one(target);
    format!("{target}:{nanos}:{}:{random}", std::process::id()).into_bytes()
}

pub(super) fn open_read_only(
    target: &Target,
    options: FilterOptions,
    elevation: Elevation,
    trace_io: Option<TraceIo>,
    deps: &Deps<'_>,
) -> Result<(Box<dyn BlockDevice>, TargetInfo), JobError> {
    let chosen = choose(target, options, deps)?;
    let (device, info, _) = open_target(
        chosen,
        &OpenRequest {
            options,
            access: Access::ReadOnly,
            elevation,
            size_hint: None,
            trace_io,
        },
        deps,
    )?;
    Ok((device, info))
}

pub(super) fn open_target(
    chosen: Chosen,
    request: &OpenRequest,
    deps: &Deps<'_>,
) -> Result<OpenedTarget, JobError> {
    let (device, unmounted) = match &chosen.place {
        Place::Disk(disk) => open_disk(disk, request, deps)?,
        Place::Image { path, size } => (open_image(path, *size, request)?, Vec::new()),
    };
    let device = traced(device, request.trace_io, chosen.disk().is_some());
    let mut info = chosen.info;
    info.size_bytes = Some(device.size());
    Ok((device, info, unmounted))
}

fn open_disk(
    disk: &Disk,
    request: &OpenRequest,
    deps: &Deps<'_>,
) -> Result<(Box<dyn BlockDevice>, Vec<String>), JobError> {
    let &OpenRequest {
        options,
        access,
        elevation,
        ..
    } = request;
    let identity = TargetIdentity::from(disk);
    // Rights first: a refusal must leave the key neither unmounted nor touched.
    let prepared = (deps.io.prepare)(Path::new(&disk.path), access, elevation);
    if (deps.io.cancelled)() {
        return Err(fail(Code::Cancelled, "cancelled before opening the disk"));
    }
    prepared.map_err(open_error)?;
    // Unmount only to write: reading a mounted volume does not disturb it.
    let unmounted = if access == Access::ReadWrite {
        (deps.io.unmount)(disk, elevation).map_err(map_open_target)?
    } else {
        Vec::new()
    };
    let fresh = enumerate(deps)?;
    let again = reverify(&identity, &fresh, options).map_err(map_open_target)?;
    let opened = (deps.io.open_node)(Path::new(&again.path), access, elevation);
    if (deps.io.cancelled)() {
        return Err(fail(Code::Cancelled, "cancelled before opening the disk"));
    }
    let OpenedDisk { device, disk: held } = opened.map_err(open_error)?;
    // The path may have been taken by another disk since the check above: only what the open handle
    // shows decides.
    reverify(&identity, std::slice::from_ref(&held), options).map_err(map_open_target)?;
    if device.size() != identity.size_bytes {
        return Err(map_open_target(OpenTargetError::IdentityChanged {
            expected: Box::new(identity.clone()),
            actual: Box::new(TargetIdentity {
                size_bytes: device.size(),
                ..identity
            }),
        }));
    }
    Ok((device, unmounted))
}

fn open_image(
    path: &Path,
    size: Option<u64>,
    request: &OpenRequest,
) -> Result<Box<dyn BlockDevice>, JobError> {
    let device = if path.exists() {
        FileDevice::open(path, request.access, DEFAULT_BLOCK_SIZE).map_err(open_error)?
    } else if request.access == Access::ReadWrite {
        let wanted = size.or(request.size_hint).ok_or_else(size_unknown)?;
        FileDevice::create(
            path,
            wanted.div_ceil(u64::from(DEFAULT_BLOCK_SIZE)) * u64::from(DEFAULT_BLOCK_SIZE),
            DEFAULT_BLOCK_SIZE,
        )
        .map_err(open_error)?
    } else {
        return Err(fail(
            Code::SourceUnreadable,
            format!("{}: file missing", path.display()),
        ));
    };
    Ok(Box::new(device))
}

/// Data of a real disk is never logged, even on request.
fn traced(
    device: Box<dyn BlockDevice>,
    trace_io: Option<TraceIo>,
    is_disk: bool,
) -> Box<dyn BlockDevice> {
    let Some(mode) = trace_io else {
        return device;
    };
    let head = mode == TraceIo::Data && !is_disk;
    if mode == TraceIo::Data && !head {
        log::warn!(target: "bonk::write", "--trace-io=data ignored: reserved for image files");
    }
    Box::new(TracedDevice::new(device, head))
}
