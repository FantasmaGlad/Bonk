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

/// `text` holds only well-formed escapes; `None` when the bytes are not UTF-8.
pub(super) fn decode(text: &str) -> Option<Secret> {
    let bytes = text.as_bytes();
    let mut decoded = zeroize::Zeroizing::new(Vec::with_capacity(bytes.len()));
    let mut index = 0;
    while let Some(&byte) = bytes.get(index) {
        let escaped = (byte == b'%')
            .then(|| bytes.get(index + 1..index + 3))
            .flatten()
            .and_then(|hex| u8::from_str_radix(std::str::from_utf8(hex).ok()?, 16).ok());
        match escaped {
            Some(value) => {
                decoded.push(value);
                index += 3;
            }
            None => {
                decoded.push(byte);
                index += 1;
            }
        }
    }
    std::str::from_utf8(&decoded).ok().map(Secret::from)
}

/// Length once decoded; `text` holds only well-formed escapes.
pub(super) fn decoded_len(text: &str) -> usize {
    text.len() - 2 * text.bytes().filter(|&b| b == b'%').count()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bytes_that_are_not_utf8_are_not_decoded() {
        assert!(decode("%FF%FE").is_none());
    }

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
            assert_eq!(decode(encoded).as_ref().map(Secret::expose), Some(plain));
        }
    }
}
