use std::fmt::Write;

use crate::Secret;

/// RFC 3986 percent-encoding of every byte but the unreserved ones.
pub(super) fn encode(text: &str) -> Secret {
    let mut encoded = Secret::new(String::with_capacity(text.len() * 3));
    let out = encoded.edit();
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || b"-._~".contains(&byte) {
            out.push(char::from(byte));
        } else {
            let _ = write!(out, "%{byte:02X}");
        }
    }
    encoded
}

/// Length once decoded; `text` holds only well-formed escapes.
pub(super) fn decoded_len(text: &str) -> usize {
    text.len() - 2 * text.bytes().filter(|&b| b == b'%').count()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_all_but_unreserved_bytes() {
        for (plain, encoded) in [
            ("abc-._~09", "abc-._~09"),
            ("p@ss:w/rd%", "p%40ss%3Aw%2Frd%25"),
            ("é", "%C3%A9"),
            ("", ""),
        ] {
            assert_eq!(encode(plain).expose(), encoded, "{plain}");
            assert_eq!(decoded_len(encoded), plain.len(), "{plain}");
        }
    }
}
