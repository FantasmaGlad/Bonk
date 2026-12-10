mod catalog;
mod ops;
mod screen;
mod usb;

use jni::Env;
use jni::errors::Error;
use jni::objects::JString;
use jni::sys::jlong;

pub(super) fn answer<'caller>(
    env: &mut Env<'caller>,
    result: Result<serde_json::Value, String>,
) -> Result<JString<'caller>, Error> {
    let value = result.unwrap_or_else(|error| serde_json::json!({ "error": error }));
    env.new_string(value.to_string())
}

pub(super) fn text_of<'caller>(
    env: &mut Env<'caller>,
    value: &JString<'caller>,
) -> Result<String, Error> {
    value.try_to_string(env)
}

/// The app passes a negative size for an address the signed catalog does not serve.
pub(super) fn signed_size(size_bytes: jlong) -> Option<u64> {
    u64::try_from(size_bytes).ok()
}
