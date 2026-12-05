use std::fs::File;
use std::os::fd::FromRawFd;

use jni::EnvUnowned;
use jni::errors::Error;
use jni::objects::{JClass, JString};
use jni::sys::{jint, jlong};

use super::{answer, text_of};
use crate::{catalog, image};

/// Fetched through the route Rust installed, then checked against the signature.
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_bonkos_bonk_Native_syncCatalog<'caller>(
    mut env: EnvUnowned<'caller>,
    _class: JClass<'caller>,
    dir: JString<'caller>,
) -> JString<'caller> {
    env.with_env(|env| -> Result<_, Error> {
        let dir = text_of(env, &dir)?;
        let result =
            catalog::load(&dir, &catalog::network).map(|()| serde_json::json!({"ok": true}));
        answer(env, result)
    })
    .resolve::<jni::errors::ThrowRuntimeExAndDefault>()
}

/// The signed hashes of the logos still to download.
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_bonkos_bonk_Native_missingIcons<'caller>(
    mut env: EnvUnowned<'caller>,
    _class: JClass<'caller>,
    dir: JString<'caller>,
) -> JString<'caller> {
    env.with_env(|env| -> Result<_, Error> {
        let dir = text_of(env, &dir)?;
        env.new_string(catalog::missing_icons(&dir).to_string())
    })
    .resolve::<jni::errors::ThrowRuntimeExAndDefault>()
}

/// Fetched through the route Rust installed; kept and shown only if the bytes match the signed hash.
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_bonkos_bonk_Native_fetchIcon<'caller>(
    mut env: EnvUnowned<'caller>,
    _class: JClass<'caller>,
    dir: JString<'caller>,
    sha256: JString<'caller>,
) -> JString<'caller> {
    env.with_env(|env| -> Result<_, Error> {
        let dir = text_of(env, &dir)?;
        let sha256 = text_of(env, &sha256)?;
        let result = catalog::fetch_icon(&dir, &sha256, &catalog::network)
            .map(|()| serde_json::json!({"ok": true}));
        answer(env, result)
    })
    .resolve::<jni::errors::ThrowRuntimeExAndDefault>()
}

/// Blocks until the image is downloaded and checked: call off the UI thread. `fd` is detached by the app,
/// opened for reading and writing; `free` is what its storage still holds.
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_bonkos_bonk_Native_downloadImage<'caller>(
    mut env: EnvUnowned<'caller>,
    _class: JClass<'caller>,
    fd: jint,
    url: JString<'caller>,
    sha256: JString<'caller>,
    free: jlong,
) -> JString<'caller> {
    // SAFETY: the app detached `fd` before the call, so Rust is its only owner and closes it.
    let file = unsafe { File::from_raw_fd(fd) };
    env.with_env(|env| -> Result<_, Error> {
        let url = text_of(env, &url)?;
        let sha256 = text_of(env, &sha256)?;
        let free = u64::try_from(free).unwrap_or(0);
        let answer = match image::download(file, &url, &sha256, free) {
            Ok(bytes) => serde_json::json!({ "bytes": bytes }),
            Err(failure) => failure.to_json(),
        };
        env.new_string(answer.to_string())
    })
    .resolve::<jni::errors::ThrowRuntimeExAndDefault>()
}
