use bonk_core::msc::UsbDisk;
use bonk_core::{BlockDevice, BlockError};
use jni::EnvUnowned;
use jni::errors::Error;
use jni::objects::{JByteArray, JClass, JString};
use jni::sys::{jboolean, jint};

use super::text_of;
use super::usb::transport;
use crate::{vault, writer};

/// Blocks until the write ends: call off the UI thread.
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

/// Blocks until the vault action ends: call off the UI thread.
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
    grub: JString<'caller>,
) {
    env.with_env(|env| -> Result<_, Error> {
        let descriptors = env.convert_byte_array(&descriptors)?;
        let action = text_of(env, &action)?;
        let disk_id = text_of(env, &disk_id)?;
        let device = text_of(env, &device)?;
        let serial = text_of(env, &serial)?;
        let iso = text_of(env, &iso)?;
        let name = text_of(env, &name)?;
        let grub = text_of(env, &grub)?;
        let request = vault::Request {
            action: &action,
            disk_id: &disk_id,
            device: &device,
            serial: &serial,
            iso: &iso,
            name: &name,
            grub: &grub,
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
