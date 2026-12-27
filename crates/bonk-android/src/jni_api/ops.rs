// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use std::fs::File;
use std::os::fd::FromRawFd;

use bonk_core::msc::UsbDisk;
use bonk_core::{BlockDevice, BlockError};
use bonk_ops::errors::Code;
use jni::EnvUnowned;
use jni::errors::Error;
use jni::objects::{JByteArray, JClass, JString};
use jni::sys::{jboolean, jint, jlong};

use super::usb::{optical, transport};
use super::{signed_size, text_of};
use crate::{burner, image, vault, writer};

#[unsafe(no_mangle)]
pub extern "system" fn Java_app_bonkos_bonk_Native_write<'caller>(
    mut env: EnvUnowned<'caller>,
    _class: JClass<'caller>,
    fd: jint,
    descriptors: JByteArray<'caller>,
    disk_id: JString<'caller>,
    device: JString<'caller>,
    serial: JString<'caller>,
    source: JString<'caller>,
    sha256: JString<'caller>,
    raw: jboolean,
    mbr: jboolean,
    hybrid: jboolean,
) {
    env.with_env(|env| -> Result<_, Error> {
        let descriptors = env.convert_byte_array(&descriptors)?;
        let disk_id = text_of(env, &disk_id)?;
        let device = text_of(env, &device)?;
        let serial = text_of(env, &serial)?;
        let source = text_of(env, &source)?;
        let sha256 = text_of(env, &sha256)?;
        let request = writer::Request {
            disk_id: &disk_id,
            device: &device,
            serial: &serial,
            source: &source,
            sha256: (!sha256.is_empty()).then_some(sha256.clone()),
            raw,
            mbr,
            hybrid,
        };
        writer::write(
            &request,
            move || -> Result<Box<dyn BlockDevice>, BlockError> {
                let transport = transport(fd, &descriptors)
                    .map_err(|error| BlockError::Io(std::io::Error::other(error)))?;
                Ok(Box::new(UsbDisk::open(transport)?))
            },
        );
        Ok(())
    })
    .resolve::<jni::errors::ThrowRuntimeExAndDefault>()
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_app_bonkos_bonk_Native_burn<'caller>(
    mut env: EnvUnowned<'caller>,
    _class: JClass<'caller>,
    fd: jint,
    descriptors: JByteArray<'caller>,
    drive_id: JString<'caller>,
    device: JString<'caller>,
    serial: JString<'caller>,
    source: JString<'caller>,
    sha256: JString<'caller>,
    options: JString<'caller>,
) {
    env.with_env(|env| -> Result<_, Error> {
        let descriptors = env.convert_byte_array(&descriptors)?;
        let drive_id = text_of(env, &drive_id)?;
        let device = text_of(env, &device)?;
        let serial = text_of(env, &serial)?;
        let source = text_of(env, &source)?;
        let sha256 = text_of(env, &sha256)?;
        let options = match serde_json::from_str(&text_of(env, &options)?) {
            Ok(options) => options,
            Err(error) => {
                burner::refuse(
                    Code::InvalidArgument,
                    format!("unreadable burn options: {error}"),
                );
                return Ok(());
            }
        };
        let request = burner::Request {
            drive_id: &drive_id,
            device: &device,
            serial: &serial,
            source: &source,
            sha256: (!sha256.is_empty()).then_some(sha256.clone()),
            options,
        };
        let optical = optical(fd, descriptors, drive_id.clone(), device.clone());
        burner::burn(&request, &optical);
        Ok(())
    })
    .resolve::<jni::errors::ThrowRuntimeExAndDefault>()
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_app_bonkos_bonk_Native_vault<'caller>(
    mut env: EnvUnowned<'caller>,
    _class: JClass<'caller>,
    fd: jint,
    descriptors: JByteArray<'caller>,
    action: JString<'caller>,
    disk_id: JString<'caller>,
    device: JString<'caller>,
    serial: JString<'caller>,
    iso: JString<'caller>,
    name: JString<'caller>,
) {
    env.with_env(|env| -> Result<_, Error> {
        let descriptors = env.convert_byte_array(&descriptors)?;
        let action = text_of(env, &action)?;
        let disk_id = text_of(env, &disk_id)?;
        let device = text_of(env, &device)?;
        let serial = text_of(env, &serial)?;
        let iso = text_of(env, &iso)?;
        let name = text_of(env, &name)?;
        let request = vault::Request {
            action: &action,
            disk_id: &disk_id,
            device: &device,
            serial: &serial,
            iso: &iso,
            name: &name,
        };
        vault::run(
            &request,
            move || -> Result<Box<dyn BlockDevice>, BlockError> {
                let transport = transport(fd, &descriptors)
                    .map_err(|error| BlockError::Io(std::io::Error::other(error)))?;
                Ok(Box::new(UsbDisk::open(transport)?))
            },
        );
        Ok(())
    })
    .resolve::<jni::errors::ThrowRuntimeExAndDefault>()
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_app_bonkos_bonk_Native_downloadSource<'caller>(
    mut env: EnvUnowned<'caller>,
    _class: JClass<'caller>,
    fd: jint,
    url: JString<'caller>,
    size_bytes: jlong,
    free: jlong,
) -> JString<'caller> {
    // SAFETY: the app detached `fd` before the call, so Rust is its only owner and closes it.
    let file = unsafe { File::from_raw_fd(fd) };
    env.with_env(|env| -> Result<_, Error> {
        let url = text_of(env, &url)?;
        let free = u64::try_from(free).unwrap_or(0);
        let result = image::source(file, &url, signed_size(size_bytes), free);
        env.new_string(image::saved(result).to_string())
    })
    .resolve::<jni::errors::ThrowRuntimeExAndDefault>()
}
