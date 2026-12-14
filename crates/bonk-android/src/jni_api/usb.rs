use std::fs::File;
use std::io;
use std::os::fd::{FromRawFd, RawFd};

use bonk_core::msc::{BulkTransport, UsbDisk};
use bonk_core::{BlockDevice, partition};
use bonk_hal::usbfs::UsbfsTransport;
use bonk_ops::job::{self, Optical};
use jni::EnvUnowned;
use jni::errors::Error;
use jni::objects::{JByteArray, JClass, JString};
use jni::sys::{jint, jlong};

use super::answer;
use crate::{bench, screen};

/// Duplicates the descriptor: the app's own stays with the app and closes with its connection.
pub(super) fn transport(fd: RawFd, descriptors: &[u8]) -> Result<UsbfsTransport, String> {
    // SAFETY: `dup` only touches the given descriptor, and a failure is checked right after.
    let copy = unsafe { libc::dup(fd) };
    if copy < 0 {
        return Err(std::io::Error::last_os_error().to_string());
    }
    // SAFETY: `copy` was just created by `dup` and has no other owner.
    let device = unsafe { File::from_raw_fd(copy) };
    let mut transport =
        UsbfsTransport::from_claimed(device, descriptors).map_err(|error| error.to_string())?;
    // An interrupted exchange (app killed, key given back) leaves the key waiting for a sequel nobody sends.
    // Some keys refuse this reset without needing it: a failure stops nothing.
    let _ = transport.reset();
    Ok(transport)
}

pub(super) fn optical(fd: RawFd, descriptors: Vec<u8>, id: String, path: String) -> Optical {
    let open = move || transport(fd, &descriptors).map_err(io::Error::other);
    Optical::usb(open, id, path)
}

fn probe(fd: RawFd, descriptors: &[u8]) -> Result<serde_json::Value, String> {
    let identified = job::usb_burner(transport(fd, descriptors)?);
    if let Some(burner) = identified.map_err(|error| error.message)? {
        return Ok(screen::probed(&burner));
    }
    let disk = UsbDisk::open(transport(fd, descriptors)?).map_err(|error| error.to_string())?;
    let layout = partition::inspect(&disk).map_err(|error| error.to_string())?;
    Ok(serde_json::json!({
        "size_bytes": disk.size(),
        "partitions": screen::partitions_of(&layout),
    }))
}

fn open(fd: RawFd, descriptors: &[u8]) -> Result<UsbDisk<UsbfsTransport>, String> {
    UsbDisk::open(transport(fd, descriptors)?).map_err(|error| error.to_string())
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_app_bonkos_bonk_Native_probe<'caller>(
    mut env: EnvUnowned<'caller>,
    _class: JClass<'caller>,
    fd: jint,
    descriptors: JByteArray<'caller>,
) -> JString<'caller> {
    env.with_env(|env| -> Result<_, Error> {
        let descriptors = env.convert_byte_array(&descriptors)?;
        let result = probe(fd, &descriptors);
        answer(env, result)
    })
    .resolve::<jni::errors::ThrowRuntimeExAndDefault>()
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_app_bonkos_bonk_Native_readHash<'caller>(
    mut env: EnvUnowned<'caller>,
    _class: JClass<'caller>,
    fd: jint,
    descriptors: JByteArray<'caller>,
    offset: jlong,
    length: jint,
) -> JString<'caller> {
    env.with_env(|env| -> Result<_, Error> {
        let descriptors = env.convert_byte_array(&descriptors)?;
        let result = open(fd, &descriptors).and_then(|disk| {
            let offset = u64::try_from(offset).map_err(|error| error.to_string())?;
            let length = usize::try_from(length).map_err(|error| error.to_string())?;
            bench::read_hash(&disk, offset, length).map_err(|error| error.to_string())
        });
        answer(env, result)
    })
    .resolve::<jni::errors::ThrowRuntimeExAndDefault>()
}

#[cfg(feature = "bench")]
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_bonkos_bonk_Native_writeBench<'caller>(
    mut env: EnvUnowned<'caller>,
    _class: JClass<'caller>,
    fd: jint,
    descriptors: JByteArray<'caller>,
) -> JString<'caller> {
    env.with_env(|env| -> Result<_, Error> {
        let descriptors = env.convert_byte_array(&descriptors)?;
        let result = open(fd, &descriptors)
            .and_then(|mut disk| bench::write_bench(&mut disk).map_err(|error| error.to_string()));
        answer(env, result)
    })
    .resolve::<jni::errors::ThrowRuntimeExAndDefault>()
}
