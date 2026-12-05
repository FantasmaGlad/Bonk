use jni::EnvUnowned;
use jni::errors::Error;
use jni::objects::{JByteArray, JClass, JString};

use super::{answer, text_of};
use crate::catalog;

#[unsafe(no_mangle)]
pub extern "system" fn Java_app_bonkos_bonk_Native_catalogAddresses<'caller>(
    mut env: EnvUnowned<'caller>,
    _class: JClass<'caller>,
) -> JString<'caller> {
    env.with_env(|env| -> Result<_, Error> { env.new_string(catalog::addresses().to_string()) })
        .resolve::<jni::errors::ThrowRuntimeExAndDefault>()
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_app_bonkos_bonk_Native_loadCatalog<'caller>(
    mut env: EnvUnowned<'caller>,
    _class: JClass<'caller>,
    dir: JString<'caller>,
    json: JByteArray<'caller>,
    json_failure: JString<'caller>,
    signature: JByteArray<'caller>,
    signature_failure: JString<'caller>,
) -> JString<'caller> {
    env.with_env(|env| -> Result<_, Error> {
        let dir = text_of(env, &dir)?;
        let json = catalog::received(env.convert_byte_array(&json)?, text_of(env, &json_failure)?);
        let signature = catalog::received(
            env.convert_byte_array(&signature)?,
            text_of(env, &signature_failure)?,
        );
        let result = catalog::load(&dir, json, signature).map(|()| serde_json::json!({"ok": true}));
        answer(env, result)
    })
    .resolve::<jni::errors::ThrowRuntimeExAndDefault>()
}

/// The logos still to download, as `[{"url", "sha256"}]`.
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

/// Kept and shown only if the bytes match the signed hash.
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_bonkos_bonk_Native_storeIcon<'caller>(
    mut env: EnvUnowned<'caller>,
    _class: JClass<'caller>,
    dir: JString<'caller>,
    sha256: JString<'caller>,
    bytes: JByteArray<'caller>,
) -> JString<'caller> {
    env.with_env(|env| -> Result<_, Error> {
        let dir = text_of(env, &dir)?;
        let sha256 = text_of(env, &sha256)?;
        let bytes = env.convert_byte_array(&bytes)?;
        let result =
            catalog::store_icon(&dir, &sha256, &bytes).map(|()| serde_json::json!({"ok": true}));
        answer(env, result)
    })
    .resolve::<jni::errors::ThrowRuntimeExAndDefault>()
}
