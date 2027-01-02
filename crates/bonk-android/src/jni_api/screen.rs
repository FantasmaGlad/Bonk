// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use jni::EnvUnowned;
use jni::errors::Error;
use jni::objects::{JClass, JString};
use jni::sys::jboolean;

use super::text_of;
use crate::screen;

#[unsafe(no_mangle)]
pub extern "system" fn Java_app_bonkos_bonk_Native_dispatch<'caller>(
    mut env: EnvUnowned<'caller>,
    _class: JClass<'caller>,
    message: JString<'caller>,
) -> JString<'caller> {
    env.with_env(|env| -> Result<_, Error> {
        let message = text_of(env, &message)?;
        env.new_string(screen::dispatch(&message))
    })
    .resolve::<jni::errors::ThrowRuntimeExAndDefault>()
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_app_bonkos_bonk_Native_start<'caller>(
    mut env: EnvUnowned<'caller>,
    _class: JClass<'caller>,
    lang: JString<'caller>,
    theme: JString<'caller>,
    system_french: jboolean,
    show_all: jboolean,
    offline: jboolean,
    incognito: jboolean,
    notify: jboolean,
    files: JString<'caller>,
) {
    env.with_env(|env| -> Result<_, Error> {
        crate::logcat::install();
        let lang = text_of(env, &lang)?;
        let theme = text_of(env, &theme)?;
        let files = text_of(env, &files)?;
        crate::settings::start(
            &lang,
            &theme,
            system_french,
            show_all,
            offline,
            incognito,
            notify,
        );
        crate::proxy::start(std::path::Path::new(&files));
        Ok(())
    })
    .resolve::<jni::errors::ThrowRuntimeExAndDefault>()
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_app_bonkos_bonk_Native_notice<'caller>(
    mut env: EnvUnowned<'caller>,
    _class: JClass<'caller>,
    job: JString<'caller>,
) -> JString<'caller> {
    env.with_env(|env| -> Result<_, Error> {
        let job = text_of(env, &job)?;
        env.new_string(crate::settings::notice(&job))
    })
    .resolve::<jni::errors::ThrowRuntimeExAndDefault>()
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_app_bonkos_bonk_Native_testProxy<'caller>(
    mut env: EnvUnowned<'caller>,
    _class: JClass<'caller>,
) -> JString<'caller> {
    env.with_env(|env| -> Result<_, Error> { env.new_string(crate::proxy::tested()) })
        .resolve::<jni::errors::ThrowRuntimeExAndDefault>()
}
