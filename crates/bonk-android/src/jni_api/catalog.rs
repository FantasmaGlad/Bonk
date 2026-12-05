use jni::EnvUnowned;
use jni::errors::Error;
use jni::objects::{JClass, JString};

use super::{answer, text_of};
use crate::catalog;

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
