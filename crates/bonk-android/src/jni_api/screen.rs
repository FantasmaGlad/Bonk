use jni::EnvUnowned;
use jni::errors::Error;
use jni::objects::{JClass, JString};
use jni::sys::jboolean;

use super::text_of;
use crate::screen;

/// A message for the shared screen: the state to draw and the effects to perform.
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

/// The choices kept in the app's preferences (`auto`, `en`, `fr`; `auto`, `light`, `dark`), the system's
/// language for `auto`, and the app's private folder, which holds the proxy setting.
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
) -> JString<'caller> {
    env.with_env(|env| -> Result<_, Error> { env.new_string(crate::settings::notice()) })
        .resolve::<jni::errors::ThrowRuntimeExAndDefault>()
}

/// Blocks until the proxy answers or fails: called on a thread of the app.
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_bonkos_bonk_Native_testProxy<'caller>(
    mut env: EnvUnowned<'caller>,
    _class: JClass<'caller>,
) -> JString<'caller> {
    env.with_env(|env| -> Result<_, Error> { env.new_string(crate::proxy::tested()) })
        .resolve::<jni::errors::ThrowRuntimeExAndDefault>()
}
